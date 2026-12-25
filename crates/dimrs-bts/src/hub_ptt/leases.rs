use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use interconnect_ptt::FLOOR_LEASE_MS;

const RADIO_RELEASE_MARGIN: Duration = Duration::from_millis(200);

struct Grant {
    confirmed_until: Instant,
}

#[derive(Default)]
pub(super) struct Leases {
    generation: u64,
    radio_active: bool,
    grants: BTreeMap<String, Grant>,
}

impl Leases {
    pub fn set_radio_active(&mut self, active: bool) {
        self.radio_active = active;
        if !active {
            self.reset();
        }
    }

    pub fn radio_active(&self) -> bool {
        self.radio_active
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn reset(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.grants.clear();
    }

    pub fn clear(&mut self, generation: u64) {
        if self.generation == generation {
            self.grants.clear();
        }
    }

    pub fn grant(&mut self, generation: u64, id: String, sent: Instant) {
        if self.generation != generation {
            return;
        }
        self.grants.entry(id).or_insert(Grant {
            confirmed_until: sent + Duration::from_millis(u64::from(FLOOR_LEASE_MS))
                - RADIO_RELEASE_MARGIN,
        });
    }

    pub fn renew(&mut self, generation: u64, sent: Instant) {
        if self.generation != generation {
            return;
        }
        for grant in self.grants.values_mut() {
            grant.confirmed_until = grant.confirmed_until.max(
                sent + Duration::from_millis(u64::from(FLOOR_LEASE_MS)) - RADIO_RELEASE_MARGIN,
            );
        }
    }

    pub fn remove(&mut self, generation: u64, id: &str) {
        if self.generation == generation {
            self.grants.remove(id);
        }
    }

    pub fn valid(&self, id: &str, now: Instant) -> bool {
        self.grants
            .get(id)
            .is_some_and(|grant| now < grant.confirmed_until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renewals_hold_a_grant_and_it_lapses_one_lease_after_the_last() {
        let now = Instant::now();
        let mut leases = Leases::default();
        let generation = leases.generation();
        leases.grant(generation, "grant".into(), now);
        assert!(leases.valid("grant", now));
        assert!(!leases.valid(
            "grant",
            now + Duration::from_millis(u64::from(FLOOR_LEASE_MS)) - RADIO_RELEASE_MARGIN
        ));
        leases.renew(generation, now + Duration::from_secs(1));
        assert!(leases.valid(
            "grant",
            now + Duration::from_millis(u64::from(FLOOR_LEASE_MS))
        ));
        let last = now + Duration::from_secs(60);
        leases.renew(generation, last);
        assert!(leases.valid("grant", last + Duration::from_secs(1)));
        assert!(!leases.valid(
            "grant",
            last + Duration::from_millis(u64::from(FLOOR_LEASE_MS)) - RADIO_RELEASE_MARGIN
        ));
    }

    #[test]
    fn configuration_reset_and_disconnect_reject_stale_session_grants() {
        let now = Instant::now();
        let mut leases = Leases::default();
        let old = leases.generation();
        leases.grant(old, "old".into(), now);
        leases.reset();
        leases.grant(old, "stale".into(), now);
        leases.renew(old, now);
        assert!(!leases.valid("old", now));
        assert!(!leases.valid("stale", now));
        let current = leases.generation();
        leases.grant(current, "current".into(), now);
        leases.clear(old);
        assert!(leases.valid("current", now));
        leases.clear(current);
        assert!(!leases.valid("current", now));
    }
}
