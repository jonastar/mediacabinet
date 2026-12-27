//! How much feedback is taken, so a script can't fill the repository. Kept in
//! memory: a restart starts over.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Everyone on one Media Cabinet server shares its address, so this can't be
/// very low.
const PER_ADDRESS_AN_HOUR: usize = 10;
const TOTAL_A_DAY: usize = 200;

#[derive(Default)]
pub struct Limits(Mutex<Recent>);

#[derive(Default)]
struct Recent {
    by_address: HashMap<IpAddr, VecDeque<Instant>>,
    total: VecDeque<Instant>,
}

impl Limits {
    /// Counts one from `ip`, or says it's one too many.
    pub fn take(&self, ip: IpAddr, now: Instant) -> bool {
        let mut recent = self.0.lock().unwrap_or_else(|broken| broken.into_inner());
        forget(&mut recent.total, now, DAY);
        recent.by_address.retain(|_, times| {
            forget(times, now, HOUR);
            !times.is_empty()
        });
        if recent.total.len() >= TOTAL_A_DAY {
            tracing::warn!("refusing feedback: {TOTAL_A_DAY} in the last day");
            return false;
        }
        let times = recent.by_address.entry(network(ip)).or_default();
        if times.len() >= PER_ADDRESS_AN_HOUR {
            return false;
        }
        times.push_back(now);
        recent.total.push_back(now);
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
    fn one_address_gets_ten_an_hour() {
        let limits = Limits::default();
        let now = Instant::now();
        let ip = "2001:db8::1".parse().unwrap();
        for _ in 0..PER_ADDRESS_AN_HOUR {
            assert!(limits.take(ip, now));
        }
        assert!(!limits.take(ip, now));
        assert!(
            !limits.take("2001:db8::2".parse().unwrap(), now),
            "same /64"
        );
        assert!(limits.take("2001:db8:0:1::1".parse().unwrap(), now));
        assert!(limits.take(ip, now + HOUR));
    }

    #[test]
    fn everyone_together_gets_two_hundred_a_day() {
        let limits = Limits::default();
        let now = Instant::now();
        for n in 0..TOTAL_A_DAY {
            assert!(limits.take(IpAddr::from([10, 0, 0, n as u8]), now));
        }
        let other = IpAddr::from([10, 0, 1, 0]);
        assert!(!limits.take(other, now));
        assert!(limits.take(other, now + DAY));
    }
}
