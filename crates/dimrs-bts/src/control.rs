//! Cell control: answering random access, and tracking what has been handed out (STD-32
//! §4.4.2.3 and §4.5.3.5).
//!
//! A valid Channel Request contains a Setup Reason and a 24-bit Random Reference. The answer is an
//! Immediate Assignment on the CCCH that echoes that reference, specifies a dedicated channel, and
//! includes a Request Reference identifying the random-access burst being answered (sub-slot in
//! bit 16, the burst's SN in bits 15-1). The mobile recognizes the assignment by its own
//! reference, and the assigned channel's $4 slot descriptors include the same value as their
//! Layer-3 ID.
//!
//! A request the cell cannot give a channel to is answered with an Immediate Assignment Reject
//! that echoes the same two references, which stops the mobile retransmitting and sends it back to
//! idle. Leaving the burst unanswered instead would make it retransmit up to MAX_TX times.
//! STD-32 leaves the CCCH partial ID to Layer 3 and does not give one for a Reject. The Reject uses
//! the partial ID of the Immediate Assignment, which a mobile waiting for an answer decodes anyway.
//!
//! The channel pool is derived, not configured: US iDEN runs dedicated control on interleave-12
//! channels with the $6n identifiers of Table 4.2.2.3-1, so the pool is every interleave-12
//! offset with no slot on a PCCH slot of the configured placement.

use log::{debug, info, warn};

use dimrs_coding::SlotNumber;
use dimrs_l2::channel::{Channel, encode_std32};
use dimrs_l2::{CcchUnit, PcchSchedule};
use dimrs_l3::ccch::{ImmediateAssignmentParams, ImmediateAssignmentReject, RequestReference};
use dimrs_l3::ie::{ChannelDescriptorParams, ChannelType};
use dimrs_l3::{ChannelRequest, SetupReason};

use crate::BtsError;
use crate::config::BtsConfig;

/// US iDEN runs dedicated control on interleave-12 channels.
pub const DEDICATED_INTERLEAVE: u8 = 12;

/// Time Alignment of an Immediate Assignment, steps of 62.5 µs. Zero until the cell measures a
/// mobile's round-trip delay, which needs the uplink dedicated channel this assignment is meant
/// to produce in the first place.
const TIME_ALIGNMENT_STEPS: u8 = 0;
pub(crate) const OPEN_ENDED_SLOT: u64 = u64::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DedicatedChannel {
    pub channel: Channel,
    /// Channel identifier as the Channel Descriptor IE encodes it (Table 4.2.2.3-1).
    pub channel_identifier: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub random_reference: u32,
    pub setup_reason: SetupReason,
    /// Carrier of the assigned channel, which is this cell's control carrier.
    pub carrier: u16,
    pub channel_type: ChannelType,
    pub channel: DedicatedChannel,
    pub request_reference: RequestReference,
    pub assigned_at_slot: u64,
    /// Slot count after which the channel returns to the pool.
    pub expires_at_slot: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrafficTransfer {
    pub source: Assignment,
    pub target: Assignment,
}

pub(crate) const MAX_DISPATCH_CHANNELS: usize = crate::VoiceCodec::Vselp4200.interleave() as usize;
pub(crate) const MAX_DISPATCH_ID: u32 = 0x00FF_FFFF;
/// Talker ID for speech from the console, SIP and the hub. Phone allocations stay below it.
pub(crate) const NETWORK_TALKER_ID: u32 = MAX_DISPATCH_ID - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispatchReservation {
    pub assigned_at_slot: u64,
    pub group_id: u32,
    pub talker_id: u32,
    pub carrier: u16,
    pub channel: DedicatedChannel,
    pub expires_at_slot: u64,
    generation: u64,
}

impl DispatchReservation {
    pub(crate) fn journal_session(self, run: &str) -> String {
        format!(
            "dispatch/{run}/{}/{}/{}",
            self.assigned_at_slot, self.channel.channel_identifier, self.generation
        )
    }

    pub fn grant(&self, modifier: u8) -> Result<CcchUnit, BtsError> {
        let grant = dimrs_l3::ccch::GroupCallGrant {
            modifier,
            individual_id_fragment: self.talker_id as u16,
            group_id: self.group_id,
            channel_assignment: dimrs_l3::ie::ChannelAssignment {
                time_alignment: TIME_ALIGNMENT_STEPS,
                carrier: self.carrier,
                channel_identifier: self.channel.channel_identifier,
                channel: Some(self.channel.channel),
            },
        };
        Ok(CcchUnit::addressed(grant.encode()?, self.group_id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessOutcome {
    /// A channel was allocated. The unit goes on the CCCH queue.
    Assigned {
        assignment: Assignment,
        unit: CcchUnit,
    },
    /// The same reference already holds a live assignment, so the assignment is repeated in case
    /// the mobile missed it.
    Repeated {
        assignment: Assignment,
        unit: CcchUnit,
    },
    /// Every dedicated channel is taken, so the request is refused with an Immediate Assignment
    /// Reject. The unit goes on the CCCH queue.
    Refused {
        reject: ImmediateAssignmentReject,
        unit: CcchUnit,
    },
}

impl AccessOutcome {
    /// The unit to put on the CCCH. Every outcome produces one.
    pub fn unit(&self) -> CcchUnit {
        match self {
            Self::Assigned { unit, .. }
            | Self::Repeated { unit, .. }
            | Self::Refused { unit, .. } => *unit,
        }
    }

    pub fn assignment(&self) -> Option<Assignment> {
        match self {
            Self::Assigned { assignment, .. } | Self::Repeated { assignment, .. } => {
                Some(*assignment)
            }
            Self::Refused { .. } => None,
        }
    }

    /// Name of the message this outcome puts on the air, for an operator-facing log line.
    pub fn message_name(&self) -> &'static str {
        match self {
            Self::Assigned { .. } | Self::Repeated { .. } => "Immediate Assignment",
            Self::Refused { .. } => "Immediate Assignment Reject",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlSummary {
    pub channel_requests: u64,
    pub assignments: u64,
    pub repeated_assignments: u64,
    pub refused_for_no_channel: u64,
    pub expired_assignments: u64,
}

impl std::fmt::Display for ControlSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "channel_requests={} assignments={} repeated={} refused_no_channel={} expired={}",
            self.channel_requests,
            self.assignments,
            self.repeated_assignments,
            self.refused_for_no_channel,
            self.expired_assignments
        )
    }
}

#[derive(Clone, Debug)]
pub struct ControlPlane {
    call_channels: Vec<DedicatedChannel>,
    voice_channels: Vec<DedicatedChannel>,
    audio_interleave: u8,
    carrier: u16,
    pool: Vec<DedicatedChannel>,
    assignments: Vec<Assignment>,
    hold_slots: u64,
    pcch: Channel,
    transfers: Vec<TrafficTransfer>,
    dispatch: Vec<DispatchReservation>,
    dispatch_generation: u64,
    summary: ControlSummary,
}

/// Every interleave-12 channel that does not share a slot with the PCCH of `schedule`.
///
/// A channel at offset `o` shares a slot with the PCCH when some `o + 12k` is congruent to the
/// PCCH offset modulo the PCCH interleave, which happens exactly when `o` and the PCCH offset
/// agree modulo `gcd(12, pcch_interleave)`.
pub fn dedicated_channel_pool(schedule: &PcchSchedule) -> Vec<DedicatedChannel> {
    let step = u32::from(DEDICATED_INTERLEAVE);
    let pcch_interleave = u32::from(schedule.pcch_interleave);
    let shared = gcd(step, pcch_interleave);
    (0..DEDICATED_INTERLEAVE)
        .filter(|offset| u32::from(*offset) % shared != u32::from(schedule.offset) % shared)
        .filter_map(|offset| {
            let channel = Channel {
                interleave: DEDICATED_INTERLEAVE,
                offset,
            };
            Some(DedicatedChannel {
                channel,
                channel_identifier: encode_std32(channel)?,
            })
        })
        .collect()
}

pub(crate) fn voice_channel_pool(
    rate: crate::VoiceCodec,
    schedule: &PcchSchedule,
) -> Vec<DedicatedChannel> {
    let pcch = Channel {
        interleave: schedule.pcch_interleave,
        offset: schedule.offset,
    };
    let interleave = rate.interleave();
    (1..interleave)
        .chain(std::iter::once(0))
        .filter_map(|offset| {
            let channel = Channel { interleave, offset };
            if channel.overlaps(pcch) {
                return None;
            }
            Some(DedicatedChannel {
                channel,
                channel_identifier: encode_std32(channel)?,
            })
        })
        .collect()
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

impl ControlPlane {
    pub fn new(config: &BtsConfig) -> Result<Self, BtsError> {
        let schedule = config.pcch_schedule();
        let pool = dedicated_channel_pool(&schedule);
        if pool.is_empty() {
            return Err(BtsError::Config {
                field: "voice_codec",
                detail: format!(
                    "no interleave-{DEDICATED_INTERLEAVE} channel misses a PCCH slot of \
                     interleave {} offset {}",
                    schedule.pcch_interleave, schedule.offset
                ),
            });
        }
        let voice_channels = voice_channel_pool(config.voice_codec, &schedule);
        if voice_channels.is_empty() {
            return Err(BtsError::Config {
                field: "voice_codec",
                detail: "no voice channel fits around the configured control channel".into(),
            });
        }
        info!(
            "voice channel pool: interleave={} offsets={:?}",
            config.voice_codec.interleave(),
            voice_channels
                .iter()
                .map(|channel| channel.channel.offset)
                .collect::<Vec<_>>()
        );
        let call_channels = voice_channels.clone();
        info!(
            "call channel pool: identifiers={:02X?}",
            call_channels
                .iter()
                .map(|channel| channel.channel_identifier)
                .collect::<Vec<_>>()
        );
        let hold_slots = u64::from(crate::protocol::T3130_SECONDS)
            * crate::config::SLOTS_PER_SECOND_NUMERATOR
            / crate::config::SLOT_PERIOD_MS;
        info!(
            "dedicated channel pool: {} interleave-{DEDICATED_INTERLEAVE} channels, offsets {:?}, \
             hold={hold_slots} slots",
            pool.len(),
            pool.iter().map(|c| c.channel.offset).collect::<Vec<_>>()
        );
        Ok(Self {
            audio_interleave: config.voice_codec.interleave(),
            call_channels,
            voice_channels,
            carrier: config.cell.carrier,
            pool,
            assignments: Vec::new(),
            hold_slots,
            pcch: Channel {
                interleave: schedule.pcch_interleave,
                offset: schedule.offset,
            },
            transfers: Vec::new(),
            dispatch: Vec::new(),
            dispatch_generation: 0,
            summary: ControlSummary::default(),
        })
    }

    pub fn summary(&self) -> ControlSummary {
        self.summary
    }

    pub fn assignments(&self) -> &[Assignment] {
        &self.assignments
    }

    pub fn pool(&self) -> &[DedicatedChannel] {
        &self.pool
    }

    pub fn expire(&mut self, slots_elapsed: u64) -> usize {
        let before = self.assignments.len();
        self.assignments.retain(|a| {
            let live = a.expires_at_slot > slots_elapsed;
            if !live {
                info!(
                    "assignment released random_reference={:#08X} interleave={} offset={}",
                    a.random_reference, a.channel.channel.interleave, a.channel.channel.offset
                );
            }
            live
        });
        self.transfers.retain(|transfer| {
            self.assignments.contains(&transfer.source)
                && transfer.target.expires_at_slot > slots_elapsed
        });
        self.dispatch
            .retain(|reservation| reservation.expires_at_slot > slots_elapsed);
        let expired = before - self.assignments.len();
        self.summary.expired_assignments += expired as u64;
        expired
    }

    /// `burst_slot` and `sub_slot` are where the random-access burst sat, which the Request
    /// Reference echoes back.
    pub fn on_channel_request(
        &mut self,
        request: ChannelRequest,
        burst_slot: SlotNumber,
        sub_slot: u8,
        slots_elapsed: u64,
    ) -> Result<AccessOutcome, BtsError> {
        self.summary.channel_requests += 1;
        self.expire(slots_elapsed);
        let request_reference = RequestReference {
            sub_slot,
            slot_number: burst_slot.get(),
        };

        if let Some(existing) = self
            .assignments
            .iter()
            .find(|a| a.random_reference == request.random_reference)
            .copied()
        {
            let unit = Self::encode(&existing)?;
            self.summary.repeated_assignments += 1;
            info!(
                "repeating Immediate Assignment random_reference={:#08X} interleave={} offset={}",
                existing.random_reference,
                existing.channel.channel.interleave,
                existing.channel.channel.offset
            );
            return Ok(AccessOutcome::Repeated {
                assignment: existing,
                unit,
            });
        }

        let Some(channel) = self.free_channel(request.setup_reason) else {
            let reject = ImmediateAssignmentReject {
                random_reference: request.random_reference,
                request_reference,
            };
            let unit = Self::encode_reject(&reject)?;
            self.summary.refused_for_no_channel += 1;
            warn!(
                "all {} dedicated channels are taken, so Channel Request \
                 random_reference={:#08X} reason={} is refused with an Immediate Assignment \
                 Reject request_reference=(sub_slot={} sn={})",
                self.pool.len(),
                request.random_reference,
                request.setup_reason,
                request_reference.sub_slot,
                request_reference.slot_number
            );
            return Ok(AccessOutcome::Refused { reject, unit });
        };

        let assignment = Assignment {
            random_reference: request.random_reference,
            setup_reason: request.setup_reason,
            carrier: self.carrier,
            channel_type: ChannelType::Dcch,
            channel,
            request_reference,
            assigned_at_slot: slots_elapsed,
            expires_at_slot: slots_elapsed + self.hold_slots,
        };
        let unit = Self::encode(&assignment)?;
        self.assignments.push(assignment);
        self.summary.assignments += 1;

        info!(
            "assigning dedicated channel: random_reference={:#08X} \
             reason={} carrier={} channel_identifier={:#04X} interleave={} offset={} \
             request_reference=(sub_slot={} sn={}) time_alignment={TIME_ALIGNMENT_STEPS}",
            assignment.random_reference,
            assignment.setup_reason,
            self.carrier,
            channel.channel_identifier,
            channel.channel.interleave,
            channel.channel.offset,
            request_reference.sub_slot,
            request_reference.slot_number
        );
        Ok(AccessOutcome::Assigned { assignment, unit })
    }

    pub fn reserve_call_transfer(
        &mut self,
        source: Assignment,
        now: u64,
    ) -> Option<TrafficTransfer> {
        for index in 0..self.call_channels.len() {
            let identifier = self.call_channels[index].channel_identifier;
            if let Some(mut transfer) =
                self.reserve_transfer(source, identifier, ChannelType::TchSingleUser, now)
            {
                let reserved = self
                    .transfers
                    .iter_mut()
                    .find(|reserved| **reserved == transfer)
                    .expect("reserve_transfer installs the target before returning");
                // A call channel lasts until the call clears or the radio link times out.
                reserved.target.expires_at_slot = OPEN_ENDED_SLOT;
                transfer = *reserved;
                return Some(transfer);
            }
        }
        None
    }

    /// STD-32 §4.4.2.3 keeps the target reserved while the source channel sends the Assignment Command.
    pub fn reserve_transfer(
        &mut self,
        source: Assignment,
        identifier: u8,
        channel_type: ChannelType,
        now: u64,
    ) -> Option<TrafficTransfer> {
        self.expire(now);
        if !self.assignments.contains(&source)
            || !matches!(
                channel_type,
                ChannelType::Dcch | ChannelType::TchSingleUser | ChannelType::TchMultiUser
            )
        {
            return None;
        }
        if let Some(existing) = self
            .transfers
            .iter()
            .find(|transfer| transfer.source == source)
        {
            return (existing.target.channel.channel_identifier == identifier
                && existing.target.channel_type == channel_type)
                .then_some(*existing);
        }
        let channel = dimrs_l2::ChannelIdTable::UsIden.decode(identifier)?;
        if !self.channel_is_free(channel, Some(source)) {
            return None;
        }
        let transfer = TrafficTransfer {
            source,
            target: Assignment {
                channel_type,
                channel: DedicatedChannel {
                    channel,
                    channel_identifier: identifier,
                },
                assigned_at_slot: now,
                expires_at_slot: now.checked_add(self.hold_slots)?,
                ..source
            },
        };
        self.transfers.push(transfer);
        info!(
            "traffic channel reserved: random_reference={:#08X} source={} target={} interleave={} offset={}",
            source.random_reference,
            source.channel.channel_identifier,
            identifier,
            channel.interleave,
            channel.offset
        );
        Some(transfer)
    }

    pub fn transfers(&self) -> &[TrafficTransfer] {
        &self.transfers
    }

    /// Activate only after matching Assignment Access on the target (STD-32 §4.4.2.3).
    pub fn activate_transfer(&mut self, transfer: TrafficTransfer, now: u64) -> Option<Assignment> {
        self.expire(now);
        let index = self
            .transfers
            .iter()
            .position(|current| *current == transfer)?;
        self.transfers.remove(index);
        self.release(transfer.source);
        self.assignments.push(transfer.target);
        info!(
            "traffic channel activated: random_reference={:#08X} channel={} interleave={} offset={}",
            transfer.target.random_reference,
            transfer.target.channel.channel_identifier,
            transfer.target.channel.channel.interleave,
            transfer.target.channel.channel.offset
        );
        Some(transfer.target)
    }

    pub fn cancel_transfer(&mut self, transfer: TrafficTransfer) {
        self.transfers.retain(|current| *current != transfer);
    }

    pub(crate) fn release(&mut self, assignment: Assignment) {
        self.transfers
            .retain(|transfer| transfer.source != assignment);
        self.assignments.retain(|a| {
            a.assigned_at_slot != assignment.assigned_at_slot
                || a.channel != assignment.channel
                || a.channel_type != assignment.channel_type
                || a.random_reference != assignment.random_reference
        });
    }

    pub fn reserve_dispatch(
        &mut self,
        group_id: u32,
        talker_id: u32,
        now: u64,
    ) -> Option<DispatchReservation> {
        self.reserve_dispatch_for(group_id, talker_id, now, self.hold_slots)
    }

    pub(crate) fn reserve_dispatch_for(
        &mut self,
        group_id: u32,
        talker_id: u32,
        now: u64,
        hold_slots: u64,
    ) -> Option<DispatchReservation> {
        self.reserve_dispatch_matching(group_id, talker_id, now, hold_slots, None)
    }

    pub(crate) fn reserve_dispatch_audio(
        &mut self,
        group_id: u32,
        talker_id: u32,
        now: u64,
        hold_slots: u64,
    ) -> Option<DispatchReservation> {
        self.reserve_dispatch_matching(
            group_id,
            talker_id,
            now,
            hold_slots,
            Some(self.audio_interleave),
        )
    }

    fn reserve_dispatch_matching(
        &mut self,
        group_id: u32,
        talker_id: u32,
        now: u64,
        hold_slots: u64,
        interleave: Option<u8>,
    ) -> Option<DispatchReservation> {
        self.expire(now);
        if hold_slots == 0
            || !(1..=MAX_DISPATCH_ID).contains(&group_id)
            || !(1..=MAX_DISPATCH_ID).contains(&talker_id)
        {
            return None;
        }
        if let Some(existing) = self
            .dispatch
            .iter()
            .find(|current| current.group_id == group_id)
        {
            return (existing.talker_id == talker_id
                && interleave.is_none_or(|value| existing.channel.channel.interleave == value))
            .then_some(*existing);
        }
        let channel = self
            .voice_channels
            .iter()
            .cycle()
            .skip(1)
            .take(self.voice_channels.len())
            .find(|candidate| {
                interleave.is_none_or(|value| candidate.channel.interleave == value)
                    && self.channel_is_free(candidate.channel, None)
            })
            .copied()?;
        let expires_at_slot = expiry(now, hold_slots)?;
        let generation = self.dispatch_generation.checked_add(1)?;
        let reservation = DispatchReservation {
            assigned_at_slot: now,
            group_id,
            talker_id,
            carrier: self.carrier,
            channel,
            expires_at_slot,
            generation,
        };
        self.dispatch_generation = generation;
        self.dispatch.push(reservation);
        info!(
            "dispatch channel reserved: group_id={group_id:#08X} talker_id={talker_id:#08X} channel={} interleave={} offset={}",
            channel.channel_identifier, channel.channel.interleave, channel.channel.offset
        );
        Some(reservation)
    }

    pub(crate) fn retarget_dispatch(
        &mut self,
        previous: DispatchReservation,
        talker_id: u32,
        now: u64,
        hold_slots: u64,
    ) -> Option<DispatchReservation> {
        if !(1..=MAX_DISPATCH_ID).contains(&talker_id)
            || hold_slots == 0
            || now < previous.assigned_at_slot
            || now >= previous.expires_at_slot
        {
            return None;
        }
        let index = self
            .dispatch
            .iter()
            .position(|&current| current == previous)?;
        let generation = self.dispatch_generation.checked_add(1)?;
        let replacement = DispatchReservation {
            talker_id,
            assigned_at_slot: now,
            expires_at_slot: expiry(now, hold_slots)?,
            generation,
            ..previous
        };
        self.dispatch_generation = generation;
        self.dispatch[index] = replacement;
        Some(replacement)
    }

    pub fn dispatch_reservations(&self) -> &[DispatchReservation] {
        &self.dispatch
    }

    pub fn release_dispatch(&mut self, reservation: DispatchReservation) {
        self.dispatch.retain(|current| *current != reservation);
    }

    fn channel_is_free(&self, channel: Channel, source: Option<Assignment>) -> bool {
        channel.interleave != 0
            && channel.offset < channel.interleave
            && !channel.overlaps(self.pcch)
            && !self.assignments.iter().any(|assignment| {
                Some(*assignment) != source && channel.overlaps(assignment.channel.channel)
            })
            && !self
                .transfers
                .iter()
                .any(|transfer| channel.overlaps(transfer.target.channel.channel))
            && !self
                .dispatch
                .iter()
                .any(|reservation| channel.overlaps(reservation.channel.channel))
    }

    fn free_channel(&self, reason: SetupReason) -> Option<DedicatedChannel> {
        let voice_targets = (self.audio_interleave == crate::VoiceCodec::Vselp4200.interleave()
            || matches!(
                reason,
                SetupReason::IncomingResponse | SetupReason::CircuitSwitchedOrigination
            ))
        .then_some(&self.call_channels);
        let next_voice_target = voice_targets.and_then(|targets| {
            targets
                .iter()
                .find(|target| self.channel_is_free(target.channel, None))
        });
        self.pool
            .iter()
            .filter(|candidate| self.channel_is_free(candidate.channel, None))
            .min_by_key(|candidate| {
                (
                    next_voice_target
                        .is_some_and(|target| candidate.channel.overlaps(target.channel)),
                    self.voice_channels
                        .iter()
                        .filter(|target| {
                            self.channel_is_free(target.channel, None)
                                && candidate.channel.overlaps(target.channel)
                        })
                        .count(),
                )
            })
            .copied()
    }

    fn encode(assignment: &Assignment) -> Result<CcchUnit, BtsError> {
        let params = ImmediateAssignmentParams {
            channel_descriptor: ChannelDescriptorParams {
                channel_type: assignment.channel_type,
                carrier: assignment.carrier,
                channel_identifier: assignment.channel.channel_identifier,
            },
            random_reference: assignment.random_reference,
            request_reference: assignment.request_reference,
            time_alignment: TIME_ALIGNMENT_STEPS,
        };
        let octets = params.encode()?;
        debug!(
            "Immediate Assignment encoded random_reference={:#08X} octets={}",
            assignment.random_reference,
            octets
                .iter()
                .map(|o| format!("{o:02X}"))
                .collect::<String>()
        );
        Ok(CcchUnit::immediate_assignment(octets))
    }

    fn encode_reject(reject: &ImmediateAssignmentReject) -> Result<CcchUnit, BtsError> {
        let octets = reject.encode()?;
        debug!(
            "Immediate Assignment Reject encoded random_reference={:#08X} octets={}",
            reject.random_reference,
            octets
                .iter()
                .map(|o| format!("{o:02X}"))
                .collect::<String>()
        );
        Ok(CcchUnit::immediate_assignment_reject(octets))
    }
}

fn expiry(now: u64, hold_slots: u64) -> Option<u64> {
    if hold_slots == OPEN_ENDED_SLOT {
        Some(OPEN_ENDED_SLOT)
    } else {
        now.checked_add(hold_slots)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dimrs_l3::CcchMessage;

    use super::*;

    const EXAMPLE: &str = include_str!("../tests/data/bts.example.yaml");

    fn config() -> BtsConfig {
        BtsConfig::parse(EXAMPLE, Path::new("bts.example.yaml")).expect("valid configuration")
    }

    fn sn(value: u32) -> SlotNumber {
        SlotNumber::new(value).expect("slot number in range")
    }

    fn request(random_reference: u32) -> ChannelRequest {
        ChannelRequest {
            setup_reason: SetupReason::Registration,
            random_reference,
        }
    }

    fn assigned(control: &mut ControlPlane, reference: u32) -> Assignment {
        control
            .on_channel_request(request(reference), sn(0), 0, 0)
            .unwrap()
            .assignment()
            .unwrap()
    }

    #[test]
    fn registration_channels_pack_together_to_preserve_voice_capacity() {
        for (rate, expected_offsets, expected_voice_channels) in [
            (crate::VoiceCodec::Vselp8000, [3, 9], 2),
            (crate::VoiceCodec::Vselp4200, [2, 8], 4),
        ] {
            let mut config = config();
            config.voice_codec = rate;
            let mut control = ControlPlane::new(&config).unwrap();
            let registrations = [assigned(&mut control, 1), assigned(&mut control, 2)];
            assert_eq!(
                registrations.map(|assignment| assignment.channel.channel.offset),
                expected_offsets
            );
            let mut reservations = Vec::new();
            while let Some(reservation) =
                control.reserve_dispatch(reservations.len() as u32 + 1, 1, 1)
            {
                assert!(registrations.iter().all(|assignment| {
                    !assignment
                        .channel
                        .channel
                        .overlaps(reservation.channel.channel)
                }));
                assert!(reservations.iter().all(|other: &DispatchReservation| {
                    !other.channel.channel.overlaps(reservation.channel.channel)
                }));
                reservations.push(reservation);
            }
            assert_eq!(reservations.len(), expected_voice_channels);
            for reservation in reservations {
                control.release_dispatch(reservation);
            }
            assert!(control.reserve_dispatch(1, 1, 2).is_some());
        }
    }

    #[test]
    fn registration_preserves_the_first_six_to_one_call_position() {
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        let mut control = ControlPlane::new(&config).unwrap();
        let registration = control
            .on_channel_request(request(1), sn(0), 0, 0)
            .unwrap()
            .assignment()
            .unwrap();
        let source = control
            .on_channel_request(
                ChannelRequest {
                    setup_reason: SetupReason::CircuitSwitchedOrigination,
                    random_reference: 2,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        let transfer = control.reserve_call_transfer(source, 1).unwrap();
        assert_eq!(
            transfer.target.channel.channel_identifier,
            dimrs_l2::channel::encode_std32(transfer.target.channel.channel).unwrap()
        );
        assert!(
            !registration
                .channel
                .channel
                .overlaps(transfer.target.channel.channel)
        );
        control.activate_transfer(transfer, 2).unwrap();
        let second = control
            .on_channel_request(
                ChannelRequest {
                    setup_reason: SetupReason::CircuitSwitchedOrigination,
                    random_reference: 3,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        assert!(control.reserve_call_transfer(second, 3).is_some());
        assert!(control.reserve_dispatch(1, 1, 3).is_some());
    }

    #[test]
    fn six_to_one_call_handoff_preserves_the_early_control_channel() {
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        let mut control = ControlPlane::new(&config).unwrap();
        let source = control
            .on_channel_request(
                ChannelRequest {
                    setup_reason: SetupReason::CircuitSwitchedOrigination,
                    random_reference: 1,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        assert_eq!(
            source.channel.channel,
            Channel {
                interleave: 12,
                offset: 2
            }
        );
        let transfer = control.reserve_call_transfer(source, 1).unwrap();
        assert_eq!(
            transfer.target.channel.channel,
            Channel {
                interleave: 6,
                offset: 1
            }
        );
        assert!(
            !source
                .channel
                .channel
                .overlaps(transfer.target.channel.channel)
        );
    }

    #[test]
    fn derived_voice_pools_match_both_rates_and_shifted_control_channels() {
        for rate in [crate::VoiceCodec::Vselp8000, crate::VoiceCodec::Vselp4200] {
            for interleave in [2, 3, 4, 6, 8, 12, 16, 24] {
                for offset in 0..interleave {
                    let mut schedule = config().pcch_schedule();
                    schedule.pcch_interleave = interleave;
                    schedule.offset = offset;
                    let channels = voice_channel_pool(rate, &schedule);
                    let pcch = Channel { interleave, offset };
                    let expected = (0..rate.interleave())
                        .filter(|&offset| {
                            !Channel {
                                interleave: rate.interleave(),
                                offset,
                            }
                            .overlaps(pcch)
                        })
                        .count();
                    assert_eq!(channels.len(), expected);
                    for (index, channel) in channels.iter().enumerate() {
                        assert_eq!(channel.channel.interleave, rate.interleave());
                        assert_eq!(
                            dimrs_l2::ChannelIdTable::UsIden.decode(channel.channel_identifier),
                            Some(channel.channel)
                        );
                        assert!(!channel.channel.overlaps(pcch));
                        assert!(
                            channels[..index]
                                .iter()
                                .all(|other| !channel.channel.overlaps(other.channel))
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn calls_fill_every_voice_position_and_reuse_released_capacity() {
        for (rate, capacity) in [
            (crate::VoiceCodec::Vselp8000, 2),
            (crate::VoiceCodec::Vselp4200, 5),
        ] {
            let mut config = config();
            config.voice_codec = rate;
            let mut control = ControlPlane::new(&config).unwrap();
            assert_eq!(control.call_channels, control.voice_channels);
            assert_eq!(control.call_channels.len(), capacity);
            let mut active = Vec::new();
            for reference in 1..=capacity as u32 {
                let source = assigned(&mut control, reference);
                let transfer = control.reserve_call_transfer(source, 1).unwrap();
                assert!(active.iter().all(|other: &Assignment| {
                    !other
                        .channel
                        .channel
                        .overlaps(transfer.target.channel.channel)
                }));
                control.activate_transfer(transfer, 2).unwrap();
                active.push(transfer.target);
            }
            assert!(control.reserve_dispatch(1, 1, 3).is_none());
            let extra = control
                .on_channel_request(request(capacity as u32 + 1), sn(0), 0, 3)
                .unwrap()
                .assignment();
            if let Some(source) = extra {
                assert!(control.reserve_call_transfer(source, 3).is_none());
                control.release(source);
            }
            let released = active.remove(0);
            control.release(released);
            let source = assigned(&mut control, capacity as u32 + 2);
            let replacement = control.reserve_call_transfer(source, 4).unwrap();
            assert_eq!(replacement.target.channel, released.channel);
            assert!(active.iter().all(|other| {
                !other
                    .channel
                    .channel
                    .overlaps(replacement.target.channel.channel)
            }));
            assert!(control.activate_transfer(replacement, 5).is_some());
        }
    }

    #[test]
    fn both_rates_share_supported_call_capacity_with_dispatch() {
        for rate in [crate::VoiceCodec::Vselp8000, crate::VoiceCodec::Vselp4200] {
            let mut config = config();
            config.voice_codec = rate;
            let mut control = ControlPlane::new(&config).unwrap();
            let mut transfers = Vec::new();
            for reference in 1..=(control.call_channels.len() / 2) as u32 {
                let source = control
                    .on_channel_request(
                        ChannelRequest {
                            setup_reason: SetupReason::CircuitSwitchedOrigination,
                            random_reference: reference,
                        },
                        sn(0),
                        0,
                        0,
                    )
                    .unwrap()
                    .assignment()
                    .unwrap();
                let transfer = control.reserve_call_transfer(source, 1).unwrap();
                assert_eq!(
                    transfer.target.channel.channel.interleave,
                    rate.interleave()
                );
                assert!(
                    !source
                        .channel
                        .channel
                        .overlaps(transfer.target.channel.channel)
                );
                control.activate_transfer(transfer, 2).unwrap();
                transfers.push(transfer);
            }
            for (index, transfer) in transfers.iter().enumerate() {
                assert!(transfers[..index].iter().all(|other| {
                    !other
                        .target
                        .channel
                        .channel
                        .overlaps(transfer.target.channel.channel)
                }));
            }
            let mut groups = Vec::new();
            while let Some(reservation) = control.reserve_dispatch(groups.len() as u32 + 1, 1, 3) {
                groups.push(reservation);
            }
            assert_eq!(transfers.len() + groups.len(), control.voice_channels.len());
            for group in groups {
                assert_eq!(group.channel.channel.interleave, rate.interleave());
                assert!(transfers.iter().all(|transfer| {
                    !transfer
                        .target
                        .channel
                        .channel
                        .overlaps(group.channel.channel)
                }));
            }
        }
    }

    #[test]
    fn dispatch_reservations_protect_both_channel_halves_and_encode_group_addressed_grants() {
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        let mut control = ControlPlane::new(&config).unwrap();
        let first = control.reserve_dispatch(1, 0x12_3456, 0).unwrap();
        let grant = first.grant(0).unwrap();
        let CcchMessage::GroupCallGrant(decoded) = CcchMessage::parse(grant.octets()).unwrap()
        else {
            panic!("expected group call grant");
        };
        assert_eq!(decoded.individual_id_fragment, 0x3456);
        assert_eq!(decoded.group_id, first.group_id);
        assert_eq!(
            decoded.channel_assignment.channel,
            Some(first.channel.channel)
        );
        assert_eq!(
            grant.partial_id(),
            dimrs_l2::ccch::partial_id(first.group_id)
        );
        assert!(control.reserve_dispatch(2, 2, 0).is_some());
        assert!(control.reserve_dispatch(3, 3, 0).is_some());
        for reference in 1..=control.pool().len() as u32 {
            control
                .on_channel_request(request(reference), sn(0), 0, 0)
                .unwrap();
        }
        assert_eq!(control.assignments().len(), 4);
        assert!(control.reserve_dispatch(4, 4, 0).is_none());
        for assignment in control.assignments() {
            for dispatch in control.dispatch_reservations() {
                assert!(
                    !assignment
                        .channel
                        .channel
                        .overlaps(dispatch.channel.channel)
                );
            }
        }
    }

    #[test]
    fn dispatch_and_connection_transfer_reservations_cannot_displace_each_other() {
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        let mut control = ControlPlane::new(&config).unwrap();
        let source = assigned(&mut control, 1);
        let dispatch = control.reserve_dispatch(1, 2, 1).unwrap();
        assert!(
            control
                .reserve_transfer(
                    source,
                    dispatch.channel.channel_identifier,
                    ChannelType::TchMultiUser,
                    1
                )
                .is_none()
        );
        control.release_dispatch(dispatch);
        let transfer = control
            .reserve_transfer(
                source,
                dispatch.channel.channel_identifier,
                ChannelType::TchMultiUser,
                1,
            )
            .unwrap();
        let other = control.reserve_dispatch(1, 2, 1).unwrap();
        assert!(
            !other
                .channel
                .channel
                .overlaps(transfer.target.channel.channel)
        );
        control.activate_transfer(transfer, 1).unwrap();
        let third = control.reserve_dispatch(2, 3, 1).unwrap();
        assert!(
            !third
                .channel
                .channel
                .overlaps(transfer.target.channel.channel)
        );
    }

    #[test]
    fn dispatch_retries_do_not_extend_the_lease_or_allow_an_old_release_to_free_a_new_reservation()
    {
        let mut control = ControlPlane::new(&config()).unwrap();
        let first = control.reserve_dispatch(1, 2, 0).unwrap();
        assert_eq!(control.reserve_dispatch(1, 2, 1), Some(first));
        assert!(control.reserve_dispatch(1, 3, 1).is_none());
        control.release_dispatch(first);
        let next = control.reserve_dispatch(1, 2, 0).unwrap();
        assert_ne!(first, next);
        control.release_dispatch(first);
        assert_eq!(control.dispatch_reservations(), &[next]);
        control.expire(next.expires_at_slot);
        assert!(control.dispatch_reservations().is_empty());
    }

    #[test]
    fn dispatch_rejects_invalid_ids_and_counter_or_deadline_overflow() {
        let mut control = ControlPlane::new(&config()).unwrap();
        for (group, talker) in [
            (0, 1),
            (1, 0),
            (MAX_DISPATCH_ID + 1, 1),
            (1, MAX_DISPATCH_ID + 1),
        ] {
            assert!(control.reserve_dispatch(group, talker, 0).is_none());
        }
        assert!(control.reserve_dispatch(1, 1, u64::MAX).is_none());
        control.dispatch_generation = u64::MAX;
        assert!(control.reserve_dispatch(1, 1, 0).is_none());
        assert!(control.dispatch_reservations().is_empty());
    }

    #[test]
    fn traffic_reservation_protects_both_halves_and_activation_releases_only_the_source() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let source = assigned(&mut control, 1);
        let transfer = control
            .reserve_transfer(source, 0x31, ChannelType::TchSingleUser, 1)
            .unwrap();
        assert_eq!(
            transfer.target.channel.channel,
            Channel {
                interleave: 6,
                offset: 1
            }
        );
        assert_eq!(
            control.reserve_transfer(source, 0x31, ChannelType::TchSingleUser, 1),
            Some(transfer)
        );
        assert!(
            control
                .reserve_transfer(source, 0x31, ChannelType::TchMultiUser, 1)
                .is_none()
        );
        for reference in 2..9 {
            let other = assigned(&mut control, reference);
            assert!(
                !other
                    .channel
                    .channel
                    .overlaps(transfer.target.channel.channel)
            );
        }
        assert_eq!(control.assignments().len(), 8);
        assert!(
            control
                .on_channel_request(request(9), sn(0), 0, 0)
                .unwrap()
                .assignment()
                .is_none()
        );
        assert_eq!(
            control.activate_transfer(transfer, 2),
            Some(transfer.target)
        );
        assert!(control.transfers().is_empty());
        assert!(!control.assignments().contains(&source));
        control.release(source);
        assert!(control.assignments().contains(&transfer.target));
        let encoded = ControlPlane::encode(&transfer.target).unwrap();
        let CcchMessage::ImmediateAssignment(message) =
            CcchMessage::parse(encoded.octets()).unwrap()
        else {
            panic!("assignment expected")
        };
        assert_eq!(
            message.channel_descriptor.channel_type,
            ChannelType::TchSingleUser
        );
    }

    #[test]
    fn transfers_cannot_displace_another_mobile_or_overlap_the_pcch() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let source = assigned(&mut control, 1);
        let other = assigned(&mut control, 2);
        assert!(
            control
                .reserve_transfer(
                    other,
                    source.channel.channel_identifier,
                    ChannelType::TchSingleUser,
                    1,
                )
                .is_none()
        );
        assert!(
            control
                .reserve_transfer(source, 0x28, ChannelType::TchSingleUser, 1)
                .is_none()
        );
        assert!(
            control
                .reserve_transfer(source, 0xFF, ChannelType::TchSingleUser, 1)
                .is_none()
        );
        assert!(
            control
                .reserve_transfer(source, 0x31, ChannelType::Pcch, 1)
                .is_none()
        );
    }

    #[test]
    fn a_stale_signaling_release_does_not_remove_a_transferred_channel_of_another_type() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let source = assigned(&mut control, 1);
        let transfer = control
            .reserve_transfer(
                source,
                source.channel.channel_identifier,
                ChannelType::TchSingleUser,
                source.assigned_at_slot,
            )
            .unwrap();
        control
            .activate_transfer(transfer, source.assigned_at_slot)
            .unwrap();
        control.release(source);
        assert_eq!(control.assignments(), [transfer.target]);
    }

    #[test]
    fn cancel_release_and_expiry_return_reserved_slots_to_the_pool() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let source = assigned(&mut control, 1);
        let transfer = control
            .reserve_transfer(source, 0x31, ChannelType::TchSingleUser, 1)
            .unwrap();
        control.cancel_transfer(transfer);
        assert!(control.transfers().is_empty());
        assert!(control.assignments().contains(&source));
        let transfer = control
            .reserve_transfer(source, 0x31, ChannelType::TchSingleUser, 2)
            .unwrap();
        control.expire(source.expires_at_slot);
        assert!(control.transfers().is_empty());
        assert!(
            control
                .activate_transfer(transfer, source.expires_at_slot)
                .is_none()
        );
        assert_eq!(assigned(&mut control, 3).channel, source.channel);
    }

    #[test]
    fn the_pool_holds_every_interleave_twelve_channel_that_misses_the_pcch() {
        let schedule = PcchSchedule {
            pcch_interleave: 6,
            bcch_interleave: 4,
            offset: 0,
        };
        let pool = dedicated_channel_pool(&schedule);
        let offsets: Vec<u8> = pool.iter().map(|c| c.channel.offset).collect();
        assert_eq!(offsets, [1, 2, 3, 4, 5, 7, 8, 9, 10, 11]);
        assert_eq!(pool[0].channel_identifier, 0x61);
        assert_eq!(pool[9].channel_identifier, 0x6B);
    }

    #[test]
    fn a_shifted_pcch_offset_shifts_which_channels_collide() {
        let schedule = PcchSchedule {
            pcch_interleave: 6,
            bcch_interleave: 4,
            offset: 3,
        };
        let offsets: Vec<u8> = dedicated_channel_pool(&schedule)
            .iter()
            .map(|c| c.channel.offset)
            .collect();
        assert_eq!(offsets, [0, 1, 2, 4, 5, 6, 7, 8, 10, 11]);
    }

    #[test]
    fn an_interleave_one_pcch_leaves_no_dedicated_channel() {
        let schedule = PcchSchedule {
            pcch_interleave: 1,
            bcch_interleave: 4,
            offset: 0,
        };
        assert!(dedicated_channel_pool(&schedule).is_empty());
    }

    #[test]
    fn a_channel_request_produces_an_assignment_echoing_the_random_reference() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let outcome = control
            .on_channel_request(request(0x12_3456), sn(18), 1, 0)
            .unwrap();
        let AccessOutcome::Assigned { assignment, unit } = outcome else {
            panic!("expected an assignment, got {outcome:?}");
        };
        assert_eq!(assignment.random_reference, 0x12_3456);
        assert_eq!(assignment.request_reference.slot_number, 18);
        assert_eq!(assignment.request_reference.sub_slot, 1);
        assert_eq!(
            unit.partial_id(),
            dimrs_l2::ccch::PARTIAL_ID_IMMEDIATE_ASSIGNMENT
        );

        let CcchMessage::ImmediateAssignment(decoded) = CcchMessage::parse(unit.octets()).unwrap()
        else {
            panic!("the unit does not decode as an Immediate Assignment");
        };
        assert_eq!(decoded.random_reference, 0x12_3456);
        assert_eq!(decoded.request_reference.slot_number, 18);
        assert_eq!(decoded.request_reference.sub_slot, 1);
        assert_eq!(decoded.channel_descriptor.carrier, 345);
        assert_eq!(decoded.channel_descriptor.channel_type, ChannelType::Dcch);
        assert_eq!(
            decoded.channel_descriptor.channel,
            Some(Channel {
                interleave: 12,
                offset: 3
            })
        );
        assert_eq!(control.summary().assignments, 1);
    }

    #[test]
    fn two_mobiles_get_different_channels_and_a_repeat_gets_the_same_one() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let first = control
            .on_channel_request(request(0xAAAA), sn(6), 0, 0)
            .unwrap()
            .assignment()
            .unwrap();
        let second = control
            .on_channel_request(request(0xBBBB), sn(12), 0, 1)
            .unwrap()
            .assignment()
            .unwrap();
        assert_ne!(
            first.channel.channel_identifier,
            second.channel.channel_identifier
        );

        let repeat = control
            .on_channel_request(request(0xAAAA), sn(24), 0, 2)
            .unwrap();
        let AccessOutcome::Repeated { assignment, .. } = repeat else {
            panic!("expected a repeat, got {repeat:?}");
        };
        assert_eq!(
            assignment.channel.channel_identifier,
            first.channel.channel_identifier
        );
        assert_eq!(control.assignments().len(), 2);
        assert_eq!(control.summary().repeated_assignments, 1);
    }

    #[test]
    fn an_exhausted_pool_refuses_with_a_reject_naming_the_burst() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let pool_size = control.pool().len() as u32;
        for reference in 0..pool_size {
            assert!(matches!(
                control
                    .on_channel_request(request(reference), sn(6), 0, 0)
                    .unwrap(),
                AccessOutcome::Assigned { .. }
            ));
        }
        let outcome = control
            .on_channel_request(request(pool_size), sn(30), 1, 0)
            .unwrap();
        let AccessOutcome::Refused { reject, unit } = outcome else {
            panic!("expected a refusal, got {outcome:?}");
        };
        assert_eq!(
            reject,
            ImmediateAssignmentReject {
                random_reference: pool_size,
                request_reference: RequestReference {
                    sub_slot: 1,
                    slot_number: 30
                }
            }
        );
        assert_eq!(control.summary().refused_for_no_channel, 1);
        assert_eq!(control.assignments().len(), pool_size as usize);

        // The unit queued on the CCCH holds that message, which is what a mobile reads.
        let CcchMessage::ImmediateAssignmentReject(decoded) =
            CcchMessage::parse(unit.octets()).unwrap()
        else {
            panic!("the queued unit holds an Immediate Assignment Reject");
        };
        assert_eq!(decoded, reject);
        assert_eq!(
            unit.partial_id(),
            dimrs_l2::ccch::PARTIAL_ID_IMMEDIATE_ASSIGNMENT_REJECT
        );
    }

    #[test]
    fn an_assignment_returns_its_channel_when_the_hold_time_runs_out() {
        let config = config();
        let mut control = ControlPlane::new(&config).unwrap();
        let assignment = control
            .on_channel_request(request(0x01), sn(6), 0, 0)
            .unwrap()
            .assignment()
            .unwrap();
        // 20 s of hold at 15 ms per slot.
        assert_eq!(assignment.expires_at_slot, 20 * 1000 / 15);
        assert_eq!(control.expire(assignment.expires_at_slot - 1), 0);
        assert_eq!(control.expire(assignment.expires_at_slot), 1);
        assert!(control.assignments().is_empty());
        assert_eq!(control.summary().expired_assignments, 1);

        let reassigned = control
            .on_channel_request(request(0x02), sn(6), 0, assignment.expires_at_slot)
            .unwrap()
            .assignment()
            .unwrap();
        assert_eq!(
            reassigned.channel.channel_identifier,
            assignment.channel.channel_identifier
        );
    }
    #[test]
    fn two_call_legs_reserve_distinct_traffic_channels_without_blocking_setup() {
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp8000;
        config.validate().unwrap();
        let mut control = ControlPlane::new(&config).unwrap();
        let mut transfers = Vec::new();
        for reference in [1, 2] {
            let source = control
                .on_channel_request(
                    ChannelRequest {
                        setup_reason: SetupReason::CircuitSwitchedOrigination,
                        random_reference: reference,
                    },
                    sn(0),
                    0,
                    0,
                )
                .unwrap()
                .assignment()
                .unwrap();
            assert!(
                control
                    .call_channels
                    .iter()
                    .all(|target| !target.channel.overlaps(source.channel.channel))
            );
            transfers.push(control.reserve_call_transfer(source, 1).unwrap());
        }
        assert_eq!(
            transfers
                .iter()
                .map(|transfer| transfer.target.channel.channel_identifier)
                .collect::<Vec<_>>(),
            [0x19, 0x1A]
        );
        assert!(
            !transfers[0]
                .target
                .channel
                .channel
                .overlaps(transfers[1].target.channel.channel)
        );
        assert_eq!(
            control.reserve_call_transfer(transfers[0].source, 2),
            Some(transfers[0])
        );
        control.cancel_transfer(transfers[0]);
        assert_eq!(
            control
                .reserve_call_transfer(transfers[0].source, 3)
                .unwrap()
                .target
                .channel
                .channel_identifier,
            0x19
        );
    }

    #[test]
    fn call_setup_prefers_a_control_channel_that_keeps_transfer_fallback_available() {
        for reason in [
            SetupReason::IncomingResponse,
            SetupReason::CircuitSwitchedOrigination,
        ] {
            let mut control = ControlPlane::new(&config()).unwrap();
            let assignment = control
                .on_channel_request(
                    ChannelRequest {
                        setup_reason: reason,
                        random_reference: 1,
                    },
                    sn(0),
                    0,
                    0,
                )
                .unwrap()
                .assignment()
                .unwrap();
            let transfer = control.reserve_call_transfer(assignment, 1).unwrap();
            assert!(
                !assignment
                    .channel
                    .channel
                    .overlaps(transfer.target.channel.channel)
            );
        }
        let mut control = ControlPlane::new(&config()).unwrap();
        control.pool.retain(|channel| channel.channel.offset == 1);
        let assignment = control
            .on_channel_request(
                ChannelRequest {
                    setup_reason: SetupReason::IncomingResponse,
                    random_reference: 1,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        assert_eq!(assignment.channel.channel.offset, 1);
    }
    #[test]
    fn call_control_setup_avoids_derived_voice_channels_when_possible() {
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp8000;
        let mut control = ControlPlane::new(&config).unwrap();
        let assignment = control
            .on_channel_request(
                ChannelRequest {
                    setup_reason: SetupReason::IncomingResponse,
                    random_reference: 1,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        assert!(
            control
                .call_channels
                .iter()
                .all(|target| !assignment.channel.channel.overlaps(target.channel))
        );
    }
}
