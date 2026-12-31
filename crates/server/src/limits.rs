//! How much one network may ask of the server.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::lock;

const OPEN_IN_ALL: u32 = 4096;
const OPEN: u32 = 64;
const LINES_A_MINUTE: u32 = 120;
/// Low, because this is also how fast someone can try out IDs.
const CALLS_A_MINUTE: u32 = 30;
const NEW_IDS_AN_HOUR: u32 = 20;
/// Each is many megabytes.
const DOWNLOADS_AN_HOUR: u32 = 60;
/// Networks that are remembered before the idle ones are dropped.
const REMEMBERED: usize = 10_000;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

struct Count {
    since: Instant,
    used: u32,
}

impl Count {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            used: 0,
        }
    }

    fn take(&mut self, most: u32, span: Duration) -> bool {
        if self.since.elapsed() >= span {
            *self = Self::new();
        }
        let free = self.used < most;
        self.used += u32::from(free);
        free
    }
}

struct Load {
    open: u32,
    lines: Count,
    calls: Count,
    ids: Count,
    downloads: Count,
}

#[derive(Default)]
struct Loads {
    open: u32,
    networks: HashMap<IpAddr, Load>,
}

#[derive(Default)]
pub(crate) struct Limits(Mutex<Loads>);

/// One open line. Dropping it frees the place.
pub(crate) struct Place {
    limits: Arc<Limits>,
    /// `None` until it is known who calls.
    network: Option<IpAddr>,
}

/// A home or a server usually has a whole /64 of IPv6, so that counts as one.
pub(crate) fn network(address: IpAddr) -> IpAddr {
    match address.to_canonical() {
        IpAddr::V6(a) => IpAddr::V6((a.to_bits() >> 64 << 64).into()),
        v4 => v4,
    }
}

impl Limits {
    /// For a line of which it is not known yet who calls.
    pub(crate) fn open(self: &Arc<Self>) -> Option<Place> {
        let mut all = lock(&self.0);
        if all.open >= OPEN_IN_ALL {
            return None;
        }
        all.open += 1;
        Some(Place {
            limits: self.clone(),
            network: None,
        })
    }
}

impl Place {
    /// Counts this line for the network of `address`. `false` when that has too many.
    pub(crate) fn belongs_to(&mut self, address: IpAddr) -> bool {
        let network = network(address);
        let mut all = lock(&self.limits.0);
        if all.networks.len() >= REMEMBERED {
            all.networks.retain(|_, l| {
                let counts = [&l.ids, &l.downloads];
                l.open > 0
                    || counts
                        .iter()
                        .any(|c| c.since.elapsed() < HOUR && c.used > 0)
            });
        }
        let load = all.networks.entry(network).or_insert_with(|| Load {
            open: 0,
            lines: Count::new(),
            calls: Count::new(),
            ids: Count::new(),
            downloads: Count::new(),
        });
        if load.open >= OPEN || !load.lines.take(LINES_A_MINUTE, MINUTE) {
            return false;
        }
        load.open += 1;
        self.network = Some(network);
        true
    }

    fn with(&self, take: impl FnOnce(&mut Load) -> bool) -> bool {
        let mut all = lock(&self.limits.0);
        let load = self.network.and_then(|n| all.networks.get_mut(&n));
        load.is_some_and(take)
    }

    pub(crate) fn may_call(&self) -> bool {
        self.with(|l| l.calls.take(CALLS_A_MINUTE, MINUTE))
    }

    pub(crate) fn may_get_id(&self) -> bool {
        self.with(|l| l.ids.take(NEW_IDS_AN_HOUR, HOUR))
    }

    pub(crate) fn may_download(&self) -> bool {
        self.with(|l| l.downloads.take(DOWNLOADS_AN_HOUR, HOUR))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut all = lock(&self.limits.0);
        all.open -= 1;
        if let Some(l) = self.network.and_then(|n| all.networks.get_mut(&n)) {
            l.open -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_network_cannot_take_every_place_and_gets_its_places_back() {
        let limits = Arc::new(Limits::default());
        let at = |a: &str| {
            let mut place = limits.open().unwrap();
            place.belongs_to(a.parse().unwrap()).then_some(place)
        };
        // Two addresses of one IPv6 network count together.
        let mut held: Vec<_> = (0..OPEN)
            .map(|i| at(&format!("2001:db8::{i:x}")).unwrap())
            .collect();
        assert!(at("2001:db8::ffff").is_none());
        let other = at("192.0.2.1").unwrap();
        held.pop();
        assert!(at("2001:db8::1").is_some());

        let calls = (0..100).filter(|_| other.may_call()).count();
        assert_eq!(calls, CALLS_A_MINUTE as usize);
        drop((held, other));
        assert_eq!(lock(&limits.0).open, 0);
    }

    #[test]
    fn a_count_starts_again_after_its_time() {
        let mut count = Count::new();
        let span = Duration::from_millis(50);
        assert!(count.take(1, span) && !count.take(1, span));
        std::thread::sleep(span);
        assert!(count.take(1, span));
    }
}
