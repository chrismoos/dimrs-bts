//! Bounded encoded-speech relay keyed by the complete dispatch reservation.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use crossbeam_queue::ArrayQueue;
use dimrs_coding::maps::NTU_RS;

use crate::control::{DispatchReservation, MAX_DISPATCH_CHANNELS};

const QUEUE_UNITS: usize = 4;
const MAX_AGE_SLOTS: u64 = 12;

struct SpeechUnit {
    reservation: DispatchReservation,
    expires_at_slot: u64,
    ntu: [i8; NTU_RS],
}

#[derive(Clone)]
pub(super) struct SpeechQueue {
    channels: Arc<[ArrayQueue<SpeechUnit>; MAX_DISPATCH_CHANNELS]>,
    queued: Arc<AtomicU64>,
    scheduled: Arc<AtomicU64>,
}

impl SpeechQueue {
    pub fn new() -> Self {
        Self {
            channels: Arc::new(std::array::from_fn(|_| ArrayQueue::new(QUEUE_UNITS))),
            queued: Arc::new(AtomicU64::new(0)),
            scheduled: Arc::new(AtomicU64::new(0)),
        }
    }

    fn channel(&self, reservation: DispatchReservation) -> Option<&ArrayQueue<SpeechUnit>> {
        let index = usize::from(reservation.channel.channel.offset);
        self.channels.get(index)
    }

    pub fn push(&self, reservation: DispatchReservation, now: u64, ntu: [i8; NTU_RS]) {
        let Some(queue) = self.channel(reservation) else {
            return;
        };
        let mut unit = SpeechUnit {
            reservation,
            expires_at_slot: now.saturating_add(MAX_AGE_SLOTS),
            ntu,
        };
        loop {
            match queue.push(unit) {
                Ok(()) => {
                    self.queued.fetch_add(1, Ordering::Relaxed);
                    break;
                }
                Err(returned) => {
                    unit = returned;
                    queue.pop();
                }
            }
        }
    }

    pub fn pop(&self, reservation: DispatchReservation, now: u64) -> Option<[i8; NTU_RS]> {
        let queue = self.channel(reservation)?;
        while let Some(unit) = queue.pop() {
            if unit.reservation == reservation && now < unit.expires_at_slot {
                self.scheduled.fetch_add(1, Ordering::Relaxed);
                return Some(unit.ntu);
            }
        }
        None
    }

    pub fn counts(&self) -> (u64, u64) {
        (
            self.queued.load(Ordering::Relaxed),
            self.scheduled.load(Ordering::Relaxed),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BtsConfig, control::ControlPlane};
    use std::path::Path;

    #[test]
    fn speech_backlog_is_bounded_and_cannot_cross_floor_or_channel_ownership() {
        let config = BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut control = ControlPlane::new(&config).unwrap();
        let first = control.reserve_dispatch_for(1, 1, 0, 300).unwrap();
        let other = control.reserve_dispatch_for(2, 2, 0, 300).unwrap();
        let queue = SpeechQueue::new();
        for level in 0..QUEUE_UNITS + 2 {
            queue.push(first, 10, [level as i8; NTU_RS]);
        }
        queue.push(other, 10, [-1; NTU_RS]);
        for level in 2..QUEUE_UNITS + 2 {
            assert_eq!(queue.pop(first, 11), Some([level as i8; NTU_RS]));
        }
        assert!(queue.pop(first, 11).is_none());
        assert_eq!(queue.pop(other, 11), Some([-1; NTU_RS]));
        queue.push(first, 10, [1; NTU_RS]);
        assert!(queue.pop(first, 10 + MAX_AGE_SLOTS).is_none());
        queue.push(first, 20, [1; NTU_RS]);
        let replacement = control.retarget_dispatch(first, 3, 20, 300).unwrap();
        assert!(queue.pop(replacement, 21).is_none());
        queue.push(replacement, 21, [3; NTU_RS]);
        assert_eq!(queue.pop(replacement, 22), Some([3; NTU_RS]));
        assert_eq!(
            queue.counts(),
            ((QUEUE_UNITS + 6) as u64, (QUEUE_UNITS + 2) as u64)
        );
    }
}
