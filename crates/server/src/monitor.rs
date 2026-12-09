//! The server's load over the last hour, for the graphs on Activity: media
//! bandwidth to this network and beyond it, and CPU and memory for the server
//! (with its ffmpegs) and for the whole machine. Kept in memory only.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use utoipa::ToSchema;

use crate::sessions::Sessions;
use crate::transcode::Transcoder;

pub const INTERVAL: Duration = Duration::from_secs(5);
/// An hour of samples.
const KEEP: usize = 720;

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Sample {
    /// Unix seconds.
    pub at: i64,
    /// Media sent to this network, in bit/s.
    pub local_bps: f64,
    /// Media sent beyond it, in bit/s.
    pub remote_bps: f64,
    /// The server and its ffmpegs, as a percentage of the whole machine.
    pub cpu_server: f32,
    /// Everything on the machine, as a percentage.
    pub cpu_system: f32,
    /// The server and its ffmpegs, in bytes.
    pub memory_server: u64,
    pub memory_system: u64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MonitorPage {
    pub interval_seconds: u64,
    pub cpus: usize,
    pub memory_total: u64,
    /// Oldest first.
    pub samples: Vec<Sample>,
}

#[derive(Clone, Default)]
pub struct Monitor {
    inner: Arc<Mutex<History>>,
}

#[derive(Default)]
struct History {
    cpus: usize,
    memory_total: u64,
    samples: VecDeque<Sample>,
}

impl Monitor {
    /// The samples after `since` (unix seconds), or all of them.
    pub fn page(&self, since: Option<i64>) -> MonitorPage {
        let history = self.inner.lock().unwrap();
        MonitorPage {
            interval_seconds: INTERVAL.as_secs(),
            cpus: history.cpus,
            memory_total: history.memory_total,
            samples: history
                .samples
                .iter()
                .filter(|s| since.is_none_or(|since| s.at > since))
                .cloned()
                .collect(),
        }
    }

    /// Samples every [`INTERVAL`] on a thread of its own (reading the
    /// system's counters blocks), and ends quiet streams.
    pub fn spawn(&self, sessions: Sessions, transcoder: Transcoder) {
        let inner = self.inner.clone();
        let spawned = std::thread::Builder::new()
            .name("monitor".into())
            .spawn(move || {
                let mut system = System::new().ok();
                if system.is_none() {
                    tracing::warn!("can't read CPU and memory use; only bandwidth is graphed");
                }
                let own = sysinfo::get_current_pid().ok();
                let mut last = Instant::now();
                let mut last_traffic = sessions.traffic();
                loop {
                    std::thread::sleep(INTERVAL);
                    sessions.tick();
                    let elapsed = last.elapsed().as_secs_f64();
                    last = Instant::now();
                    let traffic = sessions.traffic();
                    let rate = |now: u64, before: u64| (now - before) as f64 * 8.0 / elapsed;
                    let mut sample = Sample {
                        at: cabinet_core::catalog::now(),
                        local_bps: rate(traffic.0, last_traffic.0),
                        remote_bps: rate(traffic.1, last_traffic.1),
                        cpu_server: 0.0,
                        cpu_system: 0.0,
                        memory_server: 0,
                        memory_system: 0,
                    };
                    last_traffic = traffic;
                    let mut cpus = 0;
                    let mut memory_total = 0;
                    if let Some(system) = system.as_mut() {
                        let mut pids: Vec<Pid> =
                            transcoder.pids().into_iter().map(Pid::from_u32).collect();
                        pids.extend(own);
                        measure(system, &pids, &mut sample);
                        cpus = system.cpus().len();
                        memory_total = system.total_memory();
                    }
                    let mut history = inner.lock().unwrap();
                    history.cpus = cpus;
                    history.memory_total = memory_total;
                    history.samples.push_back(sample);
                    while history.samples.len() > KEEP {
                        history.samples.pop_front();
                    }
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "can't start the monitor");
        }
    }
}

/// CPU and memory use, of the server and its ffmpegs (`pids`) and of everything.
fn measure(system: &mut System, pids: &[Pid], sample: &mut Sample) {
    system.refresh_cpu_usage();
    system.refresh_memory();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(pids),
        true,
        ProcessRefreshKind::nothing().with_cpu().with_memory(),
    );
    let cpus = system.cpus().len().max(1);
    let (cpu, memory) = pids
        .iter()
        .filter_map(|pid| system.process(*pid))
        .fold((0.0, 0), |(cpu, memory), p| {
            (cpu + p.cpu_usage(), memory + p.memory())
        });
    // A process's use is of one CPU; the machine's is of all of them.
    sample.cpu_server = (cpu / cpus as f32).min(100.0);
    sample.cpu_system = system.global_cpu_usage();
    sample.memory_server = memory;
    sample.memory_system = system.used_memory();
}
