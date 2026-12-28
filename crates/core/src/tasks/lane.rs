//! The heavy lane: one task has the turn at a time, and the most important one
//! waiting gets it next. A task with a list of files gives way between them
//! when something more important waits (`Handle::wait_for_turn`).

use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

use super::{Kind, Trigger};

/// What goes first, highest first: tasks someone asked for, then by kind, the
/// quickest and most useful before the ones that take hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Rank {
    by_hand: bool,
    kind: u8,
}

impl Rank {
    pub(super) fn new(kind: Kind, trigger: Trigger) -> Rank {
        Rank {
            by_hand: trigger == Trigger::Manual,
            kind: match kind {
                Kind::TranscodeBenchmark => 2,
                Kind::Thumbnails => 1,
                _ => 0,
            },
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Lane {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    taken: bool,
    /// In the order they asked.
    waiting: Vec<Waiting>,
}

struct Waiting {
    task_id: i64,
    rank: Rank,
    ready: oneshot::Sender<Turn>,
}

/// Having the lane; dropping it lets the next task in.
pub(super) struct Turn {
    lane: Lane,
}

impl Lane {
    /// Gets in line for the lane; the turn arrives on the receiver. Giving up
    /// is dropping it.
    pub(super) fn ask(&self, task_id: i64, rank: Rank) -> oneshot::Receiver<Turn> {
        let (ready, turn) = oneshot::channel();
        let mut state = self.state.lock().unwrap();
        if state.taken {
            state.waiting.push(Waiting {
                task_id,
                rank,
                ready,
            });
        } else {
            state.taken = true;
            let _ = ready.send(Turn { lane: self.clone() });
        }
        turn
    }

    /// Changes the rank of a task that's waiting; nothing if it isn't.
    pub(super) fn set_rank(&self, task_id: i64, rank: Rank) {
        let mut state = self.state.lock().unwrap();
        for waiting in &mut state.waiting {
            if waiting.task_id == task_id {
                waiting.rank = rank;
            }
        }
    }

    /// Whether something more important than `rank` is waiting.
    pub(super) fn wanted_above(&self, rank: Rank) -> bool {
        let state = self.state.lock().unwrap();
        state
            .waiting
            .iter()
            .any(|w| w.rank > rank && !w.ready.is_closed())
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let next = {
            let mut state = self.lane.state.lock().unwrap();
            state.waiting.retain(|w| !w.ready.is_closed());
            // The first of the highest rank.
            let best = state.waiting.iter().map(|w| w.rank).max();
            let Some(at) = state.waiting.iter().position(|w| Some(w.rank) == best) else {
                state.taken = false;
                return;
            };
            state.waiting.remove(at)
        };
        // If it gave up just now, the turn comes back and is dropped in turn,
        // which lets the one after it in.
        let _ = next.ready.send(Turn {
            lane: self.lane.clone(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn by_hand_goes_first_then_by_kind_then_in_order() {
        let lane = Lane::default();
        let turn = lane
            .ask(0, Rank::new(Kind::Trickplay, Trigger::Added))
            .await
            .unwrap();
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut handles = Vec::new();
        for (id, (name, kind, trigger)) in (1..).zip([
            ("trickplay", Kind::Trickplay, Trigger::Scheduled),
            ("thumbnails 1", Kind::Thumbnails, Trigger::Added),
            ("thumbnails 2", Kind::Thumbnails, Trigger::Scheduled),
            ("benchmark", Kind::TranscodeBenchmark, Trigger::Scheduled),
            ("trickplay by hand", Kind::Trickplay, Trigger::Manual),
            ("thumbnails by hand", Kind::Thumbnails, Trigger::Manual),
            ("raised", Kind::Trickplay, Trigger::Added),
        ]) {
            let (lane, order) = (lane.clone(), order.clone());
            handles.push(tokio::spawn(async move {
                let _turn = lane.ask(id, Rank::new(kind, trigger)).await.unwrap();
                order.lock().unwrap().push(name);
            }));
            tokio::task::yield_now().await;
        }
        lane.set_rank(7, Rank::new(Kind::Trickplay, Trigger::Manual));
        drop(turn);
        for handle in handles {
            handle.await.unwrap();
        }
        assert_eq!(
            *order.lock().unwrap(),
            [
                "thumbnails by hand",
                "trickplay by hand",
                "raised",
                "benchmark",
                "thumbnails 1",
                "thumbnails 2",
                "trickplay",
            ]
        );
    }

    #[tokio::test]
    async fn one_that_gave_up_is_passed_over() {
        let lane = Lane::default();
        let low = Rank::new(Kind::Trickplay, Trigger::Added);
        let high = Rank::new(Kind::Trickplay, Trigger::Manual);
        let turn = lane.ask(1, low).await.unwrap();
        let waiting = lane.ask(2, high);
        assert!(lane.wanted_above(low));
        assert!(!lane.wanted_above(high), "equals don't give way");
        drop(waiting);
        assert!(!lane.wanted_above(low));
        drop(turn);
        // One that gives up with the turn in hand passes it on too.
        drop(lane.ask(3, low));
        assert!(lane.ask(4, low).await.is_ok());
    }
}
