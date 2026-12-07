//! What's playing right now, for the dashboard on Activity: one stream per
//! client, from the player asking how to play an item until it says it stopped
//! or goes quiet.
//!
//! Players report progress every 10–15 seconds, paused or not, so a stream
//! nothing has heard of for [`QUIET`] is gone. Bytes served for a stream's file
//! or HLS session count towards its bitrate and the server's bandwidth.
//!
//! Nothing here is stored: it's what's happening, not history (that's the
//! activity log's play sessions).

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, header};
use cabinet_core::catalog::{EpisodeNumber, PlayContext};
use cabinet_core::playback::{Decision, Mode, StreamOutput, Version};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::AppState;
use crate::api::ApiError;

/// How long a stream lasts without a report.
const QUIET: Duration = Duration::from_secs(45);
/// How many samples a stream's bitrate is averaged over.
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
            address: client_address(parts),
        })
    }
}

/// Just the address a request came from, for counting bandwidth.
pub struct Address(pub Option<IpAddr>);

impl<S: Send + Sync> FromRequestParts<S> for Address {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Ok(Address(client_address(parts)))
    }
}

/// The address a request came from. Behind a proxy on the local network,
/// whoever the proxy says it's forwarding for.
pub fn client_address(parts: &Parts) -> Option<IpAddr> {
    let peer = parts
        .extensions
        .get::<ConnectInfo<std::net::SocketAddr>>()
        .map(|c| c.0.ip())?;
    if !is_local(peer) {
        return Some(peer);
    }
    let forwarded = |name: &str| {
        parts
            .headers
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

/// What the stream plays and how, from the player's request to play it.
#[derive(Clone)]
pub struct Plan {
    pub file: i64,
    pub mode: Mode,
    pub reasons: Vec<String>,
    pub source: Source,
    pub output: Option<StreamOutput>,
    /// The HLS session, when not playing the file directly.
    pub hls: Option<String>,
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

/// What a client started playing.
pub struct Started {
    pub context: PlayContext,
    pub plan: Option<Plan>,
    pub position: f64,
    pub duration: Option<f64>,
}

struct Stream {
    id: u64,
    user: i64,
    context: PlayContext,
    client: String,
    address: Option<IpAddr>,
    /// None when the stream is only known from progress reports, such as
    /// after the server restarted mid-play.
    plan: Option<Plan>,
    position: f64,
    duration: Option<f64>,
    paused: bool,
    started_at: i64,
    last_seen: Instant,
    bytes: Arc<AtomicU64>,
    /// Byte totals at the last few samples, oldest first.
    samples: VecDeque<(Instant, u64)>,
}

impl Stream {
    fn bitrate_kbps(&self) -> Option<f64> {
        let (first_at, first) = self.samples.front()?;
        let (last_at, last) = self.samples.back()?;
        let seconds = last_at.duration_since(*first_at).as_secs_f64();
        (seconds > 0.0).then(|| (last - first) as f64 * 8.0 / 1000.0 / seconds)
    }
}

/// One stream as it is now.
pub struct Snapshot {
    pub id: u64,
    pub user: i64,
    pub context: PlayContext,
    pub client: String,
    pub address: Option<IpAddr>,
    pub plan: Option<Plan>,
    pub position: f64,
    pub duration: Option<f64>,
    pub paused: bool,
    pub started_at: i64,
    pub bitrate_kbps: Option<f64>,
}

/// The item a stream plays, as the API shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PlayingItem {
    pub id: i64,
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
            kind: c.kind.clone(),
            title: c.title.clone(),
            year: c.year,
            series_id: c.series_id,
            series_title: c.series_title.clone(),
            number: c.number.clone(),
        }
    }
}

#[derive(Clone, Default)]
pub struct NowPlaying {
    streams: Arc<Mutex<HashMap<String, Stream>>>,
    traffic: Arc<Traffic>,
    next_id: Arc<AtomicU64>,
}

fn key(user: i64, client: &Client) -> String {
    match client.session {
        Some(session) => format!("{user}:{session}"),
        None => format!("{user}:-"),
    }
}

impl NowPlaying {
    /// A player started playing an item, or started it again (seeking past
    /// what's converted, another version or quality). It replaces whatever the
    /// same client was playing.
    pub fn start(&self, user: i64, client: &Client, started: Started, now: i64) {
        let Started {
            context,
            plan,
            position,
            duration,
        } = started;
        let key = key(user, client);
        let mut streams = self.streams.lock().unwrap();
        // The same item again keeps its start and its byte count.
        let earlier = streams
            .remove(&key)
            .filter(|s| s.context.item_id == context.item_id);
        let id = earlier
            .as_ref()
            .map(|s| s.id)
            .unwrap_or_else(|| self.next_id.fetch_add(1, Ordering::Relaxed) + 1);
        let (bytes, samples, started_at) = match earlier {
            Some(s) => (s.bytes, s.samples, s.started_at),
            None => (Arc::default(), VecDeque::new(), now),
        };
        streams.insert(
            key,
            Stream {
                id,
                user,
                context,
                client: client.name.clone(),
                address: client.address,
                plan,
                position,
                duration,
                paused: false,
                started_at,
                last_seen: Instant::now(),
                bytes,
                samples,
            },
        );
    }

    /// A progress report. False when the client isn't known to be playing
    /// this item, so the caller can start it.
    pub fn report(
        &self,
        user: i64,
        client: &Client,
        item: i64,
        position: f64,
        duration: Option<f64>,
        state: Option<PlayerState>,
    ) -> bool {
        let key = key(user, client);
        let mut streams = self.streams.lock().unwrap();
        if state == Some(PlayerState::Stopped) {
            streams.remove(&key);
            return true;
        }
        let Some(stream) = streams.get_mut(&key).filter(|s| s.context.item_id == item) else {
            return false;
        };
        // Players that don't say whether they're paused: not moving is paused.
        stream.paused = match state {
            Some(state) => state == PlayerState::Paused,
            None => (position - stream.position).abs() < 0.5,
        };
        stream.position = position;
        stream.duration = duration.or(stream.duration);
        stream.address = client.address.or(stream.address);
        stream.last_seen = Instant::now();
        true
    }

    /// An HLS session was stopped: the stream it served is over, unless the
    /// player has already moved on to another session.
    pub fn hls_stopped(&self, hls: &str) {
        self.streams
            .lock()
            .unwrap()
            .retain(|_, s| s.plan.as_ref().and_then(|p| p.hls.as_deref()) != Some(hls));
    }

    /// Counts bytes sent of a file played directly.
    pub fn counter_for_file(&self, user: i64, file: i64) -> Option<Arc<AtomicU64>> {
        self.counter(|s| {
            s.user == user
                && s.plan
                    .as_ref()
                    .is_some_and(|p| p.file == file && p.mode == Mode::Direct)
        })
    }

    /// Counts bytes sent of an HLS session.
    pub fn counter_for_hls(&self, user: i64, hls: &str) -> Option<Arc<AtomicU64>> {
        self.counter(|s| {
            s.user == user && s.plan.as_ref().and_then(|p| p.hls.as_deref()) == Some(hls)
        })
    }

    fn counter(&self, wanted: impl Fn(&Stream) -> bool) -> Option<Arc<AtomicU64>> {
        let streams = self.streams.lock().unwrap();
        streams
            .values()
            .find(|s| wanted(s))
            .map(|s| s.bytes.clone())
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

    /// Ends quiet streams and takes a sample of each one's bytes, for its bitrate.
    pub fn tick(&self) {
        let now = Instant::now();
        let mut streams = self.streams.lock().unwrap();
        streams.retain(|_, s| now.duration_since(s.last_seen) < QUIET);
        for stream in streams.values_mut() {
            stream
                .samples
                .push_back((now, stream.bytes.load(Ordering::Relaxed)));
            while stream.samples.len() > RATE_SAMPLES {
                stream.samples.pop_front();
            }
        }
    }

    /// Every stream, longest playing first.
    pub fn snapshot(&self) -> Vec<Snapshot> {
        let streams = self.streams.lock().unwrap();
        let mut all: Vec<Snapshot> = streams
            .values()
            .map(|s| Snapshot {
                id: s.id,
                user: s.user,
                context: s.context.clone(),
                client: s.client.clone(),
                address: s.address,
                plan: s.plan.clone(),
                position: s.position,
                duration: s.duration,
                paused: s.paused,
                started_at: s.started_at,
                bitrate_kbps: s.bitrate_kbps(),
            })
            .collect();
        all.sort_by_key(|s| (s.started_at, s.id));
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(item: i64) -> PlayContext {
        PlayContext {
            item_id: item,
            kind: "movie".into(),
            title: "A film".into(),
            year: None,
            series_id: None,
            series_title: None,
            number: None,
            next: None,
        }
    }

    fn started(item: i64, position: f64) -> Started {
        Started {
            context: context(item),
            plan: None,
            position,
            duration: None,
        }
    }

    fn client(session: i64) -> Client {
        Client {
            session: Some(session),
            name: "TV".into(),
            address: None,
        }
    }

    #[test]
    fn one_stream_per_client() {
        let playing = NowPlaying::default();
        playing.start(1, &client(10), started(5, 0.0), 100);
        playing.start(1, &client(11), started(5, 0.0), 100);
        assert_eq!(playing.snapshot().len(), 2);
        playing.start(1, &client(10), started(6, 0.0), 100);
        let items: Vec<i64> = playing
            .snapshot()
            .iter()
            .map(|s| s.context.item_id)
            .collect();
        assert_eq!(items.len(), 2);
        assert!(items.contains(&6));
    }

    #[test]
    fn reports_pause_and_stop() {
        let playing = NowPlaying::default();
        playing.start(1, &client(10), started(5, 0.0), 100);
        assert!(playing.report(1, &client(10), 5, 10.0, None, None));
        assert!(!playing.snapshot()[0].paused);
        // Not moving without saying why is paused.
        assert!(playing.report(1, &client(10), 5, 10.0, None, None));
        assert!(playing.snapshot()[0].paused);
        assert!(playing.report(1, &client(10), 5, 10.0, None, Some(PlayerState::Playing)));
        assert!(!playing.snapshot()[0].paused);
        // Another item from the same client isn't this stream.
        assert!(!playing.report(1, &client(10), 6, 1.0, None, None));
        assert!(playing.report(1, &client(10), 5, 12.0, None, Some(PlayerState::Stopped)));
        assert!(playing.snapshot().is_empty());
    }

    #[test]
    fn restarting_keeps_the_start() {
        let playing = NowPlaying::default();
        playing.start(1, &client(10), started(5, 0.0), 100);
        let id = playing.snapshot()[0].id;
        playing.start(1, &client(10), started(5, 600.0), 200);
        let stream = &playing.snapshot()[0];
        assert_eq!((stream.id, stream.started_at), (id, 100));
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
