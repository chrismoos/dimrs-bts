use std::sync::Arc;

pub(crate) mod controller;
pub(crate) mod rx;
mod speech;
pub(crate) mod tcch;

use crossbeam_queue::ArrayQueue;
use dimrs_coding::SlotNumber;
use dimrs_coding::maps::NTU_RS;
use dimrs_l2::sdb::TchMultiUserSdb;

use crate::BtsError;
use crate::control::{DispatchReservation, MAX_DISPATCH_CHANNELS, MAX_DISPATCH_ID};

const COMMAND_CAPACITY: usize = 32;
const SUPERVISION_NIBBLES: u32 = 6;
const NIBBLE_BITS: u32 = 4;
const NIBBLE_MASK: u32 = 0xF;
const TIME_ALIGNMENT_STEPS: u8 = 0;

#[cfg(test)]
pub(crate) fn erased_ntu() -> [i8; NTU_RS] {
    let mut ntu = [0; NTU_RS];
    for (index, level) in dimrs_coding::maps::STEAL_CODE_NTU_INDEX
        .into_iter()
        .zip(dimrs_coding::maps::StealCode::NoSteal.levels())
    {
        ntu[index] = level;
    }
    ntu
}

#[derive(Clone, Copy, Debug)]
enum Command {
    Install(DispatchChannel),
    Release(DispatchReservation),
    Replace {
        previous: DispatchReservation,
        replacement: DispatchChannel,
    },
    HangTime {
        reservation: DispatchReservation,
        starts_at_slot: u64,
        expires_at_slot: u64,
    },
}

#[derive(Clone, Copy, Debug)]
struct DispatchChannel {
    reservation: DispatchReservation,
    talking_until_slot: u64,
    expires_at_slot: u64,
}

#[derive(Clone, Copy)]
pub(crate) enum DispatchSlot {
    Traffic(TchMultiUserSdb),
    Tcch { offset: u8 },
}

#[cfg(test)]
impl DispatchSlot {
    fn traffic(self) -> TchMultiUserSdb {
        match self {
            Self::Traffic(descriptor) => descriptor,
            Self::Tcch { .. } => panic!("traffic descriptor expected"),
        }
    }
}

#[derive(Clone)]
pub struct DispatchQueue {
    commands: Arc<ArrayQueue<Command>>,
    carrier: u16,
    speech: speech::SpeechQueue,
}

impl DispatchQueue {
    pub(crate) fn speech(&self, reservation: DispatchReservation, now: u64, ntu: [i8; NTU_RS]) {
        self.speech.push(reservation, now, ntu);
    }

    /// The lease deadline counts 15 ms slots since scheduler startup, not the wrapping slot number.
    #[must_use = "a rejected reservation never reaches the transmitter"]
    pub fn install(&self, reservation: DispatchReservation) -> bool {
        self.install_until(reservation, reservation.expires_at_slot)
    }

    pub(crate) fn install_until(
        &self,
        reservation: DispatchReservation,
        talking_until_slot: u64,
    ) -> bool {
        if reservation.carrier != self.carrier
            || talking_until_slot > reservation.expires_at_slot
            || !(1..=MAX_DISPATCH_ID).contains(&reservation.group_id)
            || !(1..=MAX_DISPATCH_ID).contains(&reservation.talker_id)
            || crate::VoiceCodec::from_interleave(reservation.channel.channel.interleave).is_none()
            || reservation.channel.channel.offset >= reservation.channel.channel.interleave
            || dimrs_l2::ChannelIdTable::UsIden.decode(reservation.channel.channel_identifier)
                != Some(reservation.channel.channel)
        {
            return false;
        }
        self.commands
            .push(Command::Install(DispatchChannel {
                reservation,
                talking_until_slot,
                expires_at_slot: reservation.expires_at_slot,
            }))
            .is_ok()
    }

    pub(crate) fn replace_until(
        &self,
        previous: DispatchReservation,
        reservation: DispatchReservation,
        talking_until_slot: u64,
    ) -> bool {
        if reservation.carrier != self.carrier
            || previous.carrier != reservation.carrier
            || previous.channel != reservation.channel
            || previous.group_id != reservation.group_id
            || previous == reservation
            || talking_until_slot > reservation.expires_at_slot
            || !(1..=MAX_DISPATCH_ID).contains(&reservation.talker_id)
        {
            return false;
        }
        self.commands
            .push(Command::Replace {
                previous,
                replacement: DispatchChannel {
                    reservation,
                    talking_until_slot,
                    expires_at_slot: reservation.expires_at_slot,
                },
            })
            .is_ok()
    }

    #[must_use = "a rejected release leaves the channel active until its lease expires"]
    pub fn release(&self, reservation: DispatchReservation) -> bool {
        self.commands.push(Command::Release(reservation)).is_ok()
    }

    pub(crate) fn hang_time(
        &self,
        reservation: DispatchReservation,
        starts_at_slot: u64,
        expires_at_slot: u64,
    ) -> bool {
        if starts_at_slot > expires_at_slot || expires_at_slot > reservation.expires_at_slot {
            return false;
        }
        self.commands
            .push(Command::HangTime {
                reservation,
                starts_at_slot,
                expires_at_slot,
            })
            .is_ok()
    }
}

pub(crate) struct DispatchTx {
    queue: DispatchQueue,
    channels: [Option<DispatchChannel>; MAX_DISPATCH_CHANNELS],
}

impl DispatchTx {
    pub fn new(carrier: u16) -> Self {
        Self {
            queue: DispatchQueue {
                commands: Arc::new(ArrayQueue::new(COMMAND_CAPACITY)),
                carrier,
                speech: speech::SpeechQueue::new(),
            },
            channels: [None; MAX_DISPATCH_CHANNELS],
        }
    }

    pub fn forwarded(&self, sn: SlotNumber, now: u64) -> Option<[i8; NTU_RS]> {
        let channel = self.channels.iter().flatten().find(|channel| {
            channel.reservation.channel.channel.contains(sn)
                && now < channel.talking_until_slot
                && now < channel.expires_at_slot
        })?;
        self.queue.speech.pop(channel.reservation, now)
    }

    pub fn interleave(&self, sn: SlotNumber) -> Option<u8> {
        self.channels
            .iter()
            .flatten()
            .find(|channel| channel.reservation.channel.channel.contains(sn))
            .map(|channel| channel.reservation.channel.channel.interleave)
    }

    pub fn speech_counts(&self) -> (u64, u64) {
        self.queue.speech.counts()
    }

    pub fn queue(&self) -> DispatchQueue {
        self.queue.clone()
    }

    pub fn next(
        &mut self,
        sn: SlotNumber,
        elapsed_slots: u64,
    ) -> Result<Option<DispatchSlot>, BtsError> {
        while let Some(command) = self.queue.commands.pop() {
            match command {
                Command::Replace {
                    previous,
                    replacement,
                } => {
                    if replacement.expires_at_slot > elapsed_slots
                        && let Some(current) = self
                            .channels
                            .iter_mut()
                            .flatten()
                            .find(|current| current.reservation == previous)
                    {
                        *current = replacement;
                    }
                }
                Command::Release(reservation) => {
                    for channel in &mut self.channels {
                        if channel.is_some_and(|current| current.reservation == reservation) {
                            *channel = None;
                        }
                    }
                }
                Command::HangTime {
                    reservation,
                    starts_at_slot,
                    expires_at_slot,
                } => {
                    for channel in self.channels.iter_mut().flatten() {
                        if channel.reservation == reservation {
                            channel.talking_until_slot =
                                channel.talking_until_slot.min(starts_at_slot);
                            channel.expires_at_slot = channel.expires_at_slot.min(expires_at_slot);
                        }
                    }
                }
                Command::Install(installed) => {
                    let reservation = installed.reservation;
                    if installed.expires_at_slot <= elapsed_slots
                        || self
                            .channels
                            .iter()
                            .flatten()
                            .any(|current| current.reservation == reservation)
                    {
                        continue;
                    }
                    if self.channels.iter().flatten().any(|current| {
                        current.expires_at_slot > elapsed_slots
                            && current
                                .reservation
                                .channel
                                .channel
                                .overlaps(reservation.channel.channel)
                    }) {
                        return Err(BtsError::DispatchChannelOccupied {
                            channel_identifier: reservation.channel.channel_identifier,
                        });
                    }
                    let index = usize::from(reservation.channel.channel.offset);
                    self.channels[index] = Some(installed);
                }
            }
        }
        for channel in &mut self.channels {
            if channel.is_some_and(|current| current.expires_at_slot <= elapsed_slots) {
                *channel = None;
            }
        }
        let Some(channel) = self
            .channels
            .iter()
            .flatten()
            .find(|current| current.reservation.channel.channel.contains(sn))
        else {
            return Ok(None);
        };
        if channel.expires_at_slot <= elapsed_slots {
            return Ok(None);
        }
        let reservation = channel.reservation;
        if elapsed_slots >= channel.talking_until_slot {
            return Ok(Some(DispatchSlot::Tcch {
                offset: reservation.channel.channel.offset,
            }));
        }
        // STD-32 Table 4.2.5.8-1 transmits the group ID most-significant nibble first.
        let channel_slot = u32::from(sn.get()) / u32::from(reservation.channel.channel.interleave);
        let index = channel_slot % SUPERVISION_NIBBLES;
        let shift = (SUPERVISION_NIBBLES - 1 - index) * NIBBLE_BITS;
        let descriptor = TchMultiUserSdb {
            talker_id: reservation.talker_id,
            supervision: ((reservation.group_id >> shift) & NIBBLE_MASK) as u8,
            time_alignment: TIME_ALIGNMENT_STEPS,
        };
        Ok(Some(DispatchSlot::Traffic(descriptor)))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dimrs_coding::maps::{STEAL_CODE_NTU_INDEX, StealCode};

    use crate::config::BtsConfig;
    use crate::control::ControlPlane;

    use super::*;

    fn control() -> ControlPlane {
        let mut config = BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        ControlPlane::new(&config).unwrap()
    }

    #[test]
    fn derived_dispatch_channels_cover_every_compatible_position() {
        for rate in [crate::VoiceCodec::Vselp8000, crate::VoiceCodec::Vselp4200] {
            let mut config = BtsConfig::parse(
                include_str!("../tests/data/bts.example.yaml"),
                Path::new("example.yaml"),
            )
            .unwrap();
            config.voice_codec = rate;
            let expected = crate::control::voice_channel_pool(rate, &config.pcch_schedule());
            let mut control = ControlPlane::new(&config).unwrap();
            let mut tx = DispatchTx::new(config.cell.carrier);
            let queue = tx.queue();
            let mut reservations = Vec::new();
            for group in 1..=expected.len() {
                let reservation = control
                    .reserve_dispatch_for(group as u32, group as u32, 0, 100)
                    .unwrap();
                assert_eq!(reservation.channel.channel.interleave, rate.interleave());
                assert_eq!(
                    dimrs_l2::channel::encode_std32(reservation.channel.channel),
                    Some(reservation.channel.channel_identifier)
                );
                assert!(queue.install(reservation));
                reservations.push(reservation);
            }
            assert!(control.reserve_dispatch_for(100, 100, 0, 100).is_none());
            for reservation in reservations {
                let slot = tx
                    .next(
                        SlotNumber::new(u32::from(reservation.channel.channel.offset)).unwrap(),
                        1,
                    )
                    .unwrap()
                    .unwrap();
                assert!(matches!(slot, DispatchSlot::Traffic(_)));
            }
        }
    }

    #[test]
    fn floor_replacement_at_hang_deadline_survives_unrelated_installs_and_stale_commands() {
        let mut control = control();
        let first = control.reserve_dispatch_for(1, 2, 0, 300).unwrap();
        let mut tx = DispatchTx::new(first.carrier);
        let queue = tx.queue();
        assert!(queue.install_until(first, 100));
        tx.next(SlotNumber::new(2).unwrap(), 2).unwrap();
        assert!(queue.hang_time(first, 50, 150));
        tx.next(SlotNumber::new(50).unwrap(), 50).unwrap();
        let unrelated = control.reserve_dispatch_for(2, 3, 149, 300).unwrap();
        let replacement = control.retarget_dispatch(first, 1, 149, 300).unwrap();
        assert!(queue.install(unrelated));
        assert!(queue.replace_until(first, replacement, 349));
        assert!(queue.release(first));
        assert!(queue.hang_time(first, 150, 151));
        tx.next(SlotNumber::new(150).unwrap(), 150).unwrap();
        let first_slot = SlotNumber::new(152).unwrap();
        assert_eq!(
            tx.next(first_slot, 152)
                .unwrap()
                .unwrap()
                .traffic()
                .talker_id,
            1
        );
        assert!(control.retarget_dispatch(first, 7, 153, 100).is_none());
        control.release_dispatch(first);
        assert!(control.dispatch_reservations().contains(&replacement));
        assert!(control.dispatch_reservations().contains(&unrelated));
        assert!(queue.replace_until(first, replacement, 349));
        assert_eq!(
            tx.next(first_slot, 152)
                .unwrap()
                .unwrap()
                .traffic()
                .talker_id,
            1
        );
        assert!(
            tx.next(first_slot, replacement.expires_at_slot)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn supervision_repeats_the_whole_group_id_and_expires_by_elapsed_slots() {
        let reservation = control()
            .reserve_dispatch(0x12_3456, 0xAB_CDEF, 100)
            .unwrap();
        let mut tx = DispatchTx::new(reservation.carrier);
        assert!(tx.queue().install(reservation));
        for cycle in 0..2 {
            for nibble in 0..SUPERVISION_NIBBLES {
                let sn = SlotNumber::new(
                    (cycle * SUPERVISION_NIBBLES + nibble)
                        * u32::from(reservation.channel.channel.interleave)
                        + u32::from(reservation.channel.channel.offset),
                )
                .unwrap();
                let descriptor = tx.next(sn, 100).unwrap().unwrap();
                assert_eq!(descriptor.traffic().talker_id, 0xAB_CDEF);
                assert_eq!(descriptor.traffic().supervision, (nibble + 1) as u8);
                assert_eq!(descriptor.traffic().time_alignment, TIME_ALIGNMENT_STEPS);
            }
        }
        let sn = SlotNumber::new(u32::from(reservation.channel.channel.offset)).unwrap();
        assert!(
            tx.next(sn, reservation.expires_at_slot - 1)
                .unwrap()
                .is_some()
        );
        assert!(tx.next(sn, reservation.expires_at_slot).unwrap().is_none());
        assert!(tx.queue().install(reservation));
        assert!(
            tx.next(sn, reservation.expires_at_slot + 1)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn every_slot_during_dispatch_hang_time_is_tcch_until_channel_release() {
        const FIRST_HANG_SLOT: u64 = 50;
        const RELEASE_SLOT: u64 = 150;
        let mut control = control();
        let reservation = control.reserve_dispatch_for(1, 2, 0, 300).unwrap();
        let mut tx = DispatchTx::new(reservation.carrier);
        let queue = tx.queue();
        assert!(queue.install_until(reservation, FIRST_HANG_SLOT));
        assert!(queue.hang_time(reservation, FIRST_HANG_SLOT, RELEASE_SLOT));
        for slot in FIRST_HANG_SLOT..RELEASE_SLOT {
            let sn = SlotNumber::new(slot as u32).unwrap();
            if reservation.channel.channel.contains(sn) {
                assert!(matches!(
                    tx.next(sn, slot).unwrap(),
                    Some(DispatchSlot::Tcch { .. })
                ));
            }
        }
        assert!(
            tx.next(SlotNumber::new(RELEASE_SLOT as u32).unwrap(), RELEASE_SLOT)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn stale_hang_time_cannot_change_a_reused_channel_or_extend_a_deadline() {
        let mut control = control();
        let first = control.reserve_dispatch_for(1, 2, 0, 100).unwrap();
        let mut tx = DispatchTx::new(first.carrier);
        let queue = tx.queue();
        let sn = SlotNumber::new(u32::from(first.channel.channel.offset)).unwrap();
        assert!(queue.install_until(first, 50));
        assert!(tx.next(sn, 1).unwrap().is_some());
        control.release_dispatch(first);
        let second = control.reserve_dispatch_for(3, 4, 2, 100).unwrap();
        assert!(queue.release(first));
        assert!(queue.install_until(second, 50));
        assert!(queue.hang_time(first, 3, 20));
        assert_eq!(tx.next(sn, 4).unwrap().unwrap().traffic().talker_id, 4);
        assert!(queue.hang_time(second, 10, 60));
        assert!(queue.hang_time(second, 30, 90));
        assert!(matches!(
            tx.next(sn, 20).unwrap(),
            Some(DispatchSlot::Tcch { .. })
        ));
        assert!(tx.next(sn, 60).unwrap().is_none());
    }

    #[test]
    fn a_stale_release_cannot_stop_a_new_call_on_the_same_channel() {
        let mut control = control();
        let first = control.reserve_dispatch(1, 2, 0).unwrap();
        let mut tx = DispatchTx::new(first.carrier);
        let queue = tx.queue();
        let sn = SlotNumber::new(u32::from(first.channel.channel.offset)).unwrap();
        assert!(queue.install(first));
        assert!(queue.install(first));
        assert_eq!(tx.next(sn, 1).unwrap().unwrap().traffic().talker_id, 2);
        control.release_dispatch(first);
        let second = control.reserve_dispatch(3, 4, 2).unwrap();
        assert_eq!(first.channel.channel, second.channel.channel);
        assert!(queue.release(first));
        assert!(queue.install(second));
        assert!(queue.release(first));
        assert_eq!(tx.next(sn, 3).unwrap().unwrap().traffic().talker_id, 4);
        assert!(queue.release(second));
        assert!(tx.next(sn, 4).unwrap().is_none());
    }

    #[test]
    fn invalid_reservations_never_enter_the_transmit_queue() {
        let reservation = control().reserve_dispatch(1, 2, 0).unwrap();
        let mut tx = DispatchTx::new(reservation.carrier);
        let queue = tx.queue();
        let mut invalid = reservation;
        invalid.carrier += 1;
        assert!(!queue.install(invalid));
        invalid = reservation;
        invalid.group_id = 0;
        assert!(!queue.install(invalid));
        invalid.group_id = MAX_DISPATCH_ID + 1;
        assert!(!queue.install(invalid));
        invalid = reservation;
        invalid.talker_id = MAX_DISPATCH_ID + 1;
        assert!(!queue.install(invalid));
        invalid = reservation;
        invalid.channel.channel.interleave = 0;
        assert!(!queue.install(invalid));
        invalid = reservation;
        invalid.channel.channel_identifier = 0x61;
        invalid.channel.channel = dimrs_l2::ChannelIdTable::UsIden.decode(0x61).unwrap();
        assert!(!queue.install(invalid));
        let sn = SlotNumber::new(u32::from(reservation.channel.channel.offset)).unwrap();
        assert!(tx.next(sn, 1).unwrap().is_none());
        assert!(queue.install(reservation));
        assert!(tx.next(sn, 2).unwrap().is_some());
    }

    #[test]
    fn concurrent_groups_keep_independent_talkers_and_releases() {
        let mut control = control();
        let mut group = 0;
        let reservations: Vec<_> = std::iter::from_fn(|| {
            group += 1;
            control.reserve_dispatch(group, group + 10, 0)
        })
        .take(MAX_DISPATCH_CHANNELS + 1)
        .collect();
        assert!(!reservations.is_empty());
        assert!(reservations.len() < MAX_DISPATCH_CHANNELS);
        let mut tx = DispatchTx::new(reservations[0].carrier);
        let queue = tx.queue();
        for &reservation in &reservations {
            assert!(queue.install(reservation));
        }
        for elapsed in 0..12 {
            let sn = SlotNumber::new(elapsed).unwrap();
            let expected = reservations
                .iter()
                .find(|reservation| reservation.channel.channel.contains(sn));
            assert_eq!(
                tx.next(sn, u64::from(elapsed))
                    .unwrap()
                    .map(|descriptor| descriptor.traffic().talker_id),
                expected.map(|reservation| reservation.talker_id)
            );
        }
        assert!(queue.release(reservations[0]));
        let remaining = reservations[1];
        let sn = SlotNumber::new(u32::from(remaining.channel.channel.offset)).unwrap();
        assert_eq!(
            tx.next(sn, 12).unwrap().unwrap().traffic().talker_id,
            remaining.talker_id
        );
    }

    #[test]
    fn an_overlapping_install_does_not_replace_the_active_talker() {
        let mut control = control();
        let first = control.reserve_dispatch(1, 2, 0).unwrap();
        let mut tx = DispatchTx::new(first.carrier);
        let queue = tx.queue();
        let sn = SlotNumber::new(u32::from(first.channel.channel.offset)).unwrap();
        assert!(queue.install(first));
        assert!(tx.next(sn, 1).unwrap().is_some());
        control.release_dispatch(first);
        let second = control.reserve_dispatch(3, 4, 2).unwrap();
        assert!(queue.install(second));
        assert!(matches!(
            tx.next(sn, 3),
            Err(BtsError::DispatchChannelOccupied { .. })
        ));
        assert_eq!(tx.next(sn, 4).unwrap().unwrap().traffic().talker_id, 2);
    }

    #[test]
    fn erased_speech_cells_preserve_all_four_no_steal_flags() {
        let ntu = erased_ntu();
        assert_eq!(
            STEAL_CODE_NTU_INDEX.map(|index| ntu[index]),
            StealCode::NoSteal.levels()
        );
        assert_eq!(
            ntu.iter().filter(|&&level| level != 0).count(),
            STEAL_CODE_NTU_INDEX.len()
        );
    }
}
