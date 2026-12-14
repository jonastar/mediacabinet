//! Derived state that depends on an ordering: gaps and up next. Presence,
//! release and wanted are SQL views (`item_state`, `item_wanted`), so every
//! screen and the API share one definition (docs/media-states.md).

use serde::Serialize;
use utoipa::ToSchema;

/// Whether we have an episode or movie, from its linked files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    /// At least one linked file is present.
    Present,
    /// Had a linked file; none present, and at least one is missing.
    Offline,
    /// No present or missing linked files.
    Absent,
}

/// Whether an episode or movie can exist yet, from its air or release date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseState {
    /// Aired or released.
    Released,
    /// Airs or comes out in the future.
    Upcoming,
    /// No date yet.
    Unannounced,
}

impl Presence {
    /// From the `item_state` view's text.
    pub fn parse(s: &str) -> Presence {
        match s {
            "present" => Presence::Present,
            "offline" => Presence::Offline,
            _ => Presence::Absent,
        }
    }
}

impl ReleaseState {
    /// From the `item_state` view's text.
    pub fn parse(s: &str) -> ReleaseState {
        match s {
            "released" => ReleaseState::Released,
            "upcoming" => ReleaseState::Upcoming,
            _ => ReleaseState::Unannounced,
        }
    }
}

/// An episode's or movie's presence and release together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub presence: Presence,
    pub release: ReleaseState,
}

impl State {
    pub fn parse(presence: &str, release: &str) -> State {
        State {
            presence: Presence::parse(presence),
            release: ReleaseState::parse(release),
        }
    }

    pub fn is_present(self) -> bool {
        self.presence == Presence::Present
    }

    /// Should be here and isn't: offline, or absent though it's out.
    pub fn is_unavailable(self) -> bool {
        match self.presence {
            Presence::Present => false,
            Presence::Offline => true,
            Presence::Absent => self.release == ReleaseState::Released,
        }
    }
}

/// For each entry, whether it's a gap: unavailable, with a present entry after
/// it. Entries with `counts` false (specials) are never gaps and don't make
/// earlier entries gaps either.
pub fn gaps(entries: &[State], counts: &[bool]) -> Vec<bool> {
    let mut later_present = false;
    let mut gaps = vec![false; entries.len()];
    for (i, s) in entries.iter().enumerate().rev() {
        if !counts.get(i).copied().unwrap_or(true) {
            continue;
        }
        gaps[i] = s.is_unavailable() && later_present;
        later_present |= s.is_present();
    }
    gaps
}

/// The first present entry the user hasn't finished.
pub fn up_next(entries: &[(State, bool)]) -> Option<usize> {
    entries
        .iter()
        .position(|(s, played)| s.is_present() && !played)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAVE: State = State {
        presence: Presence::Present,
        release: ReleaseState::Released,
    };
    const GONE: State = State {
        presence: Presence::Offline,
        release: ReleaseState::Released,
    };
    const NEVER: State = State {
        presence: Presence::Absent,
        release: ReleaseState::Released,
    };
    const SOON: State = State {
        presence: Presence::Absent,
        release: ReleaseState::Upcoming,
    };

    #[test]
    fn gaps_need_a_present_entry_after_them() {
        let entries = [HAVE, NEVER, GONE, HAVE, NEVER, SOON];
        assert_eq!(
            gaps(&entries, &[true; 6]),
            [false, true, true, false, false, false]
        );
        // A present special at the end doesn't turn absent episodes into gaps.
        let with_special = [HAVE, NEVER, HAVE];
        assert_eq!(
            gaps(&with_special, &[true, true, false]),
            [false, false, false]
        );
        // An early release (present, not aired yet) still counts as present.
        let early = State {
            presence: Presence::Present,
            release: ReleaseState::Upcoming,
        };
        assert_eq!(gaps(&[NEVER, early], &[true; 2]), [true, false]);
    }

    #[test]
    fn up_next_is_the_first_unplayed_present_entry() {
        let entries = [(HAVE, true), (NEVER, false), (HAVE, false), (HAVE, false)];
        assert_eq!(up_next(&entries), Some(2));
        assert_eq!(up_next(&[(HAVE, true)]), None);
    }
}
