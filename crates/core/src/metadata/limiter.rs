//! Paces requests to a provider: one per interval, the waiting request with the
//! highest priority first. Someone waiting on a page goes before the scanner,
//! and the scanner before background refreshes.
//!
//! Callers set the priority for everything a future does with [`with_priority`];
//! requests made outside one are [`Priority::Background`].

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, sleep_until};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// Scheduled refreshes and other work nobody is watching.
    Background = 0,
    /// Identifying folders during a scan.
    Matching = 1,
    /// A request someone is waiting on, such as a manual match search.
    Interactive = 2,
}

tokio::task_local! {
    static PRIORITY: Priority;
}

/// Runs `fut` with its provider requests at `priority`.
pub async fn with_priority<F: Future>(priority: Priority, fut: F) -> F::Output {
    PRIORITY.scope(priority, fut).await
}

fn current() -> Priority {
    PRIORITY.try_with(|p| *p).unwrap_or(Priority::Background)
}

/// Shared by clones, so every copy of a provider waits in the same queue.
#[derive(Clone)]
pub struct Limiter {
    inner: Arc<Inner>,
}

struct Inner {
    interval: Duration,
    paused_until: Arc<Mutex<Option<Instant>>>,
    /// The dispatcher's queue, started on first use from inside a runtime.
    queue: Mutex<Option<mpsc::UnboundedSender<Waiter>>>,
}

struct Waiter {
    priority: Priority,
    ready: oneshot::Sender<()>,
}

impl Limiter {
    /// One request per `interval`.
    pub fn new(interval: Duration) -> Limiter {
        Limiter {
            inner: Arc::new(Inner {
                interval,
                paused_until: Arc::new(Mutex::new(None)),
                queue: Mutex::new(None),
            }),
        }
    }

    /// Waits for this request's turn, at the caller's priority.
    pub async fn acquire(&self) {
        let (ready, turn) = oneshot::channel();
        self.enqueue(Waiter {
            priority: current(),
            ready,
        });
        // An error means the dispatcher is gone with its runtime: go ahead.
        let _ = turn.await;
    }

    /// Holds every request back for `wait`, after the provider asked us to slow down.
    pub fn pause(&self, wait: Duration) {
        let until = Instant::now() + wait;
        let mut paused = self.inner.paused_until.lock().unwrap();
        if paused.is_none_or(|p| p < until) {
            *paused = Some(until);
        }
    }

    fn enqueue(&self, waiter: Waiter) {
        let mut queue = self.inner.queue.lock().unwrap();
        let waiter = match queue.as_ref() {
            Some(q) => match q.send(waiter) {
                Ok(()) => {
                    return;
                }
                Err(mpsc::error::SendError(waiter)) => waiter,
            },
            None => waiter,
        };
        // First use, or the runtime that ran the dispatcher has shut down
        // (tests get one each).
        let (tx, rx) = mpsc::unbounded_channel();
        tx.send(waiter).expect("the receiver is still here");
        tokio::spawn(dispatch(
            self.inner.interval,
            self.inner.paused_until.clone(),
            rx,
        ));
        *queue = Some(tx);
    }
}

/// Hands out turns until every copy of the limiter is dropped.
async fn dispatch(
    interval: Duration,
    paused_until: Arc<Mutex<Option<Instant>>>,
    mut rx: mpsc::UnboundedReceiver<Waiter>,
) {
    let mut waiting: [VecDeque<oneshot::Sender<()>>; 3] = Default::default();
    let mut next = Instant::now();
    loop {
        if waiting.iter().all(VecDeque::is_empty) {
            match rx.recv().await {
                Some(w) => waiting[w.priority as usize].push_back(w.ready),
                None => {
                    return;
                }
            }
        }
        loop {
            let paused = *paused_until.lock().unwrap();
            let until = paused.map_or(next, |p| p.max(next));
            if until <= Instant::now() {
                break;
            }
            sleep_until(until).await;
        }
        // Whatever arrived while waiting competes for this turn too.
        while let Ok(w) = rx.try_recv() {
            waiting[w.priority as usize].push_back(w.ready);
        }
        let ready = waiting.iter_mut().rev().find_map(VecDeque::pop_front);
        // A request that gave up while waiting doesn't use the turn.
        if let Some(ready) = ready
            && ready.send(()).is_ok()
        {
            next = Instant::now() + interval;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: Duration = Duration::from_millis(500);

    #[tokio::test(start_paused = true)]
    async fn paces_requests() {
        let limiter = Limiter::new(STEP);
        let start = Instant::now();
        for _ in 0..3 {
            limiter.acquire().await;
        }
        assert_eq!(start.elapsed(), STEP * 2);
    }

    #[tokio::test(start_paused = true)]
    async fn higher_priority_goes_first() {
        let limiter = Limiter::new(STEP);
        limiter.acquire().await;
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut handles = Vec::new();
        for priority in [
            Priority::Background,
            Priority::Matching,
            Priority::Interactive,
        ] {
            let limiter = limiter.clone();
            let order = order.clone();
            handles.push(tokio::spawn(with_priority(priority, async move {
                limiter.acquire().await;
                order.lock().unwrap().push(priority);
            })));
            tokio::task::yield_now().await;
        }
        for h in handles {
            h.await.unwrap();
        }
        assert_eq!(
            *order.lock().unwrap(),
            [
                Priority::Interactive,
                Priority::Matching,
                Priority::Background
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn pause_holds_everyone_back() {
        let limiter = Limiter::new(STEP);
        let start = Instant::now();
        limiter.pause(Duration::from_secs(5));
        limiter.acquire().await;
        assert_eq!(start.elapsed(), Duration::from_secs(5));
    }

    #[tokio::test(start_paused = true)]
    async fn abandoned_requests_free_their_turn() {
        let limiter = Limiter::new(STEP);
        limiter.acquire().await;
        let gave_up = tokio::time::timeout(Duration::from_millis(100), limiter.acquire()).await;
        assert!(gave_up.is_err());
        let start = Instant::now();
        limiter.acquire().await;
        assert_eq!(start.elapsed(), STEP - Duration::from_millis(100));
    }
}
