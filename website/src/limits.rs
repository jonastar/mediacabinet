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
            threads: Limit::new(10, 40, 200),
            replies: Limit::new(30, 200, 1000),
            updates: Limit::new(300, usize::MAX, usize::MAX),
            sign_ins: Limit::new(10, 100, usize::MAX),
        }
    }
}

pub struct Limit {
    /// From one address in an hour.
    each: usize,
    /// From one network in a day, so that nobody uses up the total alone.
    network: usize,
    /// From everyone in a day.
    total: usize,
    recent: Mutex<Recent>,
}

#[derive(Default)]
struct Recent {
    by_address: HashMap<IpAddr, VecDeque<Instant>>,
    by_network: HashMap<IpAddr, VecDeque<Instant>>,
    total: VecDeque<Instant>,
}

impl Limit {
    fn new(each: usize, network: usize, total: usize) -> Self {
        Self {
            each,
            network,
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
        let recent = &mut *recent;
        forget_all(&mut recent.by_address, now, HOUR);
        forget_all(&mut recent.by_network, now, DAY);
        forget(&mut recent.total, now, DAY);
        if recent.total.len() >= self.total {
            tracing::warn!("refusing feedback: {} in the last day", self.total);
            return false;
        }
        let address = recent.by_address.entry(prefix(ip, 4)).or_default();
        let network = recent.by_network.entry(prefix(ip, 3)).or_default();
        if address.len() >= self.each || network.len() >= self.network {
            return false;
        }
        address.push_back(now);
        // Only what's limited is kept.
        if self.network != usize::MAX {
            network.push_back(now);
        }
        if self.total != usize::MAX {
            recent.total.push_back(now);
        }
        true
    }
}

fn forget_all(times: &mut HashMap<IpAddr, VecDeque<Instant>>, now: Instant, window: Duration) {
    times.retain(|_, times| {
        forget(times, now, window);
        !times.is_empty()
    });
}

fn forget(times: &mut VecDeque<Instant>, now: Instant, window: Duration) {
    while times
        .front()
        .is_some_and(|time| now.duration_since(*time) >= window)
    {
        times.pop_front();
    }
}

/// The first `groups` of an IPv6 address: one connection usually has a whole
/// /64 (4) to pick addresses from, and can have a /48 (3). An IPv4 address as
/// it is.
fn prefix(ip: IpAddr, groups: usize) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let mut s = v6.segments();
            s[groups..].fill(0);
            Ipv6Addr::from(s).into()
        }
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_address_gets_so_many_an_hour() {
        let limit = Limit::new(10, 40, 200);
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
    fn one_network_gets_so_many_a_day() {
        let limit = Limit::new(10, 40, 200);
        let now = Instant::now();
        // Another /64 each time, all in one /48.
        let ip = |n: u16| IpAddr::from([0x2001, 0xdb8, 1, n, 0, 0, 0, 1]);
        for n in 0..40 {
            assert!(limit.take(ip(n), now));
        }
        assert!(!limit.take(ip(40), now));
        assert!(limit.take("2001:db8:2::1".parse().unwrap(), now));
        assert!(limit.take(ip(40), now + DAY));

        // An IPv4 address, over the hours.
        let v4 = "192.0.2.1".parse().unwrap();
        let taken = (0..20u32)
            .flat_map(|hour| std::iter::repeat_n(now + HOUR * hour, 10))
            .filter(|at| limit.take(v4, *at))
            .count();
        assert_eq!(taken, 40);
    }

    #[test]
    fn everyone_together_gets_so_many_a_day() {
        let limit = Limit::new(10, 40, 200);
        let now = Instant::now();
        for n in 0..200 {
            assert!(limit.take(IpAddr::from([10, 0, 0, n]), now));
        }
        let other = IpAddr::from([10, 0, 1, 0]);
        assert!(!limit.take(other, now));
        assert!(limit.take(other, now + DAY));
    }
}
