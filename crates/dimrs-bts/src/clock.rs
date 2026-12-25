//! The slot clock: a free-running counter driven by the radio's sample clock (STD-32 §4.2.2.2).
//!
//! A single isolated cell needs no absolute time reference, because the handset synchronizes to
//! us. So the clock is nothing but a slot counter: slot `k` of the run starts at sample
//! `k · samples_per_slot`, SN is `sn0 + k` modulo [`SlotNumber::COUNT`], and the frame number
//! advances once per SN wrap, which is one 453.6 s cycle of the slot numbering.
//!
//! The transmitter owns the counter and advances it once per modulated slot. The receiver reads
//! it through [`SharedSlotClock`], which publishes the same count as one atomic so the uplink
//! slot grid can be built without taking a lock on the transmit path.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dimrs_coding::SlotNumber;

/// Frame numbers before the field wraps (the 8-bit FN of a BCCH slot descriptor).
pub const FRAME_NUMBER_COUNT: u32 = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotClock {
    sample_rate_hz: u32,
    samples_per_slot: u32,
    sn0: SlotNumber,
    frame0: u8,
    slots_elapsed: u64,
}

impl SlotClock {
    pub fn new(sample_rate_hz: u32, samples_per_slot: u32, sn0: SlotNumber, frame0: u8) -> Self {
        Self {
            sample_rate_hz,
            samples_per_slot,
            sn0,
            frame0,
            slots_elapsed: 0,
        }
    }

    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    pub fn samples_per_slot(&self) -> u32 {
        self.samples_per_slot
    }

    pub fn slots_elapsed(&self) -> u64 {
        self.slots_elapsed
    }

    pub fn slot_number(&self) -> SlotNumber {
        Self::slot_number_at(self.sn0, self.slots_elapsed)
    }

    pub fn frame_number(&self) -> u8 {
        Self::frame_number_at(self.sn0, self.frame0, self.slots_elapsed)
    }

    pub fn sample_index(&self) -> u64 {
        self.sample_index_of(self.slots_elapsed)
    }

    pub fn sample_index_of(&self, slots_elapsed: u64) -> u64 {
        slots_elapsed * u64::from(self.samples_per_slot)
    }

    pub fn slots_at_sample(&self, sample_index: u64) -> u64 {
        sample_index / u64::from(self.samples_per_slot)
    }

    pub fn advance(&mut self) -> SlotNumber {
        self.slots_elapsed += 1;
        self.slot_number()
    }

    pub fn slot_number_at(sn0: SlotNumber, slots_elapsed: u64) -> SlotNumber {
        let period = u64::from(SlotNumber::COUNT);
        sn0.wrapping_add((slots_elapsed % period) as u16)
    }

    /// FN of slot `slots_elapsed`: `frame0` plus one per SN wrap.
    pub fn frame_number_at(sn0: SlotNumber, frame0: u8, slots_elapsed: u64) -> u8 {
        let period = u64::from(SlotNumber::COUNT);
        let wraps = (u64::from(sn0.get()) + slots_elapsed) / period;
        ((u64::from(frame0) + wraps) % u64::from(FRAME_NUMBER_COUNT)) as u8
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HardwareEpoch {
    pub tx_ticks: u64,
    pub tick_rate: u64,
}
impl HardwareEpoch {
    pub fn ticks_at_sample(self, sample: u64, sample_rate_hz: u32) -> Option<u64> {
        if sample_rate_hz == 0 {
            return None;
        }
        let ticks = (u128::from(sample) * u128::from(self.tick_rate)
            + u128::from(sample_rate_hz / 2))
            / u128::from(sample_rate_hz);
        self.tx_ticks.checked_add(u64::try_from(ticks).ok()?)
    }

    pub fn sample_index(self, ticks: u64, sample_rate_hz: u32) -> Option<i64> {
        if self.tick_rate == 0 {
            return None;
        }
        let numerator =
            (i128::from(ticks) - i128::from(self.tx_ticks)) * i128::from(sample_rate_hz);
        i64::try_from(
            (numerator + i128::from(self.tick_rate / 2)).div_euclid(i128::from(self.tick_rate)),
        )
        .ok()
    }
}

/// The slot count the transmitter publishes and the receiver reads.
///
/// The hardware epoch is immutable. Publishing slot counts never blocks the transmit path.
#[derive(Debug)]
pub struct SharedSlotClock {
    slots_elapsed: AtomicU64,
    hardware_epoch: Option<HardwareEpoch>,
    samples_per_slot: u32,
    sample_rate_hz: u32,
    sn0: SlotNumber,
    frame0: u8,
}

impl SharedSlotClock {
    pub fn new(clock: &SlotClock) -> Arc<Self> {
        Self::with_epoch(clock, None)
    }
    pub(crate) fn with_epoch(
        clock: &SlotClock,
        hardware_epoch: Option<HardwareEpoch>,
    ) -> Arc<Self> {
        Arc::new(Self {
            hardware_epoch,
            slots_elapsed: AtomicU64::new(clock.slots_elapsed),
            samples_per_slot: clock.samples_per_slot,
            sample_rate_hz: clock.sample_rate_hz,
            sn0: clock.sn0,
            frame0: clock.frame0,
        })
    }

    pub(crate) fn hardware_epoch(&self) -> Option<HardwareEpoch> {
        self.hardware_epoch
    }

    /// Publishes the transmitter's slot count. `Release` pairs with the `Acquire` in
    /// [`Self::slots_elapsed`], which is the only ordering the receiver needs: it reads one
    /// value and derives everything from it.
    pub fn publish(&self, slots_elapsed: u64) {
        self.slots_elapsed.store(slots_elapsed, Ordering::Release);
    }

    pub fn slots_elapsed(&self) -> u64 {
        self.slots_elapsed.load(Ordering::Acquire)
    }

    pub fn slot_number(&self) -> SlotNumber {
        SlotClock::slot_number_at(self.sn0, self.slots_elapsed())
    }

    pub fn frame_number(&self) -> u8 {
        SlotClock::frame_number_at(self.sn0, self.frame0, self.slots_elapsed())
    }

    pub fn sample_index(&self) -> u64 {
        self.slots_elapsed() * u64::from(self.samples_per_slot)
    }

    pub fn samples_per_slot(&self) -> u32 {
        self.samples_per_slot
    }

    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz
    }

    pub fn sn0(&self) -> SlotNumber {
        self.sn0
    }

    pub fn slot_number_at(&self, slots_elapsed: u64) -> SlotNumber {
        SlotClock::slot_number_at(self.sn0, slots_elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sn(value: u32) -> SlotNumber {
        SlotNumber::new(value).expect("slot number in range")
    }

    #[test]
    fn the_clock_counts_slots_and_sample_boundaries() {
        let mut clock = SlotClock::new(1_000_000, 15_000, sn(1000), 0);
        assert_eq!(clock.slot_number(), sn(1000));
        assert_eq!(clock.sample_index(), 0);
        assert_eq!(clock.advance(), sn(1001));
        assert_eq!(clock.sample_index(), 15_000);
        assert_eq!(clock.sample_index_of(4), 60_000);
        assert_eq!(clock.slots_at_sample(60_001), 4);
        assert_eq!(clock.slots_elapsed(), 1);
    }

    #[test]
    fn the_frame_number_advances_once_per_slot_number_wrap() {
        let period = u64::from(SlotNumber::COUNT);
        let sn0 = sn(30_000);
        assert_eq!(SlotClock::frame_number_at(sn0, 7, 0), 7);
        assert_eq!(SlotClock::frame_number_at(sn0, 7, 239), 7);
        assert_eq!(SlotClock::frame_number_at(sn0, 7, 240), 8);
        assert_eq!(SlotClock::slot_number_at(sn0, 240), sn(0));
        assert_eq!(SlotClock::frame_number_at(sn0, 7, 240 + period), 9);
        assert_eq!(
            SlotClock::frame_number_at(sn(0), 255, period),
            0,
            "the 8-bit frame number wraps"
        );
    }

    #[test]
    fn the_shared_clock_reports_what_the_transmitter_published() {
        let clock = SlotClock::new(1_000_000, 15_000, sn(1000), 3);
        let shared = SharedSlotClock::new(&clock);
        assert_eq!(shared.slot_number(), sn(1000));
        shared.publish(10);
        assert_eq!(shared.slots_elapsed(), 10);
        assert_eq!(shared.slot_number(), sn(1010));
        assert_eq!(shared.sample_index(), 150_000);
        assert_eq!(shared.frame_number(), 3);
        assert_eq!(shared.slot_number_at(1), sn(1001));
    }
    #[test]
    fn hardware_epoch_converts_early_late_and_fractional_sample_timestamps() {
        let epoch = HardwareEpoch {
            tx_ticks: 25_600_000,
            tick_rate: 25_600_000,
        };
        assert_eq!(epoch.sample_index(epoch.tx_ticks, 800_000), Some(0));
        assert_eq!(epoch.sample_index(epoch.tx_ticks + 32, 800_000), Some(1));
        assert_eq!(epoch.sample_index(epoch.tx_ticks - 32, 800_000), Some(-1));
        assert_eq!(
            epoch.sample_index(epoch.tx_ticks + 3_200_000, 800_000),
            Some(100_000)
        );
        assert_eq!(
            epoch.sample_index(epoch.tx_ticks - 3_200_000, 800_000),
            Some(-100_000)
        );
        assert_eq!(epoch.sample_index(epoch.tx_ticks + 15, 800_000), Some(0));
        assert_eq!(
            HardwareEpoch {
                tx_ticks: 0,
                tick_rate: 0
            }
            .sample_index(1, 800_000),
            None
        );
    }
}
