//! Background work: one runner for every kind of task, with history, progress
//! and coalescing. Design: `docs/tasks.md`.
//!
//! A task's work is computed from current state when it runs, so a task left
//! running by a stopped server just runs again. One task per kind and scope runs
//! at a time, with at most one more queued after it; requests while one is
//! queued are folded into that one, so a burst of requests never queues a burst
//! of runs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use sqlx::{SqliteConnection, SqlitePool};
use tokio::sync::watch;
use tracing::Instrument;

use crate::artwork::ArtworkStore;
use crate::matcher::MatchSettings;
use crate::metadata::omdb::Omdb;
use crate::metadata::{Priority, Provider, with_priority};
use crate::scan::{self, Prober};
use crate::thumbnails::Thumbnailer;
use crate::trickplay::Trickplayer;

pub mod history;
mod lane;
pub mod log;

use lane::{Lane, Rank, Turn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Scan,
    MetadataRefresh,
    Thumbnails,
    /// Preview frames for scrubbing.
    Trickplay,
    /// Reading where each file's video can be cut, after the probe.
    Index,
    Artwork,
    /// Importing what's new in a library's inbox.
    Inbox,
    /// Measuring how fast the server converts video, for the whole server.
    TranscodeBenchmark,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Scan => "scan",
            Kind::MetadataRefresh => "metadata_refresh",
            Kind::Thumbnails => "thumbnails",
            Kind::Trickplay => "trickplay",
            Kind::Index => "index",
            Kind::Artwork => "artwork",
            Kind::Inbox => "inbox",
            Kind::TranscodeBenchmark => "transcode_benchmark",
        }
    }

    pub fn parse(kind: &str) -> Option<Kind> {
        match kind {
            "scan" => Some(Kind::Scan),
            "metadata_refresh" => Some(Kind::MetadataRefresh),
            "thumbnails" => Some(Kind::Thumbnails),
            "trickplay" => Some(Kind::Trickplay),
            "index" => Some(Kind::Index),
            "artwork" => Some(Kind::Artwork),
            "inbox" => Some(Kind::Inbox),
            "transcode_benchmark" => Some(Kind::TranscodeBenchmark),
            _ => None,
        }
    }

    /// Heavy tasks run one at a time and give way to playback.
    fn is_heavy(self) -> bool {
        matches!(
            self,
            Kind::Thumbnails | Kind::Trickplay | Kind::TranscodeBenchmark
        )
    }

    /// How its requests to the metadata provider rank. New files, and a refresh
    /// someone asked for, go before the scheduled refresh.
    fn provider_priority(self, trigger: Trigger) -> Priority {
        match self {
            Kind::Scan | Kind::Inbox => Priority::Matching,
            Kind::MetadataRefresh if trigger == Trigger::Manual => Priority::Matching,
            _ => Priority::Background,
        }
    }

    /// Whether it stops when asked once it's running. A scan runs to the end.
    pub fn can_cancel(self) -> bool {
        matches!(
            self,
            Kind::MetadataRefresh
                | Kind::Thumbnails
                | Kind::Trickplay
                | Kind::Index
                | Kind::Artwork
                | Kind::Inbox
                | Kind::TranscodeBenchmark
        )
    }
}

/// What a task works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Root(i64),
    Library(i64),
    /// The whole server.
    Server,
}

impl Scope {
    /// The task row's `root_id` and `library_id`.
    fn columns(self) -> (Option<i64>, Option<i64>) {
        match self {
            Scope::Root(id) => (Some(id), None),
            Scope::Library(id) => (None, Some(id)),
            Scope::Server => (None, None),
        }
    }

    /// From the task row's scope columns; none for an item or a file, which
    /// no kind works on yet.
    fn from_columns(
        root_id: Option<i64>,
        library_id: Option<i64>,
        narrower: bool,
    ) -> Option<Scope> {
        match (root_id, library_id) {
            (Some(id), _) => Some(Scope::Root(id)),
            (None, Some(id)) => Some(Scope::Library(id)),
            (None, None) if narrower => None,
            (None, None) => Some(Scope::Server),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Added,
    Manual,
    Scheduled,
    Watch,
}

impl Trigger {
    pub fn as_str(self) -> &'static str {
        match self {
            Trigger::Added => "added",
            Trigger::Manual => "manual",
            Trigger::Scheduled => "scheduled",
            Trigger::Watch => "watch",
        }
    }

    pub fn parse(trigger: &str) -> Option<Trigger> {
        match trigger {
            "added" => Some(Trigger::Added),
            "manual" => Some(Trigger::Manual),
            "scheduled" => Some(Trigger::Scheduled),
            "watch" => Some(Trigger::Watch),
            _ => None,
        }
    }
}

/// How far a running task is. Kept in memory only.
#[derive(Debug, Clone, Default)]
pub struct Progress {
    /// The kind's own step name; empty before the first update.
    pub phase: &'static str,
    pub done: usize,
    /// Zero while unknown.
    pub total: usize,
}

/// A task running now.
#[derive(Debug, Clone)]
pub struct Running {
    pub task_id: i64,
    pub trigger: Trigger,
    pub started_at: i64,
    pub progress: Progress,
    /// Another run of the same kind and scope is due after this one.
    pub queued: bool,
    /// Asked to stop, and will at the next item.
    pub cancelling: bool,
}

/// How a task ended.
pub struct Finished {
    pub state: Ended,
    pub outcome: Option<Value>,
    /// Why it failed, or a problem worth showing even though it finished.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Ok,
    Failed,
    Cancelled,
}

impl Ended {
    fn as_str(self) -> &'static str {
        match self {
            Ended::Ok => "ok",
            Ended::Failed => "failed",
            Ended::Cancelled => "cancelled",
        }
    }
}

/// What tasks need from the rest of the server.
#[derive(Clone)]
pub struct Services {
    pub prober: Prober,
    /// Without a provider, scans still link files in folders already identified;
    /// new folders wait until one is configured.
    pub provider: Provider,
    pub match_settings: MatchSettings,
    /// Ratings, refreshed along with metadata when set.
    pub omdb: Option<Omdb>,
    /// Without this, scans don't ask for thumbnails.
    pub thumbnailer: Option<Thumbnailer>,
    /// Without this, scans don't ask for preview frames.
    pub trickplayer: Option<Trickplayer>,
    /// Without this, nothing asks for artwork to be downloaded ahead of time.
    pub artwork: Option<ArtworkStore>,
    /// Whether anything is being transcoded for playback now; heavy tasks wait.
    pub transcoding: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Seconds an inbox file must stay unchanged before it's imported.
    pub inbox_settle: i64,
    /// Without this, transcoding speed isn't measured.
    pub benchmarker: Option<crate::benchmark::Benchmarker>,
}

impl Default for Services {
    fn default() -> Self {
        Services {
            prober: Prober::default(),
            provider: Provider::None,
            match_settings: MatchSettings::default(),
            omdb: None,
            thumbnailer: None,
            trickplayer: None,
            artwork: None,
            transcoding: Arc::new(|| false),
            inbox_settle: crate::imports::SETTLE_SECONDS,
            benchmarker: None,
        }
    }
}

type Key = (Kind, Scope);

struct Slot {
    running: Running,
    /// A heavy task that hasn't had the lane yet, so it hasn't looked for work.
    waiting: bool,
    queued: Option<(i64, Trigger)>,
    /// Turns true to stop the running task.
    cancel: watch::Sender<bool>,
}

/// What came of asking to stop a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cancel {
    /// It hadn't started, and now won't.
    Cancelled,
    /// It stops at the next item.
    Stopping,
    /// It's running, and this kind runs to the end.
    CantStop,
    /// It isn't queued or running.
    NotOpen,
}

struct Inner {
    pool: SqlitePool,
    services: Services,
    slots: Mutex<HashMap<Key, Slot>>,
    /// Held while a request decides whether to start, queue or fold, so two
    /// requests can't both queue a run.
    requesting: tokio::sync::Mutex<()>,
    /// The heavy lane: taken while a heavy task works.
    heavy: Lane,
}

#[derive(Clone)]
pub struct Tasks {
    inner: Arc<Inner>,
}

/// A running task's view of the runner.
#[derive(Clone)]
pub struct Handle {
    tasks: Tasks,
    key: Key,
    id: i64,
    trigger: Trigger,
    cancel: watch::Receiver<bool>,
    /// The heavy lane, while a heavy task has it.
    turn: Arc<Mutex<Option<Turn>>>,
}

impl Handle {
    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.tasks.inner.pool
    }

    pub fn services(&self) -> &Services {
        &self.tasks.inner.services
    }

    pub fn tasks(&self) -> &Tasks {
        &self.tasks
    }

    pub fn progress(&self, update: impl FnOnce(&mut Progress)) {
        if let Some(slot) = self.tasks.inner.slots.lock().unwrap().get_mut(&self.key) {
            update(&mut slot.running.progress);
        }
    }

    pub fn trigger(&self) -> Trigger {
        self.trigger
    }

    /// Whether someone asked this task to stop; check between items.
    pub fn cancelled(&self) -> bool {
        *self.cancel.borrow()
    }

    /// Asks for another task.
    pub async fn request(
        &self,
        kind: Kind,
        scope: Scope,
        trigger: Trigger,
    ) -> Result<bool, sqlx::Error> {
        self.tasks.request(kind, scope, trigger).await
    }

    /// Returns once nothing is being transcoded, or the task is told to stop.
    /// Heavy tasks call this before each item, or [`Handle::wait_for_turn`].
    pub async fn wait_for_playback(&self) {
        let transcoding = &self.services().transcoding;
        if !transcoding() {
            return;
        }
        tracing::info!("waiting for playback to finish");
        self.progress(|p| p.phase = "waiting for playback");
        while transcoding() && !self.cancelled() {
            tokio::time::sleep(PLAYBACK_CHECK).await;
        }
    }

    /// Returns once nothing is being transcoded and no more important heavy
    /// task is waiting, or the task is told to stop. Heavy tasks that take long
    /// call this before each file. It can take hours, so check the file with
    /// [`Handle::file_unchanged`] afterwards.
    pub async fn wait_for_turn(&self) {
        let rank = Rank::new(self.key.0, self.trigger);
        let lane = &self.tasks.inner.heavy;
        loop {
            self.wait_for_playback().await;
            if self.cancelled() || !lane.wanted_above(rank) {
                return;
            }
            tracing::info!("letting a more important task go first");
            self.progress(|p| p.phase = "waiting for another task");
            // Dropping the turn hands it over.
            self.turn.lock().unwrap().take();
            let mut cancel = self.cancel.clone();
            let turn = tokio::select! {
                turn = lane.ask(self.id, rank) => turn.expect(PASSED_ON),
                _ = cancel.wait_for(|cancelled| *cancelled) => {
                    return;
                }
            };
            *self.turn.lock().unwrap() = Some(turn);
        }
    }

    /// Whether a file is still there as it was when the task listed it.
    pub async fn file_unchanged(
        &self,
        file_id: i64,
        size: i64,
        mtime: i64,
    ) -> Result<bool, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM media_file
                 WHERE id = ? AND size = ? AND mtime = ? AND status = 'present')",
        )
        .bind(file_id)
        .bind(size)
        .bind(mtime)
        .fetch_one(self.pool())
        .await
    }
}

/// Every turn in the heavy lane is handed to the next task when it's dropped.
const PASSED_ON: &str = "whoever has the lane passes it on";

/// How often a heavy task looks whether playback has finished.
const PLAYBACK_CHECK: Duration = Duration::from_secs(1);

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn running(task_id: i64, trigger: Trigger) -> Running {
    Running {
        task_id,
        trigger,
        started_at: now(),
        progress: Progress::default(),
        queued: false,
        cancelling: false,
    }
}

/// Queues a task for a server that isn't running: [`Tasks::resume`] starts it.
pub async fn queue(
    pool: &SqlitePool,
    kind: Kind,
    scope: Scope,
    trigger: Trigger,
) -> Result<i64, sqlx::Error> {
    let (root_id, library_id) = scope.columns();
    sqlx::query_scalar(
        "INSERT INTO task (kind, root_id, library_id, trigger) VALUES (?, ?, ?, ?) RETURNING id",
    )
    .bind(kind.as_str())
    .bind(root_id)
    .bind(library_id)
    .bind(trigger.as_str())
    .fetch_one(pool)
    .await
}

impl Tasks {
    pub fn new(pool: SqlitePool, services: Services) -> Tasks {
        Tasks {
            inner: Arc::new(Inner {
                pool,
                services,
                slots: Mutex::new(HashMap::new()),
                requesting: tokio::sync::Mutex::new(()),
                heavy: Lane::default(),
            }),
        }
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.inner.pool
    }

    /// Runs tasks a previous process left running or queued.
    pub async fn resume(&self) -> Result<(), sqlx::Error> {
        let _requesting = self.inner.requesting.lock().await;
        let pool = &self.inner.pool;
        sqlx::query("UPDATE task SET state = 'queued', started_at = NULL WHERE state = 'running'")
            .execute(pool)
            .await?;
        type Open = (i64, String, Option<i64>, Option<i64>, bool, String);
        let open: Vec<Open> = sqlx::query_as(
            "SELECT id, kind, root_id, library_id, item_id IS NOT NULL OR file_id IS NOT NULL,
                    trigger
             FROM task WHERE state = 'queued' ORDER BY id",
        )
        .fetch_all(pool)
        .await?;
        for (id, kind, root_id, library_id, narrower, trigger) in open {
            let parsed = Kind::parse(&kind)
                .zip(Scope::from_columns(root_id, library_id, narrower))
                .zip(Trigger::parse(&trigger));
            let Some((key, trigger)) = parsed else {
                sqlx::query(
                    "UPDATE task SET state = 'cancelled', finished_at = unixepoch(),
                         error = 'This version of Media Cabinet can''t run this task.'
                     WHERE id = ?",
                )
                .bind(id)
                .execute(pool)
                .await?;
                continue;
            };
            if self.fold(key, trigger).await? {
                sqlx::query("DELETE FROM task WHERE id = ?")
                    .bind(id)
                    .execute(pool)
                    .await?;
                continue;
            }
            self.start_or_queue(key, id, trigger);
        }
        Ok(())
    }

    /// Runs `kind` on `scope` now, or once more after the one running. Returns
    /// true if it started now.
    pub async fn request(
        &self,
        kind: Kind,
        scope: Scope,
        trigger: Trigger,
    ) -> Result<bool, sqlx::Error> {
        let key = (kind, scope);
        let _requesting = self.inner.requesting.lock().await;
        if self.fold(key, trigger).await? {
            return Ok(false);
        }
        let id = queue(&self.inner.pool, kind, scope, trigger).await?;
        Ok(self.start_or_queue(key, id, trigger))
    }

    /// Whether a task that hasn't started covers a request for `key`. One asked
    /// for by hand makes that task a manual one, so it goes first and tries
    /// again what failed before. Callers hold `requesting`.
    async fn fold(&self, key: Key, trigger: Trigger) -> Result<bool, sqlx::Error> {
        let by_hand = trigger == Trigger::Manual;
        let raised = {
            let mut slots = self.inner.slots.lock().unwrap();
            let Some(slot) = slots.get_mut(&key) else {
                return Ok(false);
            };
            let (id, current) = if slot.waiting && !slot.running.cancelling {
                (slot.running.task_id, &mut slot.running.trigger)
            } else if let Some((id, current)) = &mut slot.queued {
                (*id, current)
            } else {
                return Ok(false);
            };
            if !by_hand || *current == Trigger::Manual {
                return Ok(true);
            }
            *current = Trigger::Manual;
            self.inner
                .heavy
                .set_rank(id, Rank::new(key.0, Trigger::Manual));
            id
        };
        sqlx::query("UPDATE task SET trigger = ? WHERE id = ?")
            .bind(Trigger::Manual.as_str())
            .bind(raised)
            .execute(&self.inner.pool)
            .await?;
        Ok(true)
    }

    /// Callers hold `requesting` and have checked nothing is queued for `key`.
    fn start_or_queue(&self, key: Key, id: i64, trigger: Trigger) -> bool {
        let mut slots = self.inner.slots.lock().unwrap();
        if let Some(slot) = slots.get_mut(&key) {
            slot.queued = Some((id, trigger));
            slot.running.queued = true;
            return false;
        }
        slots.insert(
            key,
            Slot {
                running: running(id, trigger),
                waiting: key.0.is_heavy(),
                queued: None,
                cancel: watch::Sender::new(false),
            },
        );
        drop(slots);
        tokio::spawn(self.clone().run(key));
        true
    }

    pub fn running(&self, kind: Kind, scope: Scope) -> Option<Running> {
        self.inner
            .slots
            .lock()
            .unwrap()
            .get(&(kind, scope))
            .map(|s| s.running.clone())
    }

    /// Every task running now, with its kind and scope.
    pub fn all_running(&self) -> Vec<(Kind, Scope, Running)> {
        self.inner
            .slots
            .lock()
            .unwrap()
            .iter()
            .map(|((kind, scope), s)| (*kind, *scope, s.running.clone()))
            .collect()
    }

    /// Stops a task: one that hasn't started won't, one running stops at its next item.
    pub async fn cancel(&self, id: i64) -> Result<Cancel, sqlx::Error> {
        let _requesting = self.inner.requesting.lock().await;
        {
            let mut slots = self.inner.slots.lock().unwrap();
            let found = slots.iter_mut().find(|(_, slot)| {
                slot.running.task_id == id || slot.queued.is_some_and(|(queued, _)| queued == id)
            });
            let Some(((kind, _), slot)) = found else {
                return Ok(Cancel::NotOpen);
            };
            if slot.running.task_id == id {
                if !kind.can_cancel() {
                    return Ok(Cancel::CantStop);
                }
                slot.cancel.send_replace(true);
                slot.running.cancelling = true;
                return Ok(Cancel::Stopping);
            }
            slot.queued = None;
            slot.running.queued = false;
        }
        sqlx::query("UPDATE task SET state = 'cancelled', finished_at = unixepoch() WHERE id = ?")
            .bind(id)
            .execute(&self.inner.pool)
            .await?;
        Ok(Cancel::Cancelled)
    }

    /// Waits until nothing of `kind` on `scope` is running or queued.
    pub async fn wait_idle(&self, kind: Kind, scope: Scope) {
        while self.running(kind, scope).is_some() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn run(self, key: Key) {
        loop {
            let id = self.inner.slots.lock().unwrap()[&key].running.task_id;
            if let Err(err) = self.run_one(key, id).await {
                tracing::error!(task_id = id, kind = key.0.as_str(), error = %err, "task bookkeeping failed");
            }
            let mut slots = self.inner.slots.lock().unwrap();
            let slot = slots.get_mut(&key).expect("running tasks stay registered");
            match slot.queued.take() {
                Some((next, trigger)) => {
                    slot.running = running(next, trigger);
                    slot.waiting = key.0.is_heavy();
                    slot.cancel = watch::Sender::new(false);
                }
                None => {
                    slots.remove(&key);
                    return;
                }
            }
        }
    }

    /// One run, in a span that sends what it logs to the task's log.
    async fn run_one(&self, key: Key, id: i64) -> Result<(), sqlx::Error> {
        // At error level, so a quieter log filter doesn't lose the span and with
        // it the warnings logged inside.
        let span = tracing::error_span!(log::SPAN_NAME, task_id = id, kind = key.0.as_str());
        self.run_in_span(key, id).instrument(span).await
    }

    async fn run_in_span(&self, key: Key, id: i64) -> Result<(), sqlx::Error> {
        let pool = &self.inner.pool;
        let (kind, scope) = key;
        let (asked, mut cancel) = {
            let slots = self.inner.slots.lock().unwrap();
            let slot = &slots[&key];
            // In line before the slots are let go, so a request that raises
            // this task finds it there.
            let asked = kind.is_heavy().then(|| {
                let rank = Rank::new(kind, slot.running.trigger);
                self.inner.heavy.ask(id, rank)
            });
            (asked, slot.cancel.subscribe())
        };
        // Stays queued while it waits for the heavy lane. It can be cancelled
        // meanwhile, however long the task ahead of it takes.
        let turn = if let Some(asked) = asked {
            tokio::select! {
                turn = asked => Some(turn.expect(PASSED_ON)),
                _ = cancel.wait_for(|cancelled| *cancelled) => None,
            }
        } else {
            None
        };
        let turn = Arc::new(Mutex::new(turn));
        // From here on a new request needs another run. Someone may have asked
        // for this one while it waited.
        let trigger = {
            let mut slots = self.inner.slots.lock().unwrap();
            let slot = slots.get_mut(&key).expect("running tasks stay registered");
            slot.waiting = false;
            slot.running.trigger
        };
        let finished = if *cancel.borrow() {
            Finished {
                state: Ended::Cancelled,
                outcome: None,
                error: None,
            }
        } else {
            let started = sqlx::query(
                "UPDATE task SET state = 'running', started_at = unixepoch()
                 WHERE id = ? AND state = 'queued'",
            )
            .bind(id)
            .execute(pool)
            .await?;
            if started.rows_affected() == 0 {
                // Removed along with its scope.
                return Ok(());
            }
            tracing::info!(trigger = trigger.as_str(), "task started");
            let handle = Handle {
                tasks: self.clone(),
                key,
                id,
                trigger,
                cancel,
                turn: turn.clone(),
            };
            let work = async {
                match (kind, scope) {
                    (Kind::Scan, Scope::Root(root_id)) => scan::run_task(&handle, root_id).await,
                    (Kind::MetadataRefresh, Scope::Library(library_id)) => {
                        crate::metadata::refresh::run_task(&handle, library_id).await
                    }
                    (Kind::Thumbnails, Scope::Library(library_id)) => {
                        crate::thumbnails::run_task(&handle, library_id).await
                    }
                    (Kind::Trickplay, Scope::Library(library_id)) => {
                        crate::trickplay::run_task(&handle, library_id).await
                    }
                    (Kind::Index, Scope::Root(root_id)) => {
                        crate::index::run_task(&handle, root_id).await
                    }
                    (Kind::Artwork, Scope::Library(library_id)) => {
                        crate::artwork::run_task(&handle, library_id).await
                    }
                    (Kind::Inbox, Scope::Library(library_id)) => {
                        crate::inbox::run_task(&handle, library_id).await
                    }
                    (Kind::TranscodeBenchmark, Scope::Server) => {
                        crate::benchmark::run_task(&handle).await
                    }
                    _ => Ok(Finished {
                        state: Ended::Cancelled,
                        outcome: None,
                        error: Some(format!("A {} task can't run on {scope:?}.", kind.as_str())),
                    }),
                }
            };
            let ran = with_priority(kind.provider_priority(trigger), work).await;
            ran.unwrap_or_else(|e| Finished {
                state: Ended::Failed,
                outcome: None,
                error: Some(e.to_string()),
            })
        };

        let mut tx = crate::db::begin_write(pool).await?;
        sqlx::query(
            "UPDATE task SET state = ?, finished_at = unixepoch(), outcome = ?, error = ?
             WHERE id = ?",
        )
        .bind(finished.state.as_str())
        .bind(finished.outcome.as_ref().map(Value::to_string))
        .bind(&finished.error)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        finish(&mut tx, key, id, &finished).await?;
        if let Some(entry) = activity(key, id, trigger, &finished) {
            crate::activity::record(&mut tx, &entry).await?;
        }
        tx.commit().await?;
        if let Some(error) = &finished.error {
            tracing::warn!(
                task_id = id,
                kind = kind.as_str(),
                error,
                "task finished with a problem"
            );
        }
        tracing::info!(state = finished.state.as_str(), "task finished");
        Ok(())
    }
}

/// The activity entry for a task's end, for admins: failures, problems, and
/// tasks someone asked for. Routine runs that went fine aren't news.
fn activity(
    (kind, scope): Key,
    id: i64,
    trigger: Trigger,
    finished: &Finished,
) -> Option<crate::activity::NewEntry> {
    let failed = finished.state == Ended::Failed;
    if !failed && finished.error.is_none() && trigger != Trigger::Manual {
        return None;
    }
    let (root_id, library_id) = scope.columns();
    Some(crate::activity::NewEntry::admins(
        if failed {
            crate::activity::TASK_FAILED
        } else {
            crate::activity::TASK_FINISHED
        },
        now(),
        None,
        serde_json::json!({
            "task_id": id,
            "task_kind": kind.as_str(),
            "trigger": trigger.as_str(),
            "state": finished.state.as_str(),
            "error": finished.error,
            "root_id": root_id,
            "library_id": library_id,
        }),
    ))
}

/// Each kind's bookkeeping in the transaction that records the end of a task.
async fn finish(
    tx: &mut SqliteConnection,
    (kind, scope): Key,
    id: i64,
    finished: &Finished,
) -> Result<(), sqlx::Error> {
    match (kind, scope) {
        (Kind::Scan, Scope::Root(root_id)) => {
            scan::finish_task(tx, id, root_id, finished.state.as_str()).await
        }
        // Each refreshed item recorded its own changes as it went.
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_someone_waits_for_goes_before_the_scheduled_refresh() {
        let of = |kind: Kind, trigger| kind.provider_priority(trigger);
        assert_eq!(of(Kind::Scan, Trigger::Scheduled), Priority::Matching);
        assert_eq!(of(Kind::Inbox, Trigger::Scheduled), Priority::Matching);
        let refresh = Kind::MetadataRefresh;
        assert_eq!(of(refresh, Trigger::Manual), Priority::Matching);
        assert_eq!(of(refresh, Trigger::Scheduled), Priority::Background);
    }
}
