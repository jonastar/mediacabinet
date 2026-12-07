//! Limits on guessing passwords.
//!
//! Wrong passwords are counted per account name, however they're tried (the web,
//! a device, confirming a sign-in with another account), and past the limit every
//! attempt on that name is refused for a while, even with the right password.
//! Counting per name rather than per address keeps working behind a proxy and
//! can't be dodged by faking `X-Forwarded-For`; the cost is that someone can
//! keep a name from signing in with its password, but only for `WINDOW`.
//! Counts live in memory: a restart clears them.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a wrong password counts against a name.
pub const WINDOW: Duration = Duration::from_secs(15 * 60);
/// Wrong passwords a name may have within `WINDOW`.
const MAX_MISSES: usize = 10;
/// Names tracked at once, so guessing at made-up names can't use up memory.
const MAX_NAMES: usize = 10_000;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("Too many wrong passwords for this account. Try again in a few minutes.")]
pub struct TooManyGuesses;

/// Wrong passwords by account name. Clones share their counts.
#[derive(Clone, Default)]
pub struct Guesses {
    misses: Arc<Mutex<HashMap<String, VecDeque<Instant>>>>,
}

impl Guesses {
    /// Refuses when `name` has had too many wrong passwords lately. Call before
    /// checking the password.
    pub fn check(&self, name: &str) -> Result<(), TooManyGuesses> {
        let mut misses = self.misses.lock().expect("guesses lock");
        let Some(times) = misses.get_mut(&key(name)) else {
            return Ok(());
        };
        forget_old(times);
        if times.len() >= MAX_MISSES {
            return Err(TooManyGuesses);
        }
        Ok(())
    }

    /// Counts a wrong password for `name`.
    pub fn missed(&self, name: &str) {
        let mut misses = self.misses.lock().expect("guesses lock");
        let key = key(name);
        if !misses.contains_key(&key) && misses.len() >= MAX_NAMES {
            misses.retain(|_, times| {
                forget_old(times);
                !times.is_empty()
            });
            if misses.len() >= MAX_NAMES {
                // Still full of recent misses: make room by forgetting the
                // name missed longest ago.
                let oldest = misses
                    .iter()
                    .min_by_key(|(_, times)| times.back().copied())
                    .map(|(name, _)| name.clone());
                if let Some(oldest) = oldest {
                    misses.remove(&oldest);
                }
            }
        }
        let times = misses.entry(key).or_default();
        forget_old(times);
        times.push_back(Instant::now());
    }

    /// Forgets the wrong passwords for `name`, after it signs in.
    pub fn succeeded(&self, name: &str) {
        self.misses.lock().expect("guesses lock").remove(&key(name));
    }
}

/// Names are matched ignoring ASCII case, as signing in does (`COLLATE NOCASE`).
fn key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

fn forget_old(times: &mut VecDeque<Instant>) {
    while times.front().is_some_and(|t| t.elapsed() >= WINDOW) {
        times.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_refused_after_too_many_wrong_passwords() {
        let guesses = Guesses::default();
        for _ in 0..MAX_MISSES {
            assert_eq!(guesses.check("Ana"), Ok(()));
            guesses.missed("Ana");
        }
        assert_eq!(guesses.check("Ana"), Err(TooManyGuesses));
        // The same name in another case or with spaces, but not other names.
        assert_eq!(guesses.check(" ana "), Err(TooManyGuesses));
        assert_eq!(guesses.check("Ben"), Ok(()));
    }

    #[test]
    fn signing_in_clears_the_count() {
        let guesses = Guesses::default();
        for _ in 0..MAX_MISSES - 1 {
            guesses.missed("ana");
        }
        guesses.succeeded("ana");
        guesses.missed("ana");
        assert_eq!(guesses.check("ana"), Ok(()));
    }

    #[test]
    fn made_up_names_cant_grow_it_without_end() {
        let guesses = Guesses::default();
        for i in 0..MAX_NAMES + 10 {
            guesses.missed(&format!("name{i}"));
        }
        assert_eq!(guesses.misses.lock().unwrap().len(), MAX_NAMES);
    }
}
