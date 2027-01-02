//! Playback sessions (`docs/playback-sessions.md`): one viewing of one item on
//! one device, whatever the mode. A session lasts through seeks, quality and
//! audio changes and ffmpeg restarts. Each change of plan bumps its
//! generation, and the stream's URLs carry it, so a request left over from an
//! old plan finds nothing.
//!
//! Players report progress every 30 seconds, paused or not, so a session
//! nothing has heard from for [`QUIET`] is over. Ending a session stops its
//! ffmpeg job. Bytes served for a session count towards its bitrate and the
//! server's bandwidth.
//!
//! Nothing here is stored: a player whose session is gone starts a new one.
//! The activity log's play sessions are watch history, a different thing.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap, header};
use cabinet_core::catalog::{EpisodeNumber, PlayContext};
use cabinet_core::playback::{Decision, Mode, StreamOutput, Version};
use cabinet_core::tracks::Tracks;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::api::ApiError;
use crate::transcode::Transcoder;

/// How long a session lasts without a request or a report.
const QUIET: Duration = Duration::from_secs(120);
/// How many samples a session's bitrate is averaged over.
const RATE_SAMPLES: usize = 6;

/// What a player says it's doing, with its progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlayerState {
    Playing,
    Paused,
    /// The player closed; the stream ends now rather than when it goes quiet.
    Stopped,
}

/// Who is asking: which signed-in session, its device and its address.
pub struct Client {
    /// The session, so one device's streams replace each other; none for API keys.
    session: Option<i64>,
    pub name: String,
    pub address: Option<IpAddr>,
}

impl FromRequestParts<AppState> for Client {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let device = match crate::api::auth::session_token(&parts.headers) {
            Some(token) => cabinet_core::accounts::session_device(&state.db, &token).await?,
            None => None,
        };
        let (session, device_name) = device.unzip();
        let name = device_name
            .flatten()
            .unwrap_or_else(|| browser_name(&parts.headers));
        Ok(Client {
            session,
            name,
            address: client_address(&parts.extensions, &parts.headers),
        })
    }
}

/// Just the address a request came from, for counting bandwidth.
pub struct Address(pub Option<IpAddr>);

impl<S: Send + Sync> FromRequestParts<S> for Address {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Address(client_address(&parts.extensions, &parts.headers)))
    }
}

/// The address a request came from. Behind a proxy on the local network,
/// whoever the proxy says it's forwarding for.
pub fn client_address(extensions: &Extensions, headers: &HeaderMap) -> Option<IpAddr> {
    let peer = extensions
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip())?;
    if !is_local(peer) {
        return Some(peer);
    }
    let forwarded = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse::<IpAddr>().ok())
    };
    forwarded("x-forwarded-for")
        .or_else(|| forwarded("x-real-ip"))
        .or(Some(peer))
}

/// On this network: loopback, private and link-local addresses.
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => is_local(IpAddr::V4(v4)),
            None => {
                let first = v6.segments()[0];
                v6.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
            }
        },
    }
}

/// "Firefox on Windows", from the user agent, for browsers without a device name.
fn browser_name(headers: &HeaderMap) -> String {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    describe_agent(agent)
}

fn describe_agent(agent: &str) -> String {
    let browser = if agent.contains("Edg/") {
        "Edge"
    } else if agent.contains("OPR/") {
        "Opera"
    } else if agent.contains("Firefox/") {
        "Firefox"
    } else if agent.contains("Chrome/") || agent.contains("CriOS/") {
        "Chrome"
    } else if agent.contains("Safari/") {
        "Safari"
    } else {
        return "Web browser".into();
    };
    let system = if agent.contains("Android") {
        "Android"
    } else if agent.contains("iPhone") || agent.contains("iPad") {
        "iOS"
    } else if agent.contains("Windows") {
        "Windows"
    } else if agent.contains("Mac OS X") {
        "macOS"
    } else if agent.contains("CrOS") {
        "ChromeOS"
    } else if agent.contains("Linux") {
        "Linux"
    } else {
        return browser.into();
    };
    format!("{browser} on {system}")
}

/// Bytes sent for streams, to this network and beyond it.
#[derive(Default)]
struct Traffic {
    local: AtomicU64,
    remote: AtomicU64,
}

/// The file's video and the audio track playing.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Source {
    pub container: Option<String>,
    pub video_codec: Option<String>,
    pub height: Option<i64>,
    pub width: Option<i64>,
    pub hdr_format: Option<String>,
    pub audio_codec: Option<String>,
    pub audio_channels: Option<i64>,
    pub audio_language: Option<String>,
}

impl Source {
    pub fn of(version: &Version, decision: &Decision) -> Source {
        let audio = match decision.audio {
            Some((index, _)) => version.audio.iter().find(|a| a.index == index),
            None => version
                .audio
                .iter()
                .find(|a| a.is_default)
                .or(version.audio.first()),
        };
        Source {
            container: version.container.clone(),
            video_codec: version.video_codec.clone(),
            height: version.height,
            width: version.width,
            hdr_format: version.hdr_format.clone(),
            audio_codec: audio.and_then(|a| a.codec.clone()),
            audio_channels: audio.and_then(|a| a.channels),
            audio_language: audio.and_then(|a| a.language.clone()),
        }
    }
}

/// The item a stream plays, as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlayingItem {
    pub id: i64,
    pub library_id: i64,
    /// `episode` or `movie`.
    pub kind: String,
    pub title: String,
    pub year: Option<i64>,
    pub series_id: Option<i64>,
    pub series_title: Option<String>,
    /// In the viewer's ordering.
    pub number: Option<EpisodeNumber>,
}

impl From<&PlayContext> for PlayingItem {
    fn from(c: &PlayContext) -> Self {
        PlayingItem {
            id: c.item_id,
            library_id: c.library_id,
            kind: c.kind.clone(),
            title: c.title.clone(),
            year: c.year,
            series_id: c.series_id,
            series_title: c.series_title.clone(),
            number: c.number.clone(),
        }
    }
}

/// How a session's stream is sent, from the player's latest request for a plan.
#[derive(Clone)]
pub struct Plan {
    pub file: i64,
    /// The file on disk, for playing it directly.
    pub path: PathBuf,
    pub mode: Mode,
    pub reasons: Vec<String>,
    pub source: Source,
    pub output: Option<StreamOutput>,
}

/// What a request for a session's stream is served from.
pub enum Target {
    /// The file itself.
    File(PathBuf),
    /// An ffmpeg job's folder.
    Job(String),
}

/// A request for a plan that a later one overtook.
#[derive(Debug)]
pub struct Overtaken;

struct Session {
    user: i64,
    /// The signed-in session, so a device's sessions replace each other; none
    /// for API keys.
    device: Option<i64>,
    client: String,
    address: Option<IpAddr>,
    context: PlayContext,
    /// The library's track settings before this session changed them, if it did.
    library_tracks: Option<Option<Tracks>>,
    duration: Option<f64>,
    /// None until the first plan is ready.
    plan: Option<Plan>,
    generation: u32,
    /// Plans asked for so far; only the latest may take over.
    asked: u64,
    /// The ffmpeg job serving the plan, unless it's played directly.
    job: Option<String>,
    position: f64,
    paused: bool,
    started_at: i64,
    last_seen: Instant,
    bytes: Arc<AtomicU64>,
    /// Byte totals at the last few samples, oldest first.
    samples: VecDeque<(Instant, u64)>,
}

impl Session {
    fn bitrate_kbps(&self) -> Option<f64> {
        let (first_at, first) = self.samples.front()?;
        let (last_at, last) = self.samples.back()?;
        let seconds = last_at.duration_since(*first_at).as_secs_f64();
        (seconds > 0.0).then(|| (last - first) as f64 * 8.0 / 1000.0 / seconds)
    }
}

/// One session as it is now.
pub struct Snapshot {
    pub id: String,
    pub user: i64,
    pub context: PlayContext,
    pub client: String,
    pub address: Option<IpAddr>,
    pub plan: Plan,
    pub job: Option<String>,
    pub position: f64,
    pub duration: Option<f64>,
    pub paused: bool,
    pub started_at: i64,
    pub bitrate_kbps: Option<f64>,
}

/// Stops an ffmpeg job; a test double in tests.
type StopJob = Arc<dyn Fn(String) + Send + Sync>;

#[derive(Clone)]
pub struct Sessions {
    sessions: Arc<Mutex<HashMap<String, Session>>>,
    traffic: Arc<Traffic>,
    stop_job: StopJob,
}

impl Sessions {
    /// Sessions whose jobs `transcoder` runs. Jobs are stopped on the current
    /// runtime, as sessions also end from the monitor's thread.
    pub fn new(transcoder: Transcoder) -> Sessions {
        let runtime = tokio::runtime::Handle::current();
        Sessions::with_stopper(Arc::new(move |job: String| {
            let transcoder = transcoder.clone();
            runtime.spawn(async move { transcoder.stop(&job).await });
        }))
    }

    fn with_stopper(stop_job: StopJob) -> Sessions {
        Sessions {
            sessions: Arc::default(),
            traffic: Arc::default(),
            stop_job,
        }
    }

    fn end(&self, session: Session) {
        if let Some(job) = session.job {
            (self.stop_job)(job);
        }
    }

    /// Starts a session for `client`, ending the one its device had. Returns
    /// the session's ID and the ticket for its first plan (see [`Self::ask`]).
    pub fn open(
        &self,
        user: i64,
        client: &Client,
        context: PlayContext,
        duration: Option<f64>,
        position: f64,
        now: i64,
    ) -> (String, u64) {
        let id = cabinet_core::apikeys::random_secret().replacen("mc_", "", 1)[..20].to_string();
        let ended: Vec<Session> = {
            let mut sessions = self.sessions.lock().unwrap();
            let same_device: Vec<String> = sessions
                .iter()
                .filter(|(_, s)| {
                    s.user == user && client.session.is_some() && s.device == client.session
                })
                .map(|(id, _)| id.clone())
                .collect();
            let ended = same_device
                .iter()
                .filter_map(|id| sessions.remove(id))
                .collect();
            sessions.insert(
                id.clone(),
                Session {
                    user,
                    device: client.session,
                    client: client.name.clone(),
                    address: client.address,
                    context,
                    library_tracks: None,
                    duration,
                    plan: None,
                    generation: 0,
                    asked: 1,
                    job: None,
                    position,
                    paused: false,
                    started_at: now,
                    last_seen: Instant::now(),
                    bytes: Arc::default(),
                    samples: VecDeque::new(),
                },
            );
            ended
        };
        for session in ended {
            self.end(session);
        }
        (id, 1)
    }

    /// The user's session's item, and a ticket for a new plan. A plan asked
    /// for later overtakes this one.
    pub fn ask(&self, user: i64, id: &str) -> Option<(i64, u64)> {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions.get_mut(id).filter(|s| s.user == user)?;
        session.asked += 1;
        session.last_seen = Instant::now();
        Some((session.context.item_id, session.asked))
    }

    /// What the user's session plays, and the file, once it has a plan.
    pub fn playing(&self, user: i64, id: &str) -> Option<(PlayContext, i64)> {
        let sessions = self.sessions.lock().unwrap();
        let session = sessions.get(id).filter(|s| s.user == user)?;
        Some((session.context.clone(), session.plan.as_ref()?.file))
    }

    /// Keeps the library's track settings from before the session first changed
    /// them, for [`Self::take_library_tracks`].
    pub fn keep_library_tracks(&self, id: &str, before: Option<Tracks>) {
        if let Some(session) = self.sessions.lock().unwrap().get_mut(id) {
            session.library_tracks.get_or_insert(before);
        }
    }

    /// The library's track settings to put back, if the session changed them.
    pub fn take_library_tracks(&self, id: &str) -> Option<Option<Tracks>> {
        let mut sessions = self.sessions.lock().unwrap();
        sessions.get_mut(id)?.library_tracks.take()
    }

    /// Puts a plan (and its job) in place, if nothing asked for a later one,
    /// and stops the job it replaces. Returns the plan's generation. An
    /// overtaken plan's job is stopped instead.
    pub fn install(
        &self,
        id: &str,
        ticket: u64,
        plan: Plan,
        job: Option<String>,
        position: f64,
    ) -> Result<u32, Overtaken> {
        let (result, stop) = {
            let mut sessions = self.sessions.lock().unwrap();
            match sessions.get_mut(id).filter(|s| s.asked == ticket) {
                Some(session) => {
                    session.generation += 1;
                    session.plan = Some(plan);
                    session.position = position;
                    session.paused = false;
                    session.last_seen = Instant::now();
                    let old = std::mem::replace(&mut session.job, job);
                    (Ok(session.generation), old)
                }
                None => (Err(Overtaken), job),
            }
        };
        if let Some(job) = stop {
            (self.stop_job)(job);
        }
        result
    }

    /// Ends the user's session. False when there's no such session.
    pub fn close(&self, user: i64, id: &str) -> bool {
        let session = {
            let mut sessions = self.sessions.lock().unwrap();
            match sessions.get(id) {
                Some(s) if s.user == user => sessions.remove(id),
                _ => None,
            }
        };
        match session {
            Some(session) => {
                self.end(session);
                true
            }
            None => false,
        }
    }

    /// A progress report for the user's session. Returns the session's item,
    /// or None when there's no such session. `stopped` ends it.
    pub fn report(
        &self,
        user: i64,
        id: &str,
        position: f64,
        duration: Option<f64>,
        state: Option<PlayerState>,
        address: Option<IpAddr>,
    ) -> Option<i64> {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions.get_mut(id).filter(|s| s.user == user)?;
        let item = session.context.item_id;
        if state == Some(PlayerState::Stopped) {
            let session = sessions.remove(id);
            drop(sessions);
            if let Some(session) = session {
                self.end(session);
            }
            return Some(item);
        }
        // Players that don't say whether they're paused: not moving is paused.
        session.paused = match state {
            Some(state) => state == PlayerState::Paused,
            None => (position - session.position).abs() < 0.5,
        };
        session.position = position;
        session.duration = duration.or(session.duration);
        session.address = address.or(session.address);
        session.last_seen = Instant::now();
        Some(item)
    }

    /// What a request for the user's session's stream is served from, while
    /// `generation` is the plan in place, and the counter its bytes go to.
    pub fn target(&self, user: i64, id: &str, generation: u32) -> Option<(Target, Arc<AtomicU64>)> {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .get_mut(id)
            .filter(|s| s.user == user && s.generation == generation)?;
        session.last_seen = Instant::now();
        let target = match (&session.job, &session.plan) {
            (Some(job), _) => Target::Job(job.clone()),
            (None, Some(plan)) => Target::File(plan.path.clone()),
            (None, None) => return None,
        };
        Some((target, session.bytes.clone()))
    }

    /// The user's session's ffmpeg job: `Some(None)` when it's played directly.
    pub fn job(&self, user: i64, id: &str) -> Option<Option<String>> {
        let sessions = self.sessions.lock().unwrap();
        let session = sessions.get(id).filter(|s| s.user == user)?;
        Some(session.job.clone())
    }

    /// Bytes of media sent to `address`, for the bandwidth graph.
    pub fn sent(&self, address: Option<IpAddr>, bytes: u64) {
        let counter = match address {
            Some(ip) if !is_local(ip) => &self.traffic.remote,
            _ => &self.traffic.local,
        };
        counter.fetch_add(bytes, Ordering::Relaxed);
    }

    /// The bytes sent so far, local and remote.
    pub fn traffic(&self) -> (u64, u64) {
        (
            self.traffic.local.load(Ordering::Relaxed),
            self.traffic.remote.load(Ordering::Relaxed),
        )
    }

    /// Ends quiet sessions and takes a sample of each one's bytes, for its bitrate.
    pub fn tick(&self) {
        let now = Instant::now();
        let quiet: Vec<Session> = {
            let mut sessions = self.sessions.lock().unwrap();
            let ids: Vec<String> = sessions
                .iter()
                .filter(|(_, s)| now.duration_since(s.last_seen) >= QUIET)
                .map(|(id, _)| id.clone())
                .collect();
            for session in sessions.values_mut() {
                session
                    .samples
                    .push_back((now, session.bytes.load(Ordering::Relaxed)));
                while session.samples.len() > RATE_SAMPLES {
                    session.samples.pop_front();
                }
            }
            ids.iter().filter_map(|id| sessions.remove(id)).collect()
        };
        for session in quiet {
            tracing::debug!(
                item = session.context.item_id,
                "ending a quiet playback session"
            );
            self.end(session);
        }
    }

    /// Every session with a plan, longest playing first.
    pub fn snapshot(&self) -> Vec<Snapshot> {
        let sessions = self.sessions.lock().unwrap();
        let mut all: Vec<Snapshot> = sessions
            .iter()
            .filter_map(|(id, s)| {
                Some(Snapshot {
                    id: id.clone(),
                    user: s.user,
                    context: s.context.clone(),
                    client: s.client.clone(),
                    address: s.address,
                    plan: s.plan.clone()?,
                    job: s.job.clone(),
                    position: s.position,
                    duration: s.duration,
                    paused: s.paused,
                    started_at: s.started_at,
                    bitrate_kbps: s.bitrate_kbps(),
                })
            })
            .collect();
        all.sort_by(|a, b| (a.started_at, &a.id).cmp(&(b.started_at, &b.id)));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(item: i64) -> PlayContext {
        PlayContext {
            item_id: item,
            library_id: 1,
            kind: "movie".into(),
            title: "A film".into(),
            year: None,
            series_id: None,
            series_title: None,
            number: None,
            next: None,
        }
    }

    fn client(session: i64) -> Client {
        Client {
            session: Some(session),
            name: "TV".into(),
            address: None,
        }
    }

    fn plan() -> Plan {
        Plan {
            file: 1,
            path: PathBuf::from("/films/a.mkv"),
            mode: Mode::Direct,
            reasons: vec![],
            source: Source {
                container: None,
                video_codec: None,
                height: None,
                width: None,
                hdr_format: None,
                audio_codec: None,
                audio_channels: None,
                audio_language: None,
            },
            output: None,
        }
    }

    /// Sessions that record which jobs they stopped.
    fn sessions() -> (Sessions, Arc<Mutex<Vec<String>>>) {
        let stopped: Arc<Mutex<Vec<String>>> = Arc::default();
        let record = stopped.clone();
        let sessions = Sessions::with_stopper(Arc::new(move |job| {
            record.lock().unwrap().push(job);
        }));
        (sessions, stopped)
    }

    #[test]
    fn one_session_per_device() {
        let (sessions, stopped) = sessions();
        let (a, ticket) = sessions.open(1, &client(10), context(5), None, 0.0, 100);
        sessions
            .install(&a, ticket, plan(), Some("job-a".into()), 0.0)
            .unwrap();
        let (b, ticket) = sessions.open(1, &client(11), context(5), None, 0.0, 100);
        sessions.install(&b, ticket, plan(), None, 0.0).unwrap();
        assert_eq!(sessions.snapshot().len(), 2);
        // The first device plays something else: its old session and job end.
        let (c, ticket) = sessions.open(1, &client(10), context(6), None, 0.0, 100);
        sessions.install(&c, ticket, plan(), None, 0.0).unwrap();
        let items: Vec<i64> = sessions
            .snapshot()
            .iter()
            .map(|s| s.context.item_id)
            .collect();
        assert_eq!(items.len(), 2);
        assert!(items.contains(&6));
        assert_eq!(*stopped.lock().unwrap(), ["job-a"]);
    }

    #[test]
    fn a_new_plan_replaces_the_old_one() {
        let (sessions, stopped) = sessions();
        let (id, ticket) = sessions.open(1, &client(10), context(5), None, 0.0, 100);
        assert_eq!(
            sessions
                .install(&id, ticket, plan(), Some("one".into()), 0.0)
                .unwrap(),
            1
        );
        assert!(sessions.target(1, &id, 1).is_some());
        // Two plans asked for; the earlier one finishes last and loses.
        let (_, first) = sessions.ask(1, &id).unwrap();
        let (_, second) = sessions.ask(1, &id).unwrap();
        assert_eq!(
            sessions
                .install(&id, second, plan(), Some("three".into()), 60.0)
                .unwrap(),
            2
        );
        assert!(
            sessions
                .install(&id, first, plan(), Some("two".into()), 30.0)
                .is_err()
        );
        assert_eq!(*stopped.lock().unwrap(), ["one", "two"]);
        // Only the plan in place is served, and only to its user.
        assert!(sessions.target(1, &id, 1).is_none());
        assert!(
            matches!(sessions.target(1, &id, 2), Some((Target::Job(job), _)) if job == "three")
        );
        assert!(sessions.target(2, &id, 2).is_none());
        assert_eq!(sessions.snapshot()[0].position, 60.0);
    }

    #[test]
    fn reports_pause_and_stop() {
        let (sessions, stopped) = sessions();
        let (id, ticket) = sessions.open(1, &client(10), context(5), None, 0.0, 100);
        sessions
            .install(&id, ticket, plan(), Some("job".into()), 0.0)
            .unwrap();
        assert_eq!(sessions.report(1, &id, 10.0, None, None, None), Some(5));
        assert!(!sessions.snapshot()[0].paused);
        // Not moving without saying why is paused.
        sessions.report(1, &id, 10.0, None, None, None);
        assert!(sessions.snapshot()[0].paused);
        sessions.report(1, &id, 10.0, None, Some(PlayerState::Playing), None);
        assert!(!sessions.snapshot()[0].paused);
        // Someone else's session isn't theirs to report on.
        assert_eq!(sessions.report(2, &id, 1.0, None, None, None), None);
        assert_eq!(
            sessions.report(1, &id, 12.0, None, Some(PlayerState::Stopped), None),
            Some(5)
        );
        assert!(sessions.snapshot().is_empty());
        assert_eq!(*stopped.lock().unwrap(), ["job"]);
        assert_eq!(sessions.report(1, &id, 12.0, None, None, None), None);
    }

    #[test]
    fn closing_takes_the_owner() {
        let (sessions, stopped) = sessions();
        let (id, ticket) = sessions.open(1, &client(10), context(5), None, 0.0, 100);
        sessions
            .install(&id, ticket, plan(), Some("job".into()), 0.0)
            .unwrap();
        assert!(!sessions.close(2, &id));
        assert!(sessions.close(1, &id));
        assert!(!sessions.close(1, &id));
        assert_eq!(*stopped.lock().unwrap(), ["job"]);
    }

    #[test]
    fn local_addresses() {
        for local in [
            "127.0.0.1",
            "192.168.1.4",
            "10.0.0.2",
            "::1",
            "fd00::5",
            "fe80::1",
        ] {
            assert!(is_local(local.parse().unwrap()), "{local}");
        }
        for remote in ["8.8.8.8", "2001:db8::1", "::ffff:1.2.3.4"] {
            assert!(!is_local(remote.parse().unwrap()), "{remote}");
        }
        assert!(is_local("::ffff:192.168.0.9".parse().unwrap()));
    }

    #[test]
    fn names_browsers() {
        let firefox =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";
        assert_eq!(describe_agent(firefox), "Firefox on Windows");
        let edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36 Edg/130.0";
        assert_eq!(describe_agent(edge), "Edge on Windows");
        let safari = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
        assert_eq!(describe_agent(safari), "Safari on macOS");
        assert_eq!(describe_agent("curl/8"), "Web browser");
    }
}
