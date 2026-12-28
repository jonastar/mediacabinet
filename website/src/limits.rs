//! How much is taken from one address, so a script can't fill the database or
//! guess the password. Kept in memory: a restart starts over.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Everyone on one Media Cabinet server shares its address, so these can't be
/// very low.
pub struct Limits {
    pub threads: Limit,
    pub replies: Limit,
    /// Asking for updates; a server does it every 15 minutes, and when
    /// someone opens My feedback.
    pub updates: Limit,
    /// Tries at signing in to the inbox.
    pub sign_ins: Limit,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            threads: Limit::new(10, 200),
            replies: Limit::new(30, 1000),
            updates: Limit::new(300, usize::MAX),
            sign_ins: Limit::new(10, usize::MAX),
        }
    }
}

pub struct Limit {
    /// From one address in an hour.
    each: usize,
    /// From everyone in a day.
    total: usize,
    recent: Mutex<Recent>,
}

#[derive(Default)]
struct Recent {
    by_address: HashMap<IpAddr, VecDeque<Instant>>,
    total: VecDeque<Instant>,
}

impl Limit {
    fn new(each: usize, total: usize) -> Self {
        Self {
            each,
            total,
            recent: Mutex::default(),
        }
    }

    /// Counts one from `ip`, or says it's one too many.
    pub fn take(&self, ip: IpAddr, now: Instant) -> bool {
        let mut recent = self
            .recent
            .lock()
            .unwrap_or_else(|broken| broken.into_inner());
        recent.by_address.retain(|_, times| {
            forget(times, now, HOUR);
            !times.is_empty()
        });
        let limited = self.total != usize::MAX;
        forget(&mut recent.total, now, DAY);
        if limited && recent.total.len() >= self.total {
            tracing::warn!("refusing feedback: {} in the last day", self.total);
            return false;
        }
        let times = recent.by_address.entry(network(ip)).or_default();
        if times.len() >= self.each {
            return false;
        }
        times.push_back(now);
        if limited {
            recent.total.push_back(now);
        }
        true
    }
}

fn forget(times: &mut VecDeque<Instant>, now: Instant, window: Duration) {
    while times
        .front()
        .is_some_and(|time| now.duration_since(*time) >= window)
    {
        times.pop_front();
    }
}

/// One IPv6 connection usually has a whole /64 to pick addresses from.
fn network(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let s = v6.segments();
            Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0).into()
        }
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_address_gets_so_many_an_hour() {
        let limit = Limit::new(10, 200);
        let now = Instant::now();
        let ip = "2001:db8::1".parse().unwrap();
        for _ in 0..10 {
            assert!(limit.take(ip, now));
        }
        assert!(!limit.take(ip, now));
        assert!(!limit.take("2001:db8::2".parse().unwrap(), now), "same /64");
        assert!(limit.take("2001:db8:0:1::1".parse().unwrap(), now));
        assert!(limit.take(ip, now + HOUR));
    }

    #[test]
    fn everyone_together_gets_so_many_a_day() {
        let limit = Limit::new(10, 200);
        let now = Instant::now();
        for n in 0..200 {
            assert!(limit.take(IpAddr::from([10, 0, 0, n]), now));
        }
        let other = IpAddr::from([10, 0, 1, 0]);
        assert!(!limit.take(other, now));
        assert!(limit.take(other, now + DAY));
    }
}
