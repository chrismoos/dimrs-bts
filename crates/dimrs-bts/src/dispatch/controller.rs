#[path = "hub.rs"]
mod hub;
#[path = "sip.rs"]
mod sip;

use std::collections::BTreeMap;

use dimrs_l2::CcchUnit;
use dimrs_l3::RachMessage;
use dimrs_l3::ccch::{GroupCallAccept, GroupCallComplete, GroupCallIncomingRequest};
use log::{info, warn};

use crate::BtsError;
use crate::config::{BtsConfig, SLOT_PERIOD_MS};
use crate::control::{ControlPlane, DispatchReservation, MAX_DISPATCH_CHANNELS};
use crate::downlink::CcchQueue;
use crate::operations::ledger::Ledger;
use crate::operations::proto::{DispatchCall, DispatchState};

use super::DispatchQueue;

const PAGE_INTERVAL_SLOTS: u64 = 33;
const LEASE_RENEW_SLOTS: u64 = 666;
const PAGE_TIMEOUT_SLOTS: u64 = 800;
const GRANT_INTERVAL_SLOTS: u64 = 6;
const PROCEEDING_LEAD_SLOTS: u64 = 2 * GRANT_INTERVAL_SLOTS;
const COMPLETE_REPETITIONS: usize = 4;
pub(crate) const HANG_TIME_SLOTS: u64 = 100;
/// A dispatch duration of zero transmits until the talker ends it.
pub(crate) const UNTIL_ENDED_MS: u32 = 0;
// The hub and console begin within the receiver preparation time, so five seconds with nothing
// received means the talker is gone.
const TALKER_SILENCE_SLOTS: u64 = 5_000 / SLOT_PERIOD_MS;
/// How long a keyed handset can stay quiet before it loses the floor.
const TALKER_QUIET_SLOTS: u64 = 10_000 / SLOT_PERIOD_MS;
// A quiet keyed handset sends one speech slot every DTX_period frames of 90 ms. A talking
// handset uses every slot of its channel, which are at most 6 apart.
const DTX_GAP_SLOTS: u64 = crate::protocol::DTX_PERIOD as u64 * 6;
const GROUP_MODIFIER: u8 = 0;
const NO_SECOND_GROUP_ID: u32 = 0;
const REMOTE_INDIVIDUAL_ID: u32 = 0;
const COMPLETE_RR_CAUSE: u8 = 0x80;

struct Job {
    record: DispatchCall,
    phase: Phase,
    next_message_slot: u64,
    next_lease_slot: u64,
    initiating_individual_id: u32,
    proceeding_until_slot: u64,
    last_speech_slot: std::cell::Cell<u64>,
    last_voice_slot: std::cell::Cell<u64>,
    last_received_slot: std::cell::Cell<Option<u64>>,
}

impl Job {
    fn start_talking(&self, now: u64) {
        self.last_speech_slot.set(now);
        self.last_voice_slot.set(now);
        self.last_received_slot.set(None);
    }

    fn talker_is_silent(&self, now: u64) -> bool {
        now.saturating_sub(self.last_speech_slot.get()) >= TALKER_SILENCE_SLOTS
            || now.saturating_sub(self.last_voice_slot.get()) >= TALKER_QUIET_SLOTS
    }

    fn proceeding(&self) -> Result<CcchUnit, BtsError> {
        let proceeding = GroupCallAccept {
            individual_id: self.initiating_individual_id,
            group_id: self.record.group_id,
            modifier: GROUP_MODIFIER,
        };
        Ok(CcchUnit::addressed(
            proceeding.encode()?,
            self.record.group_id,
        ))
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Paging {
        deadline_slot: u64,
    },
    Talking {
        reservation: DispatchReservation,
        talking_until_slot: u64,
    },
    HangTime {
        reservation: DispatchReservation,
        deadline_slot: u64,
        outcome: Outcome,
    },
}

impl Phase {
    fn reservation(self) -> Option<DispatchReservation> {
        match self {
            Self::Paging { .. } => None,
            Self::Talking { reservation, .. } | Self::HangTime { reservation, .. } => {
                Some(reservation)
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Outcome {
    Cancelled,
    NoResponse,
    NoChannel,
    NoAudioChannel,
    GroupBusy,
    DurationElapsed,
    TransmissionEnded,
    CellStopped,
    HubUnavailable,
}

impl Outcome {
    fn rejects_request(&self) -> bool {
        self.state() == DispatchState::Failed
    }

    fn state(&self) -> DispatchState {
        match self {
            Self::Cancelled | Self::DurationElapsed | Self::TransmissionEnded => {
                DispatchState::Ended
            }
            Self::NoResponse
            | Self::NoChannel
            | Self::NoAudioChannel
            | Self::GroupBusy
            | Self::CellStopped
            | Self::HubUnavailable => DispatchState::Failed,
        }
    }

    fn detail(&self) -> &'static str {
        match self {
            Self::Cancelled => "Dispatch cancelled",
            Self::NoResponse => "No registered group member answered paging",
            Self::NoChannel => "No dispatch traffic channel available",
            Self::NoAudioChannel => "No dispatch channel available for the selected voice rate",
            Self::GroupBusy => "The talkgroup already has an active dispatch call",
            Self::DurationElapsed => "Dispatch traffic grant expired",
            Self::TransmissionEnded => "Talkgroup hang time expired",
            Self::CellStopped => "Cell stopped before dispatch completed",
            Self::HubUnavailable => "Shared talkgroup is busy or the hub is unavailable",
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FloorRequest {
    pub reservation: DispatchReservation,
    pub individual_id: u32,
    pub modifier: Option<u8>,
    pub received_slot: u64,
    pub now: u64,
}

pub(crate) struct DispatchController {
    run: String,
    network: String,
    queue: DispatchQueue,
    forward_speech: bool,
    capture_only: bool,
    listener: Option<crate::operations::dispatch_listen::AudioMonitor>,
    microphone: crate::operations::dispatch_audio::AudioIngress,
    sip: Option<crate::sip::Gateway>,
    sip_talker_id: u32,
    sip_calls: BTreeMap<i64, sip::SipDispatch>,
    hub: Option<crate::hub_ptt::HubPtt>,
    hub_pending: BTreeMap<String, hub::Pending>,
    hub_jobs: BTreeMap<i64, hub::HubJob>,
    codec: crate::VoiceCodec,
    jobs: BTreeMap<i64, Job>,
}

impl DispatchController {
    pub fn new(config: &BtsConfig, queue: DispatchQueue, run: String) -> Self {
        Self {
            run,
            network: format!(
                "{:03}-{:0width$}",
                config.cell.mcc,
                config.cell.ndc,
                width = usize::from(config.cell.ndc_digits),
            ),
            queue,
            forward_speech: config.dispatch.forward_speech,
            capture_only: config.dispatch.capture_only,
            listener: None,
            microphone: Default::default(),
            sip: None,
            sip_talker_id: 1,
            sip_calls: BTreeMap::new(),
            hub: None,
            hub_pending: BTreeMap::new(),
            hub_jobs: BTreeMap::new(),
            codec: config.voice_codec,
            jobs: BTreeMap::new(),
        }
    }

    pub fn with_listener(
        mut self,
        listener: Option<crate::operations::dispatch_listen::AudioMonitor>,
    ) -> Self {
        self.listener = listener;
        self
    }

    fn monitor_speech(
        &self,
        id: i64,
        reservation: DispatchReservation,
        now: u64,
        ntu: [i8; dimrs_coding::maps::NTU_RS],
    ) {
        if let Some(job) = self.jobs.get(&id) {
            job.last_speech_slot.set(now);
            job.last_voice_slot.set(now);
        }
        if !self.capture_only
            && let Some(link) = &self.hub
        {
            link.speech(
                reservation.group_id,
                crate::VoiceCodec::from_interleave(reservation.channel.channel.interleave)
                    .expect("voice channel codec is supported"),
                ntu,
            );
        }
        if !self.capture_only
            && let Some(listener) = &self.listener
        {
            listener.publish(
                &self.network,
                reservation.group_id,
                reservation.talker_id,
                &self.run,
                id,
                crate::voice::SpeechBurst {
                    ntu,
                    rate: crate::VoiceCodec::from_interleave(
                        reservation.channel.channel.interleave,
                    )
                    .expect("voice channel has supported interleave"),
                },
            );
        }
    }

    pub fn with_microphone(
        mut self,
        audio: crate::operations::dispatch_audio::AudioIngress,
    ) -> Self {
        self.microphone = audio;
        self
    }

    pub fn poll_microphone(
        &self,
        audio: &crate::operations::dispatch_audio::AudioIngress,
        now: u64,
    ) {
        for (&id, job) in &self.jobs {
            if let Phase::Talking {
                reservation,
                talking_until_slot,
            } = job.phase
                && now < talking_until_slot
                && job.initiating_individual_id == REMOTE_INDIVIDUAL_ID
                && reservation.talker_id == job.record.talker_id
                && !job.record.cancellation_requested
            {
                if let Some(call) = self.sip_calls.get(&id)
                    && !call.ended
                {
                    while let Some(frames) = call.audio.downlink.pop() {
                        let ntu = frames.ntu();
                        self.monitor_speech(id, reservation, now, ntu);
                        self.queue.speech(reservation, now, ntu);
                    }
                }
                for ntu in audio.drain(id) {
                    self.monitor_speech(id, reservation, now, ntu);
                    self.queue.speech(reservation, now, ntu);
                }
            }
        }
    }

    pub fn on_speech(
        &self,
        reservation: DispatchReservation,
        received_slot: u64,
        now: u64,
        ntu: [i8; dimrs_coding::maps::NTU_RS],
    ) {
        if let Some((&id, job)) = self.jobs.iter().find(|(_, job)| matches!(job.phase, Phase::Talking { reservation: current, talking_until_slot } if current == reservation && now < talking_until_slot)) {
            let quiet = job
                .last_received_slot
                .replace(Some(received_slot))
                .is_none_or(|previous| received_slot.saturating_sub(previous) >= DTX_GAP_SLOTS);
            let last_voice_slot = job.last_voice_slot.get();
            self.monitor_speech(id, reservation, now, ntu);
            if quiet {
                job.last_voice_slot.set(last_voice_slot);
            }
            if self.forward_speech {
                self.queue.speech(reservation, now, ntu);
            }
        }
    }

    pub fn poll(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
        now: u64,
    ) -> Result<(), BtsError> {
        self.poll_hub(ledger, control, ccch, now)?;
        self.poll_sip(ledger)?;
        for record in ledger.claim_dispatch(
            &self.network,
            &self.run,
            MAX_DISPATCH_CHANNELS.saturating_sub(self.jobs.len()),
        )? {
            let id = record.id;
            self.jobs.insert(
                id,
                Job {
                    record,
                    phase: Phase::Paging {
                        deadline_slot: now.saturating_add(PAGE_TIMEOUT_SLOTS),
                    },
                    next_message_slot: now,
                    next_lease_slot: now + LEASE_RENEW_SLOTS,
                    initiating_individual_id: REMOTE_INDIVIDUAL_ID,
                    proceeding_until_slot: 0,
                    last_speech_slot: std::cell::Cell::new(0),
                    last_voice_slot: std::cell::Cell::new(0),
                    last_received_slot: std::cell::Cell::new(None),
                },
            );
            if control
                .dispatch_reservations()
                .iter()
                .any(|reservation| reservation.group_id == self.jobs[&id].record.group_id)
            {
                self.finish(ledger, control, ccch, id, Outcome::GroupBusy)?;
            }
        }
        let ids: Vec<_> = self.jobs.keys().copied().collect();
        for id in ids {
            let job = self
                .jobs
                .get_mut(&id)
                .expect("selected dispatch job exists");
            if now >= job.next_lease_slot {
                job.record = ledger.update_dispatch(&job.record, &self.run)?;
                job.next_lease_slot = now + LEASE_RENEW_SLOTS;
            }
            if self
                .hub
                .as_ref()
                .is_some_and(|link| link.mapped_group(self.jobs[&id].record.group_id).is_some())
                && !self.hub_jobs.contains_key(&id)
                && matches!(self.jobs[&id].phase, Phase::Paging { .. })
            {
                if !self.hub_pending.values().any(|pending| pending.id == id) {
                    self.request_hub(
                        id,
                        hub::PendingKind::Start {
                            individual_id: REMOTE_INDIVIDUAL_ID,
                        },
                        ledger,
                        control,
                        ccch,
                    )?;
                }
                if self.hub_pending.values().any(|pending| pending.id == id) {
                    let cancelled = ledger.dispatch_call(id)?.cancellation_requested;
                    let expired = matches!(self.jobs[&id].phase,Phase::Paging{deadline_slot} if now>=deadline_slot);
                    if cancelled || expired {
                        self.finish(
                            ledger,
                            control,
                            ccch,
                            id,
                            if cancelled {
                                Outcome::Cancelled
                            } else {
                                Outcome::HubUnavailable
                            },
                        )?;
                    }
                    continue;
                }
                if !self.jobs.contains_key(&id) {
                    continue;
                }
            }
            let cancelled = ledger.dispatch_call(id)?.cancellation_requested;
            let job = &self.jobs[&id];
            if let Phase::Talking { reservation, .. } = job.phase
                && !cancelled
                && job.record.duration_ms == UNTIL_ENDED_MS
                && job.talker_is_silent(now)
            {
                warn!(
                    "Dispatch talker silent id={id} group_id={:#08X} talker_id={:#08X}, ending transmission",
                    reservation.group_id, reservation.talker_id
                );
                self.end_transmission(
                    ledger,
                    reservation,
                    now,
                    "Talker no longer heard. Waiting for another talker",
                )?;
            }
            let phase = self.jobs[&id].phase;
            match phase {
                Phase::Paging { .. } if cancelled => {
                    self.finish(ledger, control, ccch, id, Outcome::Cancelled)?;
                    continue;
                }
                Phase::Paging { deadline_slot } if now >= deadline_slot => {
                    self.finish(ledger, control, ccch, id, Outcome::NoResponse)?;
                    continue;
                }
                Phase::Talking { reservation, .. } if now >= reservation.expires_at_slot => {
                    let outcome = if cancelled {
                        Outcome::Cancelled
                    } else {
                        Outcome::DurationElapsed
                    };
                    self.finish(ledger, control, ccch, id, outcome)?;
                    continue;
                }
                Phase::Talking {
                    reservation,
                    talking_until_slot,
                } if cancelled || now >= talking_until_slot => {
                    let outcome = if cancelled {
                        Outcome::Cancelled
                    } else {
                        Outcome::DurationElapsed
                    };
                    let deadline_slot = if cancelled {
                        now.saturating_add(HANG_TIME_SLOTS)
                            .min(reservation.expires_at_slot)
                    } else {
                        reservation.expires_at_slot
                    };
                    if cancelled && !self.queue.hang_time(reservation, now, deadline_slot) {
                        return Err(BtsError::ControlQueueFull);
                    }
                    let job = self
                        .jobs
                        .get_mut(&id)
                        .expect("selected dispatch job exists");
                    job.phase = Phase::HangTime {
                        reservation,
                        deadline_slot,
                        outcome,
                    };
                    job.record.detail = "Dispatch hang time. Waiting for another talker".into();
                    job.record = ledger.update_dispatch(&job.record, &self.run)?;
                    self.release_hub_floor(id);
                }
                _ => {}
            }
            let job = self
                .jobs
                .get_mut(&id)
                .expect("selected dispatch job exists");
            if let Phase::HangTime {
                deadline_slot,
                outcome,
                ..
            } = job.phase
                && now >= deadline_slot
            {
                self.finish(ledger, control, ccch, id, outcome)?;
                continue;
            }
            if now < job.next_message_slot {
                continue;
            }
            let (unit, interval) = if let Some(reservation) = job.phase.reservation() {
                if now < job.proceeding_until_slot {
                    (job.proceeding()?, GRANT_INTERVAL_SLOTS)
                } else {
                    (reservation.grant(GROUP_MODIFIER)?, GRANT_INTERVAL_SLOTS)
                }
            } else {
                let page = GroupCallIncomingRequest {
                    group_id_1: job.record.group_id,
                    group_id_2: NO_SECOND_GROUP_ID,
                    modifier_1: GROUP_MODIFIER,
                    modifier_2: GROUP_MODIFIER,
                };
                (
                    CcchUnit::addressed(page.encode()?, job.record.group_id),
                    PAGE_INTERVAL_SLOTS,
                )
            };
            // A full CCCH is back-pressure. The unit is retried on the next poll.
            if ccch.push(unit) {
                job.next_message_slot = now.saturating_add(interval);
            }
        }
        Ok(())
    }

    pub fn on_response(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
        message: RachMessage,
        now: u64,
    ) -> Result<(), BtsError> {
        if let RachMessage::GroupCallRequest {
            individual_id,
            group_id,
            service_area_id,
            modifier,
        } = message
        {
            if modifier != GROUP_MODIFIER {
                warn!(
                    "Unsupported dispatch modifier={modifier:#04X} individual_id={individual_id:#08X} group_id={group_id:#08X}"
                );
                return Ok(());
            }
            if self.jobs.values().any(|job| {
                job.record.group_id == group_id && job.initiating_individual_id == individual_id
            }) {
                return Ok(());
            }
            if self
                .jobs
                .values()
                .any(|job| job.record.group_id == group_id)
                || control
                    .dispatch_reservations()
                    .iter()
                    .any(|reservation| reservation.group_id == group_id)
            {
                info!(
                    "PTT initiation rejected: individual_id={individual_id:#08X} group_id={group_id:#08X} reason=group_busy"
                );
                return send_complete(ccch, individual_id, group_id);
            }
            let Some(record) = ledger.claim_mobile_dispatch(
                &self.network,
                &self.run,
                individual_id,
                group_id,
                now,
            )?
            else {
                warn!(
                    "Dispatch initiation ignored for an unregistered member or occupied group individual_id={individual_id:#08X} group_id={group_id:#08X}"
                );
                return Ok(());
            };
            let id = record.id;
            self.jobs.insert(
                id,
                Job {
                    record,
                    phase: Phase::Paging {
                        deadline_slot: now.saturating_add(PAGE_TIMEOUT_SLOTS),
                    },
                    next_message_slot: now,
                    next_lease_slot: now + LEASE_RENEW_SLOTS,
                    initiating_individual_id: individual_id,
                    proceeding_until_slot: 0,
                    last_speech_slot: std::cell::Cell::new(0),
                    last_voice_slot: std::cell::Cell::new(0),
                    last_received_slot: std::cell::Cell::new(None),
                },
            );
            info!(
                "Handset dispatch request id={id} individual_id={individual_id:#08X} group_id={group_id:#08X} service_area_id={service_area_id}"
            );
            return self.start_grant(ledger, control, ccch, id, individual_id, now);
        }
        let RachMessage::GroupCallIncomingResponse {
            individual_id,
            group_id,
            ..
        } = message
        else {
            return Ok(());
        };
        let Some(id) = self.jobs.iter().find_map(|(&id, job)| {
            (job.record.group_id == group_id
                && matches!(job.phase, Phase::Paging { deadline_slot } if now < deadline_slot))
            .then_some(id)
        }) else {
            log::debug!(
                "PTT paging response ignored: individual_id={individual_id:#08X} group_id={group_id:#08X} reason=no_pending_page"
            );
            return Ok(());
        };
        if ledger.dispatch_call(id)?.cancellation_requested
            || !ledger
                .dispatch_members(&self.network, group_id)?
                .contains(&individual_id)
        {
            return Ok(());
        }
        self.start_grant(ledger, control, ccch, id, individual_id, now)
    }

    fn start_grant(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
        id: i64,
        individual_id: u32,
        now: u64,
    ) -> Result<(), BtsError> {
        if self
            .hub
            .as_ref()
            .is_some_and(|link| link.mapped_group(self.jobs[&id].record.group_id).is_some())
            && !self.hub_jobs.contains_key(&id)
        {
            return self.request_hub(
                id,
                hub::PendingKind::Start { individual_id },
                ledger,
                control,
                ccch,
            );
        }
        let job = self
            .jobs
            .get_mut(&id)
            .expect("selected dispatch job exists");
        let group_id = job.record.group_id;
        let duration_slots = talk_slots(job.record.duration_ms);
        let microphone = self.microphone.contains(id) || self.sip_calls.contains_key(&id);
        let requires_audio_channel = self.hub_jobs.contains_key(&id)
            || microphone
            || (!self.capture_only && job.initiating_individual_id != REMOTE_INDIVIDUAL_ID);
        let hold_slots = duration_slots.saturating_add(HANG_TIME_SLOTS);
        let reservation = if requires_audio_channel {
            control.reserve_dispatch_audio(group_id, job.record.talker_id, now, hold_slots)
        } else {
            control.reserve_dispatch_for(group_id, job.record.talker_id, now, hold_slots)
        };
        let Some(reservation) = reservation else {
            return self.finish(
                ledger,
                control,
                ccch,
                id,
                if requires_audio_channel {
                    Outcome::NoAudioChannel
                } else {
                    Outcome::NoChannel
                },
            );
        };
        let talking_until_slot = now
            .saturating_add(duration_slots)
            .min(reservation.expires_at_slot.saturating_sub(HANG_TIME_SLOTS));
        if talking_until_slot <= now {
            control.release_dispatch(reservation);
            return self.finish(ledger, control, ccch, id, Outcome::NoChannel);
        }
        job.phase = Phase::Talking {
            reservation,
            talking_until_slot,
        };
        job.start_talking(now);
        if !self.queue.install_until(reservation, talking_until_slot) {
            return Err(BtsError::ControlQueueFull);
        }
        // STD-32 §4.4.2.6(1): the initiating mobile recognizes its own call only from a
        // Proceeding with its own individual ID, so Proceeding repeats alone before
        // the first Grant.
        let proceeding_sent = ccch.push(job.proceeding()?);
        job.proceeding_until_slot = now.saturating_add(PROCEEDING_LEAD_SLOTS);
        job.record.state = DispatchState::Granted as i32;
        job.record.detail = if microphone {
            "Traffic grant queued for live microphone speech"
        } else if self.forward_speech {
            "Traffic grant queued. Encoded speech relay enabled"
        } else {
            "Traffic grant queued. Speech relay disabled"
        }
        .into();
        job.record.channel_identifier = Some(u32::from(reservation.channel.channel_identifier));
        job.record.responding_individual_id = Some(individual_id);
        job.record.current_talker_id = Some(reservation.talker_id);
        job.record = ledger.update_dispatch(&job.record, &self.run)?;
        ledger.link_dispatch_session(id, &self.run, reservation)?;
        job.next_message_slot = if proceeding_sent {
            now.saturating_add(GRANT_INTERVAL_SLOTS)
        } else {
            now
        };
        self.hub_receiver_ready(id);
        info!(
            "Dispatch grant id={id} group_id={group_id:#08X} talker_id={:#08X} responding_individual_id={individual_id:#08X} channel={:#04X} expires_at_slot={} speech_relay={}",
            reservation.talker_id,
            reservation.channel.channel_identifier,
            reservation.expires_at_slot,
            self.forward_speech,
        );
        Ok(())
    }

    pub fn on_floor_request(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
        request: FloorRequest,
    ) -> Result<(), BtsError> {
        if request.modifier.unwrap_or(GROUP_MODIFIER) != GROUP_MODIFIER
            || request.received_slot > request.now
        {
            return Ok(());
        }
        let Some(id) = self.jobs.iter().find_map(|(&id, job)| {
            matches!(job.phase, Phase::HangTime { reservation, deadline_slot, outcome: Outcome::DurationElapsed | Outcome::TransmissionEnded, .. }
                if reservation == request.reservation && request.now < deadline_slot && request.received_slot >= deadline_slot.saturating_sub(HANG_TIME_SLOTS) && request.received_slot < deadline_slot).then_some(id)
        }) else { return Ok(()); };
        if ledger.dispatch_call(id)?.cancellation_requested
            || !ledger
                .dispatch_members(&self.network, request.reservation.group_id)?
                .contains(&request.individual_id)
        {
            return Ok(());
        }
        if self
            .hub
            .as_ref()
            .is_some_and(|link| link.mapped_group(request.reservation.group_id).is_some())
            && !self
                .hub_jobs
                .get(&id)
                .is_some_and(|job| !job.remote && job.talker == request.individual_id)
        {
            return self.request_hub(
                id,
                hub::PendingKind::Retarget(request),
                ledger,
                control,
                ccch,
            );
        }
        let job = self
            .jobs
            .get_mut(&id)
            .expect("selected dispatch job exists");
        let duration_slots = talk_slots(job.record.duration_ms);
        let Some(reservation) = control.retarget_dispatch(
            request.reservation,
            request.individual_id,
            request.now,
            duration_slots.saturating_add(HANG_TIME_SLOTS),
        ) else {
            return Ok(());
        };
        let talking_until_slot = request
            .now
            .saturating_add(duration_slots)
            .min(reservation.expires_at_slot.saturating_sub(HANG_TIME_SLOTS));
        job.phase = Phase::Talking {
            reservation,
            talking_until_slot,
        };
        job.start_talking(request.now);
        if !self
            .queue
            .replace_until(request.reservation, reservation, talking_until_slot)
        {
            return Err(BtsError::ControlQueueFull);
        }
        // Grants repeat every GRANT_INTERVAL_SLOTS, so one lost to a full CCCH is resent.
        let _ = ccch.push(reservation.grant(GROUP_MODIFIER)?);
        job.record.current_talker_id = Some(request.individual_id);
        job.record.responding_individual_id = Some(request.individual_id);
        job.record.detail = if self.forward_speech {
            "Handset granted the floor. Encoded speech relay enabled"
        } else {
            "Handset granted the floor. Speech relay disabled"
        }
        .into();
        job.record = ledger.update_dispatch(&job.record, &self.run)?;
        ledger.link_dispatch_session(id, &self.run, reservation)?;
        job.next_message_slot = request.now.saturating_add(GRANT_INTERVAL_SLOTS);
        info!(
            "Dispatch floor granted id={id} group_id={:#08X} talker_id={:#08X} channel={:#04X} expires_at_slot={} speech_relay={}",
            reservation.group_id,
            reservation.talker_id,
            reservation.channel.channel_identifier,
            reservation.expires_at_slot,
            self.forward_speech,
        );
        Ok(())
    }

    pub fn traffic_until_slot(&self, reservation: DispatchReservation) -> Option<u64> {
        self.jobs.values().find_map(|job| match job.phase {
            Phase::Talking {
                reservation: active,
                talking_until_slot,
            } if active == reservation => Some(talking_until_slot),
            Phase::HangTime {
                reservation: active,
                deadline_slot,
                ..
            } if active == reservation => Some(deadline_slot.saturating_sub(HANG_TIME_SLOTS)),
            _ => None,
        })
    }

    pub fn on_end_transmission(
        &mut self,
        ledger: &mut Ledger,
        reservation: DispatchReservation,
        now: u64,
    ) -> Result<(), BtsError> {
        self.end_transmission(
            ledger,
            reservation,
            now,
            "Handset ended transmission. Waiting for another talker",
        )
    }

    fn end_transmission(
        &mut self,
        ledger: &mut Ledger,
        reservation: DispatchReservation,
        now: u64,
        detail: &str,
    ) -> Result<(), BtsError> {
        let Some(job) = self.jobs.values_mut().find(|job| matches!(job.phase, Phase::Talking { reservation: active, .. } if active == reservation && now < active.expires_at_slot)) else {
            return Ok(());
        };
        let deadline_slot = now
            .saturating_add(HANG_TIME_SLOTS)
            .min(reservation.expires_at_slot);
        if !self.queue.hang_time(reservation, now, deadline_slot) {
            return Err(BtsError::ControlQueueFull);
        }
        job.phase = Phase::HangTime {
            reservation,
            deadline_slot,
            outcome: Outcome::TransmissionEnded,
        };
        job.proceeding_until_slot = job.proceeding_until_slot.min(now);
        job.record.detail = detail.into();
        job.record = ledger.update_dispatch(&job.record, &self.run)?;
        info!(
            "Dispatch transmission ended id={} group_id={:#08X} talker_id={:#08X} hang_until_slot={deadline_slot}",
            job.record.id, reservation.group_id, reservation.talker_id
        );
        let id = job.record.id;
        self.release_hub_floor(id);
        Ok(())
    }

    fn finish(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
        id: i64,
        outcome: Outcome,
    ) -> Result<(), BtsError> {
        let Some(mut job) = self.jobs.remove(&id) else {
            return Ok(());
        };
        self.release_hub_floor(id);
        self.hub_pending.retain(|_, pending| pending.id != id);
        if let Some(reservation) = job.phase.reservation() {
            control.release_dispatch(reservation);
            if !self.queue.release(reservation) {
                return Err(BtsError::ControlQueueFull);
            }
        }
        if !matches!(outcome, Outcome::CellStopped | Outcome::GroupBusy) {
            send_complete(
                ccch,
                if outcome.rejects_request() {
                    job.initiating_individual_id
                } else {
                    REMOTE_INDIVIDUAL_ID
                },
                job.record.group_id,
            )?;
        }
        job.record.state = outcome.state() as i32;
        job.record.detail = outcome.detail().into();
        ledger.update_dispatch(&job.record, &self.run)?;
        info!(
            "Dispatch ended id={id} group_id={:#08X} detail={}",
            job.record.group_id,
            outcome.detail()
        );
        Ok(())
    }

    pub fn stop(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
    ) -> Result<(), BtsError> {
        for id in self.jobs.keys().copied().collect::<Vec<_>>() {
            self.finish(ledger, control, ccch, id, Outcome::CellStopped)?;
        }
        if let Some(link) = &self.hub {
            link.set_radio_active(false);
        }
        Ok(())
    }
}

/// STD-32 §4.4.2.6(1): a Complete with the individual ID of a mobile rejects that mobile's request.
/// A normal end sets the ID to 0.
fn send_complete(ccch: &CcchQueue, individual_id: u32, group_id: u32) -> Result<(), BtsError> {
    let complete = GroupCallComplete {
        individual_id,
        group_id,
        rr_cause: COMPLETE_RR_CAUSE,
        modifier: GROUP_MODIFIER,
        trailing: dimrs_l3::octet_string::OctetString::new(&[]),
    };
    let unit = CcchUnit::addressed(complete.encode()?, group_id);
    let sent = (0..COMPLETE_REPETITIONS)
        .take_while(|_| ccch.push(unit))
        .count();
    if sent < COMPLETE_REPETITIONS {
        warn!(
            "Group Call Complete repeats cut short by a full CCCH: group_id={group_id:#08X} sent={sent}"
        );
    }
    Ok(())
}

fn talk_slots(duration_ms: u32) -> u64 {
    if duration_ms == UNTIL_ENDED_MS {
        crate::control::OPEN_ENDED_SLOT
    } else {
        u64::from(duration_ms).div_ceil(SLOT_PERIOD_MS)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dimrs_coding::SlotNumber;
    use dimrs_l2::sdb::SdbPayload;
    use dimrs_l3::CcchMessage;
    use dimrs_phy::prep::{CenterMode, PrepConfig, SymbolRateMode};
    use dimrs_rx::{BatchConfig, BatchReceiver};

    use crate::downlink::{DownlinkScheduler, SlotKind};
    use crate::operations::ledger::tests::fixture;

    use super::*;

    fn response(individual_id: u32, group_id: u32) -> RachMessage {
        RachMessage::GroupCallIncomingResponse {
            individual_id,
            group_id,
            modifier: 0,
        }
    }

    #[cfg(feature = "sip-backend")]
    #[test]
    fn sip_dispatch_pages_members_answers_after_grant_and_cancels_on_hangup() {
        let mut fixture = fixture();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut tx = crate::dispatch::DispatchTx::new(fixture.config.cell.carrier);
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let gateway = crate::sip::test_support::TestGateway::new();
        let audio = crate::sip::Audio::default();
        gateway
            .groups
            .send(crate::sip::Event::Incoming {
                id: "ptt".into(),
                destination: crate::sip::Destination::Talkgroup(1),
                caller: "1001".into(),
                audio: audio.clone(),
            })
            .unwrap();
        let mut controller = DispatchController::new(&fixture.config, tx.queue(), "owner".into())
            .with_sip(Some(gateway.gateway.clone()), 2);
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 10)
            .unwrap();
        let call = fixture.ledger.dispatch_calls().unwrap().remove(0);
        assert_eq!(call.state, DispatchState::Paging as i32);
        controller
            .on_response(&mut fixture.ledger, &mut control, &ccch, response(1, 1), 20)
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 21)
            .unwrap();
        assert_eq!(gateway.next_command(), "answer:ptt");
        let reservation = control.dispatch_reservations()[0];
        assert_eq!(
            reservation.channel.channel.interleave,
            crate::traffic::VSELP_8000_INTERLEAVE_SLOTS as u8
        );
        audio
            .downlink
            .push([dimrs_coding::speech::PrioritizedSpeechFrame::idle(); 2].into())
            .unwrap();
        controller.poll_microphone(&Default::default(), 22);
        let sn = SlotNumber::new(u32::from(reservation.channel.channel.offset)).unwrap();
        tx.next(sn, 22).unwrap();
        assert!(tx.forwarded(sn, 22).is_some());
        gateway
            .groups
            .send(crate::sip::Event::Ended {
                id: "ptt".into(),
                status: 200,
            })
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 23)
            .unwrap();
        assert!(
            fixture
                .ledger
                .dispatch_call(call.id)
                .unwrap()
                .cancellation_requested
        );
        assert!(matches!(
            controller.jobs[&call.id].phase,
            Phase::HangTime { .. }
        ));
    }

    #[test]
    fn microphone_pcm_survives_the_production_three_slot_dispatch_waveform_in_order() {
        use dimrs_coding::maps::{NTU_CELLS, STEAL_CODE_NTU_INDEX, real_symbol_vars, real_symbols};
        let mut fixture = fixture();
        fixture.config.radio.sample_rate_hz = dimrs_phy::SAMPLE_RATE_HZ;
        let mut scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let call = fixture
            .ledger
            .queue_dispatch(fixture.request("microphone-waveform"))
            .unwrap();
        let audio = crate::operations::dispatch_audio::AudioIngress::default();
        audio.open(call.id, call.duration_ms).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into())
                .with_microphone(audio.clone());
        let pcm: Vec<_> = hound::WavReader::open(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sample-sound.wav"
        )))
        .unwrap()
        .samples::<i16>()
        .take(7920)
        .collect::<Result<_, _>>()
        .unwrap();
        assert_eq!(pcm.len(), 7920);
        let mut reference = dimrs_vocoder::Encoder::new();
        let expected: Vec<_> = pcm
            .as_chunks::<180>()
            .0
            .iter()
            .map(|frame| {
                reference
                    .encode(&frame.map(|sample| f32::from(sample) / 32768.0))
                    .unwrap()
            })
            .collect();
        let mut samples = Vec::new();
        let mut sequence = 0;
        for now in 0..100 {
            if now == 10 {
                controller
                    .poll(&mut fixture.ledger, &mut control, &ccch, now)
                    .unwrap();
            }
            if now == 20 {
                controller
                    .on_response(
                        &mut fixture.ledger,
                        &mut control,
                        &ccch,
                        response(1, 1),
                        now,
                    )
                    .unwrap();
            }
            if (20..=80).contains(&now) && (now - 20) % 6 == 0 {
                let chunk = &pcm[sequence * 720..(sequence + 1) * 720];
                let bytes: Vec<_> = chunk
                    .iter()
                    .flat_map(|sample| sample.to_le_bytes())
                    .collect();
                audio
                    .push(
                        call.id,
                        sequence as u64,
                        &bytes,
                        crate::VoiceCodec::Vselp8000,
                    )
                    .unwrap();
                sequence += 1;
                controller.poll_microphone(&audio, now);
            }
            samples.extend_from_slice(
                scheduler
                    .next_slot(SlotNumber::new(now as u32).unwrap(), 0)
                    .unwrap()
                    .samples,
            );
        }
        samples.extend_from_slice(scheduler.flush());
        assert_eq!(scheduler.dispatch_speech_counts(), (22, 22));
        let output = BatchReceiver::new(BatchConfig {
            front_end: dimrs_phy::FrontEndConfig {
                prep: PrepConfig {
                    center: CenterMode::Fixed { offset_hz: 0.0 },
                    symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .run(&samples, dimrs_phy::SAMPLE_RATE_HZ)
        .unwrap();
        let mut recovered = Vec::new();
        let mut supervision = Vec::new();
        for slot in output.record.slots {
            let Some(SdbPayload::TchMultiUser(descriptor)) = slot.sdb_fields.map(|sdb| sdb.payload)
            else {
                continue;
            };
            assert_eq!(descriptor.talker_id, 2);
            let sn = slot.sn.unwrap().get();
            assert_eq!(sn % 3, 2);
            supervision.push(descriptor.supervision);
            if !(20..=83).contains(&sn) {
                continue;
            }
            let symbols = real_symbols(&slot.eq.symbols, &NTU_CELLS);
            let variance = real_symbol_vars(&slot.eq.nvar, &NTU_CELLS);
            let positions: Vec<_> = (0..symbols.len())
                .filter(|at| !STEAL_CODE_NTU_INDEX.contains(at))
                .collect();
            let symbols = std::array::from_fn(|index| symbols[positions[index]]);
            let variance = std::array::from_fn(|index| variance[positions[index]]);
            recovered.extend(
                dimrs_coding::speech::decode(&symbols, &variance)
                    .unwrap()
                    .frames,
            );
        }
        assert_eq!(recovered, expected);
        assert_eq!(
            supervision,
            [0, 0, 0, 0, 0, 1]
                .into_iter()
                .cycle()
                .take(23)
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn microphone_schedules_every_unit_at_the_selected_voice_codec() {
        for rate in [crate::VoiceCodec::Vselp8000, crate::VoiceCodec::Vselp4200] {
            let mut fixture = fixture();
            fixture.config.voice_codec = rate;
            let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
            let ccch = scheduler.ccch_queue();
            let mut tx = crate::dispatch::DispatchTx::new(fixture.config.cell.carrier);
            let mut control = ControlPlane::new(&fixture.config).unwrap();
            let call = fixture
                .ledger
                .queue_dispatch(fixture.request("microphone-cadence"))
                .unwrap();
            let audio = crate::operations::dispatch_audio::AudioIngress::default();
            audio.open(call.id, call.duration_ms).unwrap();
            let mut controller =
                DispatchController::new(&fixture.config, tx.queue(), "owner".into())
                    .with_microphone(audio.clone());
            let mut sequence = 0;
            for now in 0..100 {
                if now == 10 {
                    controller
                        .poll(&mut fixture.ledger, &mut control, &ccch, now)
                        .unwrap();
                }
                if now == 20 {
                    controller
                        .on_response(
                            &mut fixture.ledger,
                            &mut control,
                            &ccch,
                            response(1, 1),
                            now,
                        )
                        .unwrap();
                }
                if (20..=80).contains(&now) && (now - 20) % 6 == 0 {
                    audio.push(call.id, sequence, &[0; 1440], rate).unwrap();
                    sequence += 1;
                    controller.poll_microphone(&audio, now);
                }
                let sn = SlotNumber::new(now as u32).unwrap();
                tx.next(sn, now).unwrap();
                tx.forwarded(sn, now);
            }
            let expected_units = if rate == crate::VoiceCodec::Vselp8000 {
                22
            } else {
                11
            };
            assert_eq!(tx.speech_counts(), (expected_units, expected_units));
        }
    }

    #[test]
    fn microphone_waits_for_member_response_and_stops_when_the_grant_ends() {
        let mut fixture = fixture();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut tx = crate::dispatch::DispatchTx::new(fixture.config.cell.carrier);
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller = DispatchController::new(&fixture.config, tx.queue(), "owner".into());
        let call = fixture
            .ledger
            .queue_dispatch(fixture.request("microphone"))
            .unwrap();
        let audio = crate::operations::dispatch_audio::AudioIngress::default();
        audio.open(call.id, call.duration_ms).unwrap();
        controller = controller.with_microphone(audio.clone());
        let samples: Vec<i16> = (0..720)
            .map(|index| (12000.0 * (std::f64::consts::TAU * index as f64 / 80.0).sin()) as i16)
            .collect();
        let bytes: Vec<_> = samples
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        audio
            .push(call.id, 0, &bytes, crate::VoiceCodec::Vselp8000)
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 10)
            .unwrap();
        controller.poll_microphone(&audio, 10);
        assert_eq!(tx.speech_counts(), (0, 0));
        controller
            .on_response(&mut fixture.ledger, &mut control, &ccch, response(1, 1), 20)
            .unwrap();
        assert_eq!(
            fixture.ledger.dispatch_call(call.id).unwrap().state,
            DispatchState::Granted as i32
        );
        let reservation = control.dispatch_reservations()[0];
        assert_eq!(
            reservation.channel.channel.interleave,
            crate::traffic::VSELP_8000_INTERLEAVE_SLOTS as u8
        );
        controller.poll_microphone(&audio, 21);
        let sn = SlotNumber::new(u32::from(reservation.channel.channel.offset)).unwrap();
        tx.next(sn, 21).unwrap();
        let mut reference = dimrs_vocoder::Encoder::new();
        let mut recovered = Vec::new();
        for now in [21, 24] {
            let ntu = tx
                .forwarded(sn, now)
                .expect("microphone speech reaches the reserved dispatch channel");
            let symbols: Vec<_> = ntu
                .iter()
                .enumerate()
                .filter(|(at, _)| !dimrs_coding::maps::STEAL_CODE_NTU_INDEX.contains(at))
                .map(|(_, level)| f32::from(*level))
                .collect();
            let symbols: [f32; 332] = symbols.try_into().unwrap();
            recovered.extend(
                dimrs_coding::speech::decode(&symbols, &[1.0; 332])
                    .unwrap()
                    .frames,
            );
        }
        let expected: Vec<_> = samples
            .as_chunks::<180>()
            .0
            .iter()
            .map(|pcm| {
                reference
                    .encode(&pcm.map(|sample| f32::from(sample) / 32768.0))
                    .unwrap()
            })
            .collect();
        assert_eq!(recovered, expected);
        assert_eq!(tx.speech_counts(), (2, 2));
        audio
            .push(call.id, 1, &bytes, crate::VoiceCodec::Vselp8000)
            .unwrap();
        fixture.ledger.cancel_dispatch(call.id).unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 25)
            .unwrap();
        controller.poll_microphone(&audio, 25);
        assert_eq!(tx.speech_counts(), (2, 2));
    }

    #[tokio::test]
    async fn listening_receives_handset_speech_without_radio_relay_and_stops_on_eot() {
        use tokio_stream::StreamExt;
        let mut fixture = fixture();
        fixture.config.dispatch.forward_speech = false;
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let monitor = crate::operations::dispatch_listen::AudioMonitor::default();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into())
                .with_listener(Some(monitor.clone()));
        let mut stream = Box::pin(
            monitor
                .subscribe(crate::operations::proto::ListenDispatchRequest {
                    network: controller.network.clone(),
                    group_id: 1,
                })
                .unwrap(),
        );
        stream.next().await.unwrap().unwrap();
        let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
        controller
            .on_response(&mut fixture.ledger, &mut control, &ccch, request, 12)
            .unwrap();
        let reservation = control.dispatch_reservations()[0];
        let frames = [dimrs_coding::speech::PrioritizedSpeechFrame::idle(); 2];
        let ntu = crate::traffic::speech_ntu(&frames);
        controller.on_speech(reservation, 13, 13, ntu);
        assert!(!stream.next().await.unwrap().unwrap().pcm_s16le.is_empty());
        controller
            .on_end_transmission(&mut fixture.ledger, reservation, 14)
            .unwrap();
        controller.on_speech(reservation, 15, 15, ntu);
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), stream.next())
                .await
                .is_err()
        );
    }

    #[test]
    fn speech_relay_requires_enabled_current_talker_and_stops_on_eot() {
        for enabled in [false, true] {
            let mut fixture = fixture();
            fixture.config.dispatch.forward_speech = enabled;
            let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
            let ccch = scheduler.ccch_queue();
            let mut tx = crate::dispatch::DispatchTx::new(fixture.config.cell.carrier);
            let mut control = ControlPlane::new(&fixture.config).unwrap();
            let mut controller =
                DispatchController::new(&fixture.config, tx.queue(), "owner".into());
            let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
            controller
                .on_response(&mut fixture.ledger, &mut control, &ccch, request, 12)
                .unwrap();
            let reservation = control.dispatch_reservations()[0];
            let mut ntu = [1; dimrs_coding::maps::NTU_RS];
            for index in dimrs_coding::maps::STEAL_CODE_NTU_INDEX {
                ntu[index] = -3;
            }
            let sn = SlotNumber::new(u32::from(reservation.channel.channel.offset)).unwrap();
            controller.on_speech(reservation, 13, 13, ntu);
            assert!(matches!(
                tx.next(sn, 14).unwrap(),
                Some(crate::dispatch::DispatchSlot::Traffic(_))
            ));
            let actual = tx
                .forwarded(sn, 14)
                .unwrap_or_else(crate::dispatch::erased_ntu);
            assert_eq!(
                actual,
                if enabled {
                    ntu
                } else {
                    crate::dispatch::erased_ntu()
                }
            );
            assert_eq!(tx.speech_counts(), if enabled { (1, 1) } else { (0, 0) });
            controller
                .on_end_transmission(&mut fixture.ledger, reservation, 15)
                .unwrap();
            controller.on_speech(reservation, 16, 16, ntu);
            assert!(matches!(
                tx.next(sn.wrapping_add(6), 17).unwrap(),
                Some(crate::dispatch::DispatchSlot::Tcch { .. })
            ));
            assert_eq!(tx.speech_counts(), if enabled { (1, 1) } else { (0, 0) });
        }
    }

    #[test]
    fn a_handset_keeps_the_floor_while_it_talks_and_loses_it_when_it_falls_silent() {
        const TALK_SLOTS: u64 = 60_000 / SLOT_PERIOD_MS;
        let mut fixture = fixture();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let tx = crate::dispatch::DispatchTx::new(fixture.config.cell.carrier);
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller = DispatchController::new(&fixture.config, tx.queue(), "owner".into());
        let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
        controller
            .on_response(&mut fixture.ledger, &mut control, &ccch, request, 12)
            .unwrap();
        let reservation = control.dispatch_reservations()[0];
        let talking = |controller: &DispatchController| {
            controller
                .jobs
                .values()
                .all(|job| matches!(job.phase, Phase::Talking { .. }))
        };
        let ntu = [1; dimrs_coding::maps::NTU_RS];
        for now in 13..13 + TALK_SLOTS {
            controller.on_speech(reservation, now, now, ntu);
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, now)
                .unwrap();
            assert!(talking(&controller), "floor lost at slot {now}");
        }
        let last_speech = 12 + TALK_SLOTS;
        for now in last_speech + 1..last_speech + TALKER_SILENCE_SLOTS {
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, now)
                .unwrap();
            assert!(talking(&controller));
        }
        controller
            .poll(
                &mut fixture.ledger,
                &mut control,
                &ccch,
                last_speech + TALKER_SILENCE_SLOTS,
            )
            .unwrap();
        assert!(
            controller
                .jobs
                .values()
                .all(|job| matches!(job.phase, Phase::HangTime { .. }))
        );
    }

    #[test]
    fn a_keyed_handset_that_sends_only_dtx_slots_loses_the_floor() {
        const GRANTED_AT: u64 = 12;
        let mut fixture = fixture();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let tx = crate::dispatch::DispatchTx::new(fixture.config.cell.carrier);
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller = DispatchController::new(&fixture.config, tx.queue(), "owner".into());
        let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
        controller
            .on_response(
                &mut fixture.ledger,
                &mut control,
                &ccch,
                request,
                GRANTED_AT,
            )
            .unwrap();
        let reservation = control.dispatch_reservations()[0];
        let ntu = [1; dimrs_coding::maps::NTU_RS];
        const TALK_FROM: u64 = GRANTED_AT + TALKER_QUIET_SLOTS / 2;
        const TALK_UNTIL: u64 = GRANTED_AT + TALKER_QUIET_SLOTS;
        const CHANNEL_INTERLEAVE: u64 = 6;
        let mut next_slot = GRANTED_AT + DTX_GAP_SLOTS;
        let mut last_voice = GRANTED_AT;
        let mut ended_at = None;
        for now in GRANTED_AT + 1..GRANTED_AT + 3 * TALKER_QUIET_SLOTS {
            if now == next_slot {
                controller.on_speech(reservation, now, now, ntu);
                next_slot += if (TALK_FROM..TALK_UNTIL).contains(&now) {
                    last_voice = now + CHANNEL_INTERLEAVE;
                    CHANNEL_INTERLEAVE
                } else {
                    DTX_GAP_SLOTS
                };
            }
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, now)
                .unwrap();
            if controller
                .jobs
                .values()
                .all(|job| matches!(job.phase, Phase::HangTime { .. }))
            {
                ended_at = Some(now);
                break;
            }
        }
        assert_eq!(ended_at, Some(last_voice + TALKER_QUIET_SLOTS));
    }

    #[test]
    fn cancelled_and_expired_hang_time_cannot_grant_a_new_floor() {
        for cancelled in [false, true] {
            let mut fixture = fixture();
            let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
            let ccch = scheduler.ccch_queue();
            let mut control = ControlPlane::new(&fixture.config).unwrap();
            let mut controller = DispatchController::new(
                &fixture.config,
                scheduler.dispatch_queue(),
                "owner".into(),
            );
            let call = fixture
                .ledger
                .queue_dispatch(fixture.request("no-floor"))
                .unwrap();
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, 0)
                .unwrap();
            controller
                .on_response(&mut fixture.ledger, &mut control, &ccch, response(1, 1), 12)
                .unwrap();
            let reservation = control.dispatch_reservations()[0];
            controller
                .on_end_transmission(&mut fixture.ledger, reservation, 50)
                .unwrap();
            if cancelled {
                fixture.ledger.cancel_dispatch(call.id).unwrap();
            }
            controller
                .on_floor_request(
                    &mut fixture.ledger,
                    &mut control,
                    &ccch,
                    FloorRequest {
                        reservation,
                        individual_id: 1,
                        modifier: None,
                        received_slot: 62,
                        now: if cancelled { 62 } else { 150 },
                    },
                )
                .unwrap();
            assert_eq!(control.dispatch_reservations(), [reservation]);
            assert_eq!(
                fixture
                    .ledger
                    .dispatch_call(call.id)
                    .unwrap()
                    .current_talker_id,
                Some(2)
            );
        }
    }

    #[test]
    fn hang_time_floor_request_changes_talker_on_the_same_channel_and_rejects_stale_requests() {
        let mut fixture = fixture();
        fixture.config.voice_codec = crate::VoiceCodec::Vselp4200;
        fixture.config.radio.sample_rate_hz = dimrs_phy::SAMPLE_RATE_HZ;
        let mut scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller = DispatchController::new(
            &fixture.config,
            scheduler.dispatch_queue(),
            "floor-owner".into(),
        );
        let original_request = fixture.request("floor-request");
        let original = fixture
            .ledger
            .queue_dispatch(original_request.clone())
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 0)
            .unwrap();
        let mut old = None;
        let mut replacement = None;
        let mut samples = Vec::new();
        let mut old_talker = 0;
        let mut new_talker = 0;
        for elapsed in 0..250 {
            if elapsed == 12 {
                controller
                    .on_response(
                        &mut fixture.ledger,
                        &mut control,
                        &ccch,
                        response(1, 1),
                        elapsed,
                    )
                    .unwrap();
                old = Some(control.dispatch_reservations()[0]);
            }
            if elapsed == 50 {
                controller
                    .on_end_transmission(&mut fixture.ledger, old.unwrap(), elapsed)
                    .unwrap();
            }
            if elapsed == 62 {
                for (individual_id, modifier, received_slot) in
                    [(2, None, 62), (1, Some(1), 62), (1, None, 44)]
                {
                    controller
                        .on_floor_request(
                            &mut fixture.ledger,
                            &mut control,
                            &ccch,
                            FloorRequest {
                                reservation: old.unwrap(),
                                individual_id,
                                modifier,
                                received_slot,
                                now: elapsed,
                            },
                        )
                        .unwrap();
                    assert_eq!(control.dispatch_reservations(), [old.unwrap()]);
                }
                controller
                    .on_floor_request(
                        &mut fixture.ledger,
                        &mut control,
                        &ccch,
                        FloorRequest {
                            reservation: old.unwrap(),
                            individual_id: 1,
                            modifier: None,
                            received_slot: 62,
                            now: elapsed,
                        },
                    )
                    .unwrap();
                let next = control.dispatch_reservations()[0];
                assert_eq!(next.channel, old.unwrap().channel);
                assert_eq!(next.talker_id, 1);
                assert_ne!(next, old.unwrap());
                assert_eq!(next.expires_at_slot, 229);
                replacement = Some(next);
                let record = fixture.ledger.dispatch_call(original.id).unwrap();
                assert_eq!(record.current_talker_id, Some(1));
                assert_eq!(record.talker_id, 2);
                assert_eq!(
                    fixture
                        .ledger
                        .queue_dispatch(original_request.clone())
                        .unwrap(),
                    record
                );
            }
            if elapsed == 68 {
                controller
                    .on_floor_request(
                        &mut fixture.ledger,
                        &mut control,
                        &ccch,
                        FloorRequest {
                            reservation: old.unwrap(),
                            individual_id: 1,
                            modifier: None,
                            received_slot: 62,
                            now: elapsed,
                        },
                    )
                    .unwrap();
                controller
                    .on_end_transmission(&mut fixture.ledger, old.unwrap(), elapsed)
                    .unwrap();
                assert_eq!(control.dispatch_reservations(), [replacement.unwrap()]);
                assert_eq!(
                    controller.traffic_until_slot(replacement.unwrap()),
                    Some(129)
                );
            }
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, elapsed)
                .unwrap();
            let slot = scheduler
                .next_slot(SlotNumber::new(elapsed as u32).unwrap(), 0)
                .unwrap();
            if let SdbPayload::TchMultiUser(descriptor) = slot.descriptor.payload {
                match descriptor.talker_id {
                    2 => {
                        assert!((12..50).contains(&elapsed));
                        old_talker += 1;
                    }
                    1 => {
                        assert!((62..129).contains(&elapsed));
                        new_talker += 1;
                    }
                    0 => assert!((50..62).contains(&elapsed) || (129..229).contains(&elapsed)),
                    other => panic!("unexpected talker {other}"),
                }
            }
            samples.extend_from_slice(slot.samples);
        }
        samples.extend_from_slice(scheduler.flush());
        assert_eq!((old_talker, new_talker), (6, 12));
        assert!(control.dispatch_reservations().is_empty());
        assert_eq!(
            fixture.ledger.dispatch_call(original.id).unwrap().state,
            DispatchState::Ended as i32
        );
        let output = BatchReceiver::new(BatchConfig {
            front_end: dimrs_phy::FrontEndConfig {
                prep: PrepConfig {
                    center: CenterMode::Fixed { offset_hz: 0.0 },
                    symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .run(&samples, dimrs_phy::SAMPLE_RATE_HZ)
        .unwrap();
        let talkers: std::collections::BTreeSet<_> = output
            .record
            .events
            .iter()
            .filter_map(|event| {
                if let dimrs_rx::layer2::Layer2EventKind::Ccch(message) = &event.kind
                    && let Ok(CcchMessage::GroupCallGrant(grant)) = &message.message
                {
                    Some(grant.individual_id_fragment)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(talkers, [1, 2].into_iter().collect());
    }

    #[test]
    fn an_eot_inside_the_proceeding_window_ends_the_proceeding_repeats() {
        let mut fixture = fixture();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into());
        let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
        controller
            .on_response(&mut fixture.ledger, &mut control, &ccch, request, 12)
            .unwrap();
        assert!(
            controller
                .jobs
                .values()
                .all(|job| job.proceeding_until_slot > 14)
        );
        let reservation = control.dispatch_reservations()[0];
        controller
            .on_end_transmission(&mut fixture.ledger, reservation, 14)
            .unwrap();
        assert!(
            controller
                .jobs
                .values()
                .all(|job| job.proceeding_until_slot <= 14)
        );
    }

    #[test]
    fn handset_eot_starts_hang_time_once_and_stale_eot_cannot_stop_a_reused_channel() {
        let mut fixture = fixture();
        fixture.config.radio.sample_rate_hz = dimrs_phy::SAMPLE_RATE_HZ;
        let mut scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into());
        let request = RachMessage::GroupCallRequest {
            individual_id: fixture.member.individual_id,
            group_id: 1,
            service_area_id: 0,
            modifier: 0,
        };
        let mut reservation = None;
        let mut talking = 0;
        let mut idle = 0;
        let mut tcch = 0;
        for elapsed in 0..200 {
            if elapsed == 12 {
                controller
                    .on_response(&mut fixture.ledger, &mut control, &ccch, request, elapsed)
                    .unwrap();
                reservation = Some(control.dispatch_reservations()[0]);
            }
            if elapsed == 50 || elapsed == 55 {
                controller
                    .on_end_transmission(&mut fixture.ledger, reservation.unwrap(), elapsed)
                    .unwrap();
                assert!(controller.jobs.values().all(|job| matches!(
                    job.phase,
                    Phase::HangTime {
                        deadline_slot: 150,
                        ..
                    }
                )));
            }
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, elapsed)
                .unwrap();
            let slot = scheduler
                .next_slot(SlotNumber::new(elapsed as u32).unwrap(), 0)
                .unwrap();
            match slot.descriptor.payload {
                SdbPayload::TchMultiUser(descriptor) if elapsed < 50 => {
                    assert_eq!(descriptor.talker_id, 1);
                    talking += 1;
                }
                SdbPayload::TchMultiUser(descriptor) => {
                    assert_eq!(descriptor.talker_id, 0);
                    assert!(elapsed < 150);
                    idle += 1;
                }
                _ if slot.kind == SlotKind::Tcch => {
                    assert!((50..150).contains(&elapsed));
                    tcch += 1;
                }
                _ => {}
            }
        }
        assert_eq!((talking, idle, tcch), (12, 0, 34));
        assert!(control.dispatch_reservations().is_empty());
        let ended = fixture.ledger.dispatch_calls().unwrap();
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].state, DispatchState::Ended as i32);
        assert_eq!(ended[0].detail, "Talkgroup hang time expired");
        controller
            .on_response(&mut fixture.ledger, &mut control, &ccch, request, 200)
            .unwrap();
        let reused = control.dispatch_reservations()[0];
        assert_ne!(reused, reservation.unwrap());
        assert_eq!(reused.channel, reservation.unwrap().channel);
        controller
            .on_end_transmission(&mut fixture.ledger, reservation.unwrap(), 205)
            .unwrap();
        assert!(controller.jobs.values().all(
            |job| matches!(job.phase, Phase::Talking { reservation, .. } if reservation == reused)
        ));
    }

    #[test]
    fn capture_only_can_grant_a_six_to_one_handset_channel() {
        for (capture_only, voice_codec) in [
            (false, crate::VoiceCodec::Vselp8000),
            (true, crate::VoiceCodec::Vselp8000),
            (false, crate::VoiceCodec::Vselp4200),
        ] {
            let mut fixture = fixture();
            fixture.config.voice_codec = voice_codec;
            fixture.config.dispatch.capture_only = capture_only;
            let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
            let mut control = ControlPlane::new(&fixture.config).unwrap();
            let mut controller = DispatchController::new(
                &fixture.config,
                scheduler.dispatch_queue(),
                "capture".into(),
            );
            let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
            controller
                .on_response(
                    &mut fixture.ledger,
                    &mut control,
                    &scheduler.ccch_queue(),
                    request,
                    12,
                )
                .unwrap();
            let jobs = fixture.ledger.dispatch_calls().unwrap();
            assert_eq!(jobs.len(), 1);
            assert_eq!(jobs[0].state, DispatchState::Granted as i32);
            assert_eq!(
                control.dispatch_reservations()[0]
                    .channel
                    .channel
                    .interleave,
                voice_codec.interleave()
            );
        }
    }

    #[test]
    fn full_ccch_delays_dispatch_signaling_without_stopping_the_cell() {
        let mut fixture = fixture();
        let mut scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller = DispatchController::new(
            &fixture.config,
            scheduler.dispatch_queue(),
            "mobile-owner".into(),
        );
        while ccch.push(CcchUnit::null()) {}
        let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
        controller
            .on_response(&mut fixture.ledger, &mut control, &ccch, request, 0)
            .unwrap();
        for now in 0..3 {
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, now)
                .unwrap();
        }
        let mut proceeding = false;
        for sn in 0..200 {
            let slot = scheduler
                .next_slot(SlotNumber::new(sn).unwrap(), 0)
                .unwrap();
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, u64::from(sn) + 3)
                .unwrap();
            proceeding |= slot.units.iter().any(|unit| {
                matches!(
                    CcchMessage::parse(unit),
                    Ok(CcchMessage::GroupCallAccept(_))
                )
            });
        }
        assert!(proceeding);
    }

    #[test]
    fn handset_originated_grant_carries_the_member_identity_and_expires_on_the_wire() {
        let mut fixture = fixture();
        fixture.config.radio.sample_rate_hz = dimrs_phy::SAMPLE_RATE_HZ;
        let mut scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller = DispatchController::new(
            &fixture.config,
            scheduler.dispatch_queue(),
            "mobile-owner".into(),
        );
        const SILENT_FROM: u64 = 12 + TALKER_SILENCE_SLOTS;
        let request = RachMessage::parse(&[7, 0x10, 0, 0, 1, 0, 0, 1, 0, 0, 0]).unwrap();
        assert_eq!(fixture.member.individual_id, 1);
        let mut samples = Vec::new();
        let mut talker_slots = 0;
        let mut idle_slots = 0;
        for elapsed in 0..850 {
            if elapsed == 12 || elapsed == 15 {
                controller
                    .on_response(&mut fixture.ledger, &mut control, &ccch, request, elapsed)
                    .unwrap();
                let jobs = fixture.ledger.dispatch_calls().unwrap();
                assert_eq!(jobs.len(), 1);
                assert_eq!(jobs[0].state, DispatchState::Granted as i32);
                assert_eq!(jobs[0].talker_id, 1);
                assert_eq!(jobs[0].responding_individual_id, Some(1));
                assert_eq!(control.dispatch_reservations().len(), 1);
                assert_eq!(
                    control.dispatch_reservations()[0].expires_at_slot,
                    crate::control::OPEN_ENDED_SLOT
                );
                assert_eq!(
                    control.dispatch_reservations()[0]
                        .channel
                        .channel
                        .interleave,
                    crate::traffic::VSELP_8000_INTERLEAVE_SLOTS as u8
                );
            }
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, elapsed)
                .unwrap();
            let slot = scheduler
                .next_slot(SlotNumber::new(elapsed as u32).unwrap(), 0)
                .unwrap();
            if let SdbPayload::TchMultiUser(descriptor) = slot.descriptor.payload {
                if elapsed < SILENT_FROM {
                    assert_eq!(descriptor.talker_id, 1);
                    talker_slots += 1;
                } else {
                    assert_eq!(descriptor.talker_id, 0);
                    idle_slots += 1;
                }
                assert!((12..SILENT_FROM + HANG_TIME_SLOTS).contains(&elapsed));
            }
            samples.extend_from_slice(slot.samples);
        }
        samples.extend_from_slice(scheduler.flush());
        assert!(control.dispatch_reservations().is_empty());
        let calls = fixture.ledger.dispatch_calls().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].state, DispatchState::Ended as i32);
        assert_eq!((talker_slots, idle_slots), (111, 0));
        let output = BatchReceiver::new(BatchConfig {
            front_end: dimrs_phy::FrontEndConfig {
                prep: PrepConfig {
                    center: CenterMode::Fixed { offset_hz: 0.0 },
                    symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .run(&samples, dimrs_phy::SAMPLE_RATE_HZ)
        .unwrap();
        let mut proceeding_slots = Vec::new();
        let mut first_grant_slot = None;
        let mut completed = false;
        for event in &output.record.events {
            if let dimrs_rx::layer2::Layer2EventKind::Ccch(message) = &event.kind {
                match &message.message {
                    Ok(CcchMessage::GroupCallAccept(accept)) => {
                        assert_eq!((accept.individual_id, accept.group_id), (1, 1));
                        assert!(first_grant_slot.is_none(), "Proceeding after a Grant");
                        proceeding_slots.push(event.slot);
                    }
                    Ok(CcchMessage::GroupCallGrant(grant)) => {
                        assert_eq!((grant.individual_id_fragment, grant.group_id), (1, 1));
                        first_grant_slot.get_or_insert(event.slot);
                    }
                    Ok(CcchMessage::GroupCallComplete(complete)) => {
                        assert_eq!(
                            (complete.individual_id, complete.group_id),
                            (0, 1),
                            "a normal end does not reject the talker"
                        );
                        completed = true;
                    }
                    Ok(CcchMessage::GroupCallIncomingRequest(_)) => {
                        panic!("initiating member does not require paging")
                    }
                    _ => {}
                }
            }
        }
        assert!(proceeding_slots.len() >= 2, "{proceeding_slots:?}");
        assert!(first_grant_slot.is_some_and(|grant| grant > proceeding_slots[0]));
        assert!(completed);
    }

    #[test]
    fn mobile_requests_cannot_displace_occupied_groups_or_exhausted_channels() {
        for occupied_group in [1, 10] {
            let mut fixture = fixture();
            let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
            let ccch = scheduler.ccch_queue();
            let mut control = ControlPlane::new(&fixture.config).unwrap();
            let count = if occupied_group == 1 {
                1
            } else {
                crate::control::voice_channel_pool(
                    fixture.config.voice_codec,
                    &fixture.config.pcch_schedule(),
                )
                .len()
            };
            let existing: Vec<_> = (0..count)
                .map(|index| {
                    control
                        .reserve_dispatch(occupied_group + index as u32, 2, 0)
                        .unwrap()
                })
                .collect();
            let mut controller = DispatchController::new(
                &fixture.config,
                scheduler.dispatch_queue(),
                "owner".into(),
            );
            let request = RachMessage::GroupCallRequest {
                individual_id: fixture.member.individual_id,
                group_id: 1,
                service_area_id: 0,
                modifier: 0,
            };
            controller
                .on_response(&mut fixture.ledger, &mut control, &ccch, request, 12)
                .unwrap();
            controller
                .on_response(&mut fixture.ledger, &mut control, &ccch, request, 12)
                .unwrap();
            assert_eq!(control.dispatch_reservations(), existing);
            let calls = fixture.ledger.dispatch_calls().unwrap();
            if occupied_group == 1 {
                assert!(calls.is_empty());
                assert!(
                    !ccch.is_empty(),
                    "a busy group rejects the request with a Complete"
                );
            } else {
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0].state, DispatchState::Failed as i32);
            }
        }
    }

    #[test]
    fn unregistered_and_unsupported_mobile_requests_do_not_allocate_traffic() {
        let mut fixture = fixture();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into());
        for (individual_id, group_id, modifier) in [(2, 1, 0), (1, 4, 0), (1, 1, 1)] {
            controller
                .on_response(
                    &mut fixture.ledger,
                    &mut control,
                    &ccch,
                    RachMessage::GroupCallRequest {
                        individual_id,
                        group_id,
                        modifier,
                        service_area_id: 0,
                    },
                    12,
                )
                .unwrap();
        }
        assert!(fixture.ledger.dispatch_calls().unwrap().is_empty());
        assert!(control.dispatch_reservations().is_empty());
        assert!(ccch.is_empty());
    }

    #[test]
    fn matching_member_response_grants_the_group_on_the_production_waveform_and_expires_without_rx_polling()
     {
        let mut fixture = fixture();
        fixture.config.voice_codec = crate::VoiceCodec::Vselp4200;
        fixture.config.radio.sample_rate_hz = dimrs_phy::SAMPLE_RATE_HZ;
        let mut scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into());
        let queued = fixture
            .ledger
            .queue_dispatch(fixture.request("waveform"))
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 0)
            .unwrap();
        controller
            .on_response(
                &mut fixture.ledger,
                &mut control,
                &ccch,
                response(crate::control::MAX_DISPATCH_ID, 1),
                1,
            )
            .unwrap();
        controller
            .on_response(
                &mut fixture.ledger,
                &mut control,
                &ccch,
                response(fixture.member.individual_id, 2),
                1,
            )
            .unwrap();
        assert!(control.dispatch_reservations().is_empty());
        assert_eq!(
            fixture.ledger.dispatch_call(queued.id).unwrap().state,
            DispatchState::Paging as i32
        );
        let mut samples = Vec::new();
        let mut traffic_slots = 0;
        for elapsed in 0..300 {
            if elapsed == 12 {
                controller
                    .on_response(
                        &mut fixture.ledger,
                        &mut control,
                        &ccch,
                        response(fixture.member.individual_id, 1),
                        elapsed,
                    )
                    .unwrap();
                assert_eq!(control.dispatch_reservations()[0].expires_at_slot, 179);
                controller
                    .on_response(
                        &mut fixture.ledger,
                        &mut control,
                        &ccch,
                        response(fixture.member.individual_id, 1),
                        elapsed + 1,
                    )
                    .unwrap();
                assert_eq!(control.dispatch_reservations().len(), 1);
            }
            if elapsed == 90 || elapsed == 200 {
                controller
                    .poll(&mut fixture.ledger, &mut control, &ccch, elapsed)
                    .unwrap();
            }
            let slot = scheduler
                .next_slot(SlotNumber::new(elapsed as u32).unwrap(), 0)
                .unwrap();
            if slot.kind == SlotKind::Tch {
                assert!((12..79).contains(&elapsed));
                let SdbPayload::TchMultiUser(descriptor) = slot.descriptor.payload else {
                    panic!("dispatch traffic descriptor expected");
                };
                assert_eq!(descriptor.talker_id, 2);
                traffic_slots += 1;
            }
            if slot.kind == SlotKind::Tcch {
                assert!((79..179).contains(&elapsed));
            }
            samples.extend_from_slice(slot.samples);
        }
        samples.extend_from_slice(scheduler.flush());
        assert_eq!(traffic_slots, 11);
        assert!(control.dispatch_reservations().is_empty());
        let ended = fixture.ledger.dispatch_call(queued.id).unwrap();
        assert_eq!(ended.state, DispatchState::Ended as i32);
        assert_eq!(
            ended.responding_individual_id,
            Some(fixture.member.individual_id)
        );
        let output = BatchReceiver::new(BatchConfig {
            front_end: dimrs_phy::FrontEndConfig {
                prep: PrepConfig {
                    center: CenterMode::Fixed { offset_hz: 0.0 },
                    symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .run(&samples, dimrs_phy::SAMPLE_RATE_HZ)
        .unwrap();
        let mut paged = false;
        let mut granted = false;
        let mut completed = false;
        let mut recovered_traffic = 0;
        for slot in &output.record.slots {
            if matches!(
                slot.sdb_fields.map(|sdb| sdb.payload),
                Some(SdbPayload::TchMultiUser(_))
            ) {
                recovered_traffic += 1;
            }
        }
        for event in &output.record.events {
            if let dimrs_rx::layer2::Layer2EventKind::Ccch(message) = &event.kind {
                match &message.message {
                    Ok(CcchMessage::GroupCallIncomingRequest(page)) => {
                        paged |= page.group_id_1 == 1
                    }
                    Ok(CcchMessage::GroupCallGrant(grant)) => {
                        granted |= grant.group_id == 1
                            && Some(u32::from(grant.channel_assignment.channel_identifier))
                                == ended.channel_identifier
                    }
                    Ok(CcchMessage::GroupCallComplete(complete)) => {
                        completed |= complete.group_id == 1
                    }
                    _ => {}
                }
            }
        }
        assert!(paged && granted && completed);
        let mut expected_tcch = fixture.config.tcch_system_information().unwrap();
        let length = expected_tcch.encode().unwrap().len();
        let padded_length =
            length.next_multiple_of(dimrs_l2::segment_assembler::SEGMENT_PAYLOAD_OCTETS);
        expected_tcch
            .trailing
            .resize(expected_tcch.trailing.len() + padded_length - length, 0);
        assert!(output.record.events.iter().any(|event| {
            matches!(&event.kind, dimrs_rx::layer2::Layer2EventKind::Broadcast(message)
                if message.channel == dimrs_rx::layer2::BroadcastChannel::Tcch
                    && message.message == Ok(dimrs_l3::BroadcastMessage::TcchSystemInformation(expected_tcch.clone())))
        }));
        assert_eq!(recovered_traffic, traffic_slots);
    }

    #[test]
    fn occupied_groups_and_channels_do_not_displace_existing_dispatch_calls() {
        for first_group in [1, 10] {
            let mut fixture = fixture();
            let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
            let ccch = scheduler.ccch_queue();
            let mut control = ControlPlane::new(&fixture.config).unwrap();
            let count = if first_group == 1 {
                1
            } else {
                crate::control::voice_channel_pool(
                    fixture.config.voice_codec,
                    &fixture.config.pcch_schedule(),
                )
                .len()
            };
            let reservations: Vec<_> = (0..count)
                .map(|index| {
                    control
                        .reserve_dispatch(first_group + index as u32, 100, 0)
                        .unwrap()
                })
                .collect();
            let mut controller = DispatchController::new(
                &fixture.config,
                scheduler.dispatch_queue(),
                "owner".into(),
            );
            let queued = fixture
                .ledger
                .queue_dispatch(fixture.request("occupied"))
                .unwrap();
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, 0)
                .unwrap();
            if first_group == 1 {
                assert!(ccch.is_empty());
            } else {
                controller
                    .on_response(
                        &mut fixture.ledger,
                        &mut control,
                        &ccch,
                        response(fixture.member.individual_id, 1),
                        1,
                    )
                    .unwrap();
            }
            assert_eq!(
                fixture.ledger.dispatch_call(queued.id).unwrap().state,
                DispatchState::Failed as i32
            );
            assert_eq!(control.dispatch_reservations(), reservations);
        }
    }

    #[test]
    fn cancellation_after_the_transmitter_lease_expired_does_not_restart_hang_time() {
        let mut fixture = fixture();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into());
        let queued = fixture
            .ledger
            .queue_dispatch(fixture.request("late-cancel"))
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 0)
            .unwrap();
        controller
            .on_response(
                &mut fixture.ledger,
                &mut control,
                &ccch,
                response(fixture.member.individual_id, 1),
                1,
            )
            .unwrap();
        fixture.ledger.cancel_dispatch(queued.id).unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 1000)
            .unwrap();
        assert!(control.dispatch_reservations().is_empty());
        assert!(controller.jobs.is_empty());
        assert_eq!(
            fixture.ledger.dispatch_call(queued.id).unwrap().detail,
            Outcome::Cancelled.detail()
        );
    }

    #[test]
    fn cancellation_no_response_and_stop_release_jobs_and_channels() {
        for outcome in [
            Outcome::Cancelled,
            Outcome::NoResponse,
            Outcome::CellStopped,
        ] {
            let mut fixture = fixture();
            let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
            let ccch = scheduler.ccch_queue();
            let mut control = ControlPlane::new(&fixture.config).unwrap();
            let mut controller = DispatchController::new(
                &fixture.config,
                scheduler.dispatch_queue(),
                "owner".into(),
            );
            let queued = fixture
                .ledger
                .queue_dispatch(fixture.request("cleanup"))
                .unwrap();
            controller
                .poll(&mut fixture.ledger, &mut control, &ccch, 0)
                .unwrap();
            match outcome {
                Outcome::NoResponse => controller
                    .poll(&mut fixture.ledger, &mut control, &ccch, PAGE_TIMEOUT_SLOTS)
                    .unwrap(),
                Outcome::Cancelled | Outcome::CellStopped => {
                    controller
                        .on_response(
                            &mut fixture.ledger,
                            &mut control,
                            &ccch,
                            response(fixture.member.individual_id, 1),
                            1,
                        )
                        .unwrap();
                    assert_eq!(control.dispatch_reservations().len(), 1);
                    if matches!(outcome, Outcome::Cancelled) {
                        fixture.ledger.cancel_dispatch(queued.id).unwrap();
                        controller
                            .poll(&mut fixture.ledger, &mut control, &ccch, 2)
                            .unwrap();
                        assert_eq!(control.dispatch_reservations().len(), 1);
                        controller
                            .poll(&mut fixture.ledger, &mut control, &ccch, 50)
                            .unwrap();
                        controller
                            .poll(
                                &mut fixture.ledger,
                                &mut control,
                                &ccch,
                                2 + HANG_TIME_SLOTS,
                            )
                            .unwrap();
                    } else {
                        controller
                            .stop(&mut fixture.ledger, &mut control, &ccch)
                            .unwrap();
                    }
                }
                _ => unreachable!(),
            }
            assert!(control.dispatch_reservations().is_empty());
            assert!(controller.jobs.is_empty());
            let record = fixture.ledger.dispatch_call(queued.id).unwrap();
            assert_eq!(record.state, outcome.state() as i32);
            assert_eq!(record.detail, outcome.detail());
        }
    }
}
