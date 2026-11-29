//! Release versions (`YEAR.N.PATCH`, see `docs/releasing.md`) and what an image
//! tag follows.

use std::cmp::Ordering;
use std::fmt;

/// A version like `2026.2.0` or `2026.3.0-dev`. A `-dev` build is older than
/// the release it's working toward.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub year: u32,
    pub release: u32,
    pub patch: u32,
    pub dev: bool,
}

impl Version {
    /// Takes `2026.2.0`, `v2026.2.0` and `2026.2.0-dev`.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let (numbers, dev) = match text.strip_suffix("-dev") {
            Some(numbers) => (numbers, true),
            None => (text, false),
        };
        let mut parts = numbers.split('.').map(|p| p.parse::<u32>().ok());
        let (Some(Some(year)), Some(Some(release)), Some(Some(patch)), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        Some(Version {
            year,
            release,
            patch,
            dev,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.year, self.release, self.patch, !self.dev).cmp(&(
            other.year,
            other.release,
            other.patch,
            !other.dev,
        ))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.year, self.release, self.patch)?;
        if self.dev {
            write!(f, "-dev")?;
        }
        Ok(())
    }
}

/// What an image tag follows, which is what updating gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// `latest`: every release.
    Latest,
    /// `2026`: releases that year.
    Year(u32),
    /// `2026.2`: fixes to 2026.2.
    Line(u32, u32),
    /// `2026.2.0`: never changes.
    Pinned(Version),
    /// Anything else, such as a branch build. Treated as moving.
    Other,
}

impl Channel {
    pub fn of_tag(tag: &str) -> Channel {
        if tag == "latest" {
            return Channel::Latest;
        }
        if let Some(version) = Version::parse(tag) {
            return Channel::Pinned(version);
        }
        let parts: Vec<Option<u32>> = tag.split('.').map(|p| p.parse().ok()).collect();
        match parts.as_slice() {
            [Some(year)] => Channel::Year(*year),
            [Some(year), Some(release)] => Channel::Line(*year, *release),
            _ => Channel::Other,
        }
    }

    /// Whether a release reaches containers on this tag.
    pub fn follows(&self, v: &Version) -> bool {
        match *self {
            Channel::Latest | Channel::Other => true,
            Channel::Year(year) => v.year == year,
            Channel::Line(year, release) => v.year == year && v.release == release,
            Channel::Pinned(pinned) => *v == pinned,
        }
    }

    pub fn pinned(&self) -> bool {
        matches!(self, Channel::Pinned(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn parses_and_orders() {
        assert_eq!(v("v2026.2.1").to_string(), "2026.2.1");
        assert_eq!(v("2026.3.0-dev").to_string(), "2026.3.0-dev");
        for bad in ["", "2026", "2026.2", "2026.2.0.1", "2026.x.0", "latest"] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        assert!(v("2026.2.0") < v("2026.2.1"));
        assert!(v("2026.2.9") < v("2026.10.0"));
        assert!(v("2026.9.0") < v("2027.1.0"));
        assert!(v("2026.3.0-dev") < v("2026.3.0"));
        assert!(v("2026.2.0") < v("2026.3.0-dev"));
    }

    #[test]
    fn tags_follow_their_channel() {
        let latest = Channel::of_tag("latest");
        let year = Channel::of_tag("2026");
        let line = Channel::of_tag("2026.2");
        let pinned = Channel::of_tag("2026.2.0");
        assert_eq!(Channel::of_tag("main"), Channel::Other);
        assert!(latest.follows(&v("2027.1.0")));
        assert!(year.follows(&v("2026.5.0")) && !year.follows(&v("2027.1.0")));
        assert!(line.follows(&v("2026.2.3")) && !line.follows(&v("2026.3.0")));
        assert!(pinned.pinned() && !pinned.follows(&v("2026.2.1")));
    }
}
