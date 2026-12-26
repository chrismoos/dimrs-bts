//! GSM 04.08 §5.2.1–§5.2.2 call setup and clearing on assigned SAPI-0 links.

mod sip;

use std::collections::BTreeMap;

use dimrs_l2::CcchUnit;
use dimrs_l3::call_control::{
    CallControl, CallControlIe, CallControlKind, GsmSignalMeaning, NetworkCallMessage,
};
use dimrs_l3::dcch::{Setup, SetupIe};
use dimrs_l3::{DcchL3Body, DcchL3Message};

use crate::BtsError;
use crate::control::Assignment;
use crate::downlink::CcchQueue;
use crate::operations::ledger::Ledger;
use crate::operations::proto::{CallRecord, CallState};

const MAX_CALLS: usize = 8;
const MAX_ASSIGNMENT_ATTEMPTS: u8 = 2;
const NO_DEADLINE: u64 = u64::MAX;
const LEASE_RENEW_SLOTS: u64 = 666;
const CAUSE_USER_BUSY: u8 = 17;
const CAUSE_INVALID_NUMBER: u8 = 28;
const PAGE_INTERVAL_SLOTS: u64 = 133;
const MAX_PAGES: u8 = 6;
const TMSI_PAGE_ATTEMPTS: u8 = 1;
const RING_TIMEOUT_SLOTS: u64 = 1000;
const CLEAR_TIMEOUT_SLOTS: u64 = 133;
const TRANSACTION_ID: u8 = 0;
const HANDSET_TRANSACTION_ID: u8 = 8;
const TRANSACTION_DIRECTION_FLAG: u8 = 8;
const CAUSE_RESOURCE_UNAVAILABLE: u8 = 47;
const CAUSE_NORMAL_CLEARING: u8 = 16;
const CAUSE_NO_ANSWER: u8 = 19;
const CAUSE_SERVICE_UNAVAILABLE: u8 = 63;
const ALERTING_SIGNAL: u8 = 0x40;
const IE_BEARER_CAPABILITY: u8 = 0x04;
const NETWORK_SPEECH_BEARER_OCTET: u8 = 0;
const CONNECT_ACK_TIMEOUT_SLOTS: u64 = 200;
const TEST_RINGBACK_MS: u64 = 2000;
const TEST_RINGBACK_SLOTS: u64 = TEST_RINGBACK_MS.div_ceil(crate::config::SLOT_PERIOD_MS);

fn alerting_message(ti: u8, signal: Option<GsmSignalMeaning>) -> Result<Vec<u8>, BtsError> {
    Ok(CallControl {
        kind: CallControlKind::Alerting,
        ies: signal
            .into_iter()
            .map(|meaning| CallControlIe::Signal {
                value: meaning as u8,
            })
            .collect(),
    }
    .encode(ti, false)?)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SpeechCapture {
    Disabled,
    AwaitingTransfer,
    Ready,
    AwaitingConnectAck,
    Active,
}

struct Job {
    record: CallRecord,
    assignment: Option<Assignment>,
    next_page: u64,
    pages: u8,
    deadline: u64,
    transfer_requested: bool,
    failed_assignments: u8,
    mobile_ti: u8,
    speech_capture: SpeechCapture,
    playback: Option<crate::test_audio::Playback>,
    playback_answer_at: Option<u64>,
}

pub(crate) struct CallUpdate {
    pub assignment: Assignment,
    pub messages: Vec<Vec<u8>>,
    pub finished: bool,
    pub request_transfer: bool,
}

struct PeerCall {
    destination: i64,
    alerted: bool,
}

pub(crate) struct CallController {
    peers: BTreeMap<i64, PeerCall>,
    sip: Option<crate::sip::Gateway>,
    sip_calls: BTreeMap<i64, sip::SipCall>,
    run: String,
    network: String,
    jobs: BTreeMap<i64, Job>,
    speech_capture_slots: u64,
    test_audio: Option<std::sync::Arc<crate::test_audio::AudioSource>>,
    test_audio_mode: crate::test_audio::PlaybackMode,
}

impl CallController {
    pub fn awaiting_transfer(&self, assignment: Assignment) -> bool {
        self.jobs.values().any(|job| {
            job.assignment == Some(assignment)
                && job.transfer_requested
                && matches!(
                    CallState::try_from(job.record.state),
                    Ok(CallState::Setup
                        | CallState::Ringing
                        | CallState::Connected
                        | CallState::Capturing)
                )
        })
    }

    pub fn transferred(&mut self, source: Assignment, target: Assignment) {
        for job in self
            .jobs
            .values_mut()
            .filter(|job| job.assignment == Some(source))
        {
            job.assignment = Some(target);
            if job.speech_capture == SpeechCapture::AwaitingTransfer {
                job.speech_capture = SpeechCapture::Ready;
            }
        }
    }

    /// STD-32 §4.4.2.3 returns the mobile to its old channel after an Assignment Failure. Returns
    /// whether the call stays there to try another traffic channel.
    pub fn assignment_failed(
        &mut self,
        ledger: &mut Ledger,
        assignment: Assignment,
        cause: u8,
    ) -> Result<bool, BtsError> {
        let ids = self
            .jobs
            .iter()
            .filter(|(_, job)| job.assignment == Some(assignment))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        let mut retry = false;
        for id in ids {
            let job = self.jobs.get_mut(&id).expect("selected call job exists");
            job.failed_assignments += 1;
            if job.failed_assignments < MAX_ASSIGNMENT_ATTEMPTS {
                let state = CallState::try_from(job.record.state).unwrap_or(CallState::Setup);
                ledger.call_status(
                    id,
                    &self.run,
                    state,
                    &format!(
                        "Handset assignment failure: RF cause {cause:#04X}. Retrying on another channel"
                    ),
                )?;
                retry = true;
            } else {
                ledger.call_status(
                    id,
                    &self.run,
                    CallState::Failed,
                    &format!("Handset assignment failure: RF cause {cause:#04X}"),
                )?;
                self.jobs.remove(&id);
            }
        }
        Ok(retry)
    }
    pub fn new(run: String, network: String, speech_capture_seconds: u16) -> Self {
        Self {
            run,
            network,
            jobs: BTreeMap::new(),
            peers: BTreeMap::new(),
            sip: None,
            sip_calls: BTreeMap::new(),
            test_audio: None,
            test_audio_mode: crate::test_audio::PlaybackMode::Once,
            speech_capture_slots: (u64::from(speech_capture_seconds)
                * crate::config::SLOTS_PER_SECOND_NUMERATOR)
                .div_ceil(crate::config::SLOT_PERIOD_MS),
        }
    }

    pub fn with_test_audio(
        mut self,
        source: Option<std::sync::Arc<crate::test_audio::AudioSource>>,
        mode: crate::test_audio::PlaybackMode,
    ) -> Self {
        self.test_audio = source;
        self.test_audio_mode = mode;
        self
    }

    pub fn poll_audio(
        &mut self,
        queue: &crate::traffic::SpeechQueue,
        now: u64,
    ) -> Result<(), BtsError> {
        for (&id, job) in &mut self.jobs {
            if let Some(call) = self.sip_calls.get(&id)
                && call.permits_downlink(job.record.state)
                && let Some(assignment) = job.assignment
                && assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser
            {
                while let Some(frames) = call.audio.downlink.pop() {
                    queue.push_unit(assignment, now, &frames);
                }
            }
            if job.record.state == CallState::Connected as i32
                && let (Some(playback), Some(assignment)) = (&mut job.playback, job.assignment)
            {
                playback.poll(queue, assignment, now)?;
            }
        }
        Ok(())
    }

    fn peer_id(&self, id: i64) -> Option<i64> {
        self.peers
            .get(&id)
            .map(|peer| peer.destination)
            .or_else(|| {
                self.peers
                    .iter()
                    .find_map(|(origin, peer)| (peer.destination == id).then_some(*origin))
            })
    }

    pub fn speech_peer(&self, assignment: Assignment) -> Option<Assignment> {
        let (&id, source) = self
            .jobs
            .iter()
            .find(|(_, job)| job.assignment == Some(assignment))?;
        if source.record.state != CallState::Connected as i32
            || assignment.channel_type != dimrs_l3::ie::ChannelType::TchSingleUser
        {
            return None;
        }
        let destination = self.jobs.get(&self.peer_id(id)?)?;
        destination.assignment.filter(|target| {
            destination.record.state == CallState::Connected as i32
                && target.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser
        })
    }

    pub fn bind(
        &mut self,
        ledger: &mut Ledger,
        assignment: Assignment,
        imsi: &str,
        now: u64,
    ) -> Result<Option<Vec<u8>>, BtsError> {
        let Some(job) = self
            .jobs
            .values_mut()
            .find(|job| job.record.recipient_imsi == imsi && job.assignment.is_none())
        else {
            return Ok(None);
        };
        let mut ies = vec![
            SetupIe::Other {
                iei: IE_BEARER_CAPABILITY,
                octets: vec![NETWORK_SPEECH_BEARER_OCTET],
            },
            SetupIe::Signal {
                value: ALERTING_SIGNAL,
            },
        ];
        if !job.record.caller_number.is_empty() {
            const UNKNOWN_NUMBER_TYPE_PLAN: u8 = 0x00;
            const INTERNATIONAL_ISDN_NUMBER: u8 = 0x11;
            const NETWORK_PROVIDED_NUMBER: u8 = 0x83;
            let (digits, type_plan) =
                if let Some(digits) = job.record.caller_number.strip_prefix('+') {
                    (
                        digits.to_owned(),
                        vec![INTERNATIONAL_ISDN_NUMBER, NETWORK_PROVIDED_NUMBER],
                    )
                } else {
                    (
                        job.record.caller_number.clone(),
                        vec![UNKNOWN_NUMBER_TYPE_PLAN, NETWORK_PROVIDED_NUMBER],
                    )
                };
            ies.push(SetupIe::calling_party(digits, type_plan)?);
        }
        let setup = Setup { ies }.encode(TRANSACTION_ID)?;
        ledger.call_status(
            job.record.id,
            &self.run,
            CallState::Setup,
            "Sending incoming call setup",
        )?;
        job.record.state = CallState::Setup as i32;
        ledger.link_record_assignment(
            crate::operations::proto::RecordKind::Call,
            job.record.id,
            &self.run,
            &assignment,
        )?;
        job.assignment = Some(assignment);
        job.deadline = now + RING_TIMEOUT_SLOTS;
        log::info!(
            "Call setup: id={} imsi={} channel={}",
            job.record.id,
            imsi,
            assignment.channel.channel_identifier
        );
        Ok(Some(setup))
    }
    pub fn receive_session(
        &mut self,
        ledger: &mut Ledger,
        assignment: Assignment,
        originator_imsi: Option<&str>,
        raw: &[u8],
        now: u64,
    ) -> Result<Option<CallUpdate>, BtsError> {
        if let Some(imsi) = originator_imsi {
            let parsed = DcchL3Message::parse(raw)?;
            if let DcchL3Body::Setup(setup) = parsed.body {
                if parsed.ti & TRANSACTION_DIRECTION_FLAG != 0 {
                    return Ok(None);
                }
                if let Some(job) = self
                    .jobs
                    .values()
                    .find(|job| job.assignment == Some(assignment))
                    && job.mobile_ti == parsed.ti
                {
                    return Ok(None);
                }
                let busy_channel = self
                    .jobs
                    .values()
                    .any(|job| job.assignment == Some(assignment));
                if self.jobs.len() >= MAX_CALLS
                    || busy_channel
                    || self
                        .jobs
                        .values()
                        .any(|job| job.record.recipient_imsi == imsi)
                {
                    return Ok(Some(CallUpdate {
                        assignment,
                        messages: vec![
                            NetworkCallMessage::ReleaseComplete {
                                cause: Some(CAUSE_RESOURCE_UNAVAILABLE),
                            }
                            .encode(parsed.ti ^ TRANSACTION_DIRECTION_FLAG)?,
                        ],
                        finished: !busy_channel,
                        request_transfer: false,
                    }));
                }
                let request_id = format!(
                    "mo/{}/{}/{}/{}",
                    self.run,
                    assignment.assigned_at_slot,
                    assignment.channel.channel_identifier,
                    parsed.ti
                );
                let Some(number) = setup.called().filter(|number| !number.is_empty()) else {
                    log::warn!(
                        "Rejecting MO SETUP without a decoded called number: imsi={imsi} setup={setup:?}"
                    );
                    return Ok(Some(CallUpdate {
                        assignment,
                        messages: vec![
                            NetworkCallMessage::ReleaseComplete {
                                cause: Some(CAUSE_INVALID_NUMBER),
                            }
                            .encode(parsed.ti ^ TRANSACTION_DIRECTION_FLAG)?,
                        ],
                        finished: true,
                        request_transfer: false,
                    }));
                };
                let mut record =
                    ledger.originate_call(imsi, number, &self.network, &self.run, &request_id)?;
                log::info!(
                    "MO Call setup: id={} imsi={imsi} called_number={number} channel={} ti={} setup={setup:?}",
                    record.id,
                    assignment.channel.channel_identifier,
                    parsed.ti
                );
                if matches!(
                    CallState::try_from(record.state),
                    Ok(CallState::Ended | CallState::Failed)
                ) {
                    return Ok(Some(CallUpdate {
                        assignment,
                        messages: vec![
                            NetworkCallMessage::ReleaseComplete {
                                cause: Some(CAUSE_NORMAL_CLEARING),
                            }
                            .encode(parsed.ti ^ TRANSACTION_DIRECTION_FLAG)?,
                        ],
                        finished: true,
                        request_transfer: false,
                    }));
                }
                ledger.link_record_assignment(
                    crate::operations::proto::RecordKind::Call,
                    record.id,
                    &self.run,
                    &assignment,
                )?;
                let routed = ledger.imsi_for_number(number)?;
                if let Some(destination) = &routed {
                    let enabled = ledger.subscribers()?.iter().any(|subscriber| {
                        subscriber.identity == *destination
                            && subscriber.enabled
                            && !subscriber.deleted
                            && subscriber.identity_kind
                                == crate::operations::proto::IdentityKind::Imsi as i32
                    });
                    let busy = destination == imsi
                        || self.jobs.len() + 2 > MAX_CALLS
                        || self
                            .jobs
                            .values()
                            .any(|job| job.record.recipient_imsi == *destination);
                    if !enabled || busy || ledger.sms_tmsi(&self.network, destination).is_err() {
                        ledger.call_status(
                            record.id,
                            &self.run,
                            CallState::Failed,
                            "Destination unavailable or busy",
                        )?;
                        return Ok(Some(CallUpdate {
                            assignment,
                            messages: vec![
                                NetworkCallMessage::ReleaseComplete {
                                    cause: Some(CAUSE_USER_BUSY),
                                }
                                .encode(parsed.ti ^ TRANSACTION_DIRECTION_FLAG)?,
                            ],
                            finished: true,
                            request_transfer: false,
                        }));
                    }
                    let caller_number = ledger.number_for_imsi(imsi)?.unwrap_or_default();
                    let target = ledger.queue_call(crate::operations::proto::StartCallRequest {
                        recipient_imsi: destination.clone(),
                        caller_number,
                        request_id: format!("bridge/{}", record.id),
                    })?;
                    ledger.link_records(record.id, target.id)?;
                    self.peers.insert(
                        record.id,
                        PeerCall {
                            destination: target.id,
                            alerted: false,
                        },
                    );
                }
                let sip_routed = routed.is_none() && self.sip.is_some();
                if sip_routed && let Some(gateway) = &self.sip {
                    let caller = ledger.number_for_imsi(imsi)?.unwrap_or_default();
                    let session = format!("iden/{}/{}", self.run, record.id);
                    let audio = match gateway.dial(session.clone(), number.to_owned(), caller) {
                        Ok(audio) => audio,
                        Err(error) => {
                            let cause = if matches!(error, crate::sip::Error::Config(_)) {
                                CAUSE_INVALID_NUMBER
                            } else {
                                CAUSE_RESOURCE_UNAVAILABLE
                            };
                            log::warn!(
                                "SIP call not placed: id={} called_number={number} error={error}",
                                record.id
                            );
                            ledger.call_status(
                                record.id,
                                &self.run,
                                CallState::Failed,
                                &format!("SIP call not placed: {error}"),
                            )?;
                            return Ok(Some(CallUpdate {
                                assignment,
                                messages: vec![
                                    NetworkCallMessage::ReleaseComplete { cause: Some(cause) }
                                        .encode(parsed.ti ^ TRANSACTION_DIRECTION_FLAG)?,
                                ],
                                finished: true,
                                request_transfer: false,
                            }));
                        }
                    };
                    self.sip_calls.insert(
                        record.id,
                        sip::SipCall {
                            session,
                            audio,
                            incoming: false,
                            connected: false,
                            ringing: false,
                            early_media: false,
                            early_media_signaled: false,
                            alerted: false,
                            answered: false,
                            ended: false,
                            release_status: 487,
                            end_cause: CAUSE_NORMAL_CLEARING,
                        },
                    );
                }
                let playback = if routed.is_none() && !sip_routed {
                    self.test_audio.as_ref().map(|source| {
                        crate::test_audio::Playback::new(
                            std::sync::Arc::clone(source),
                            self.test_audio_mode,
                        )
                    })
                } else {
                    None
                };
                let playback_answer_at = playback.as_ref().map(|_| now + TEST_RINGBACK_SLOTS);
                let response = if playback_answer_at.is_some() {
                    // GSM 04.08 §5.2.1.2 permits ALERTING as the first SETUP response.
                    record.state = CallState::Ringing as i32;
                    ledger.call_status(
                        record.id,
                        &self.run,
                        CallState::Ringing,
                        "Ringing test audio destination",
                    )?;
                    alerting_message(
                        parsed.ti ^ TRANSACTION_DIRECTION_FLAG,
                        Some(GsmSignalMeaning::RingBackToneOn),
                    )?
                } else {
                    NetworkCallMessage::CallProceeding
                        .encode(parsed.ti ^ TRANSACTION_DIRECTION_FLAG)?
                };
                self.jobs.insert(
                    record.id,
                    Job {
                        record,
                        assignment: Some(assignment),
                        next_page: now,
                        pages: 0,
                        deadline: now + RING_TIMEOUT_SLOTS,
                        transfer_requested: true,
                        failed_assignments: 0,
                        mobile_ti: parsed.ti,
                        speech_capture: if self.speech_capture_slots > 0
                            || routed.is_some()
                            || sip_routed
                            || playback.is_some()
                        {
                            SpeechCapture::AwaitingTransfer
                        } else {
                            SpeechCapture::Disabled
                        },
                        playback,
                        playback_answer_at,
                    },
                );
                return Ok(Some(CallUpdate {
                    assignment,
                    messages: vec![response],
                    finished: false,
                    request_transfer: true,
                }));
            }
        }
        self.receive(ledger, assignment, raw, now)
    }
    pub fn receive(
        &mut self,
        ledger: &mut Ledger,
        assignment: Assignment,
        raw: &[u8],
        now: u64,
    ) -> Result<Option<CallUpdate>, BtsError> {
        let Some((&id, job)) = self
            .jobs
            .iter_mut()
            .find(|(_, job)| job.assignment == Some(assignment))
        else {
            return Ok(None);
        };
        ledger.link_record_assignment(
            crate::operations::proto::RecordKind::Call,
            id,
            &self.run,
            &assignment,
        )?;
        let bridged = self.peers.contains_key(&id)
            || self.peers.values().any(|peer| peer.destination == id)
            || self.sip_calls.contains_key(&id);
        let parsed = DcchL3Message::parse(raw)?;
        if parsed.ti != job.mobile_ti {
            return Ok(None);
        }
        let DcchL3Body::CallControl(control) = parsed.body else {
            return Ok(None);
        };
        if matches!(
            control.kind,
            CallControlKind::Disconnect
                | CallControlKind::Release
                | CallControlKind::ReleaseComplete
        ) && let Some(call) = self.sip_calls.get_mut(&id)
        {
            const CAUSE_CALL_REJECTED: u8 = 21;
            if let Some(cause) = control.ies.iter().find_map(|ie| match ie {
                dimrs_l3::call_control::CallControlIe::Cause(cause) => Some(cause.value),
                _ => None,
            }) {
                call.release_status = match cause {
                    CAUSE_USER_BUSY => 486,
                    CAUSE_CALL_REJECTED => 603,
                    _ => 487,
                };
            }
        }
        if let Some(call) = self.sip_calls.get(&id)
            && let Some(gateway) = &self.sip
            && job.record.state == CallState::Connected as i32
        {
            use dimrs_l3::call_control::{CallControlIe, SupplementaryMessage};
            let response = match control.kind {
                CallControlKind::StartDtmf => {
                    let digit = control.ies.iter().find_map(|ie| match ie {
                        CallControlIe::Keypad { value } => Some(*value),
                        _ => None,
                    });
                    if let Some(digit) = digit
                        && call.audio.dtmf.load(std::sync::atomic::Ordering::Relaxed)
                        && gateway.digit(&call.session, Some(digit)).is_ok()
                    {
                        Some(SupplementaryMessage::StartDtmfAcknowledge { digit })
                    } else {
                        Some(SupplementaryMessage::StartDtmfReject {
                            cause: CAUSE_INVALID_NUMBER,
                        })
                    }
                }
                CallControlKind::StopDtmf => {
                    if call.audio.dtmf.load(std::sync::atomic::Ordering::Relaxed)
                        && let Err(error) = gateway.digit(&call.session, None)
                    {
                        log::warn!("SIP DTMF stop failed: {error}");
                    }
                    Some(SupplementaryMessage::StopDtmfAcknowledge)
                }
                _ => None,
            };
            if let Some(response) = response {
                return Ok(Some(CallUpdate {
                    assignment,
                    messages: vec![response.encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?],
                    finished: false,
                    request_transfer: false,
                }));
            }
        }
        let mut update = CallUpdate {
            assignment,
            messages: Vec::new(),
            finished: false,
            request_transfer: false,
        };
        if job.record.state == CallState::Clearing as i32
            && matches!(
                control.kind,
                CallControlKind::CallConfirmed
                    | CallControlKind::Alerting
                    | CallControlKind::Connect
            )
        {
            return Ok(Some(update));
        }
        let (state, detail) = match control.kind {
            CallControlKind::CallConfirmed => {
                if !job.transfer_requested {
                    update.request_transfer = true;
                    job.transfer_requested = true;
                }
                (CallState::Setup, "Handset confirmed incoming call")
            }
            CallControlKind::Alerting => (CallState::Ringing, "Handset reports ringing"),
            CallControlKind::Connect if bridged && !job.record.mobile_originated => {
                update.messages.push(
                    NetworkCallMessage::ConnectAcknowledge
                        .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                );
                if job.record.state == CallState::Connected as i32 {
                    return Ok(Some(update));
                }
                job.deadline = NO_DEADLINE;
                (
                    CallState::Connected,
                    "Called handset answered the bridged call",
                )
            }
            CallControlKind::Connect
                if !job.record.mobile_originated && self.speech_capture_slots > 0 =>
            {
                update.messages.push(
                    NetworkCallMessage::ConnectAcknowledge
                        .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                );
                if job.speech_capture == SpeechCapture::Active {
                    return Ok(Some(update));
                }
                job.speech_capture = SpeechCapture::Active;
                job.deadline = now + self.speech_capture_slots;
                (
                    CallState::Capturing,
                    "Handset answered for uplink speech capture. Downlink audio is unavailable",
                )
            }
            CallControlKind::Connect => {
                update.messages.push(
                    NetworkCallMessage::ConnectAcknowledge
                        .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                );
                update.messages.push(
                    NetworkCallMessage::Disconnect {
                        cause: CAUSE_SERVICE_UNAVAILABLE,
                    }
                    .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                );
                job.deadline = now + CLEAR_TIMEOUT_SLOTS;
                (
                    CallState::Clearing,
                    "Handset answered. Clearing because voice media is unavailable",
                )
            }
            CallControlKind::ConnectAcknowledge
                if job.speech_capture == SpeechCapture::AwaitingConnectAck
                    && job.record.state != CallState::Clearing as i32
                    && now < job.deadline =>
            {
                job.speech_capture = SpeechCapture::Active;
                job.deadline = if bridged
                    || job
                        .playback
                        .as_ref()
                        .is_some_and(|playback| playback.is_looping())
                {
                    NO_DEADLINE
                } else if let Some(playback) = &job.playback {
                    now + playback.duration_slots()
                } else {
                    now + self.speech_capture_slots
                };
                if let Some(playback) = &job.playback {
                    log::info!(
                        "Test-call playback connected: call={} channel={}",
                        job.record.id,
                        assignment.channel.channel_identifier
                    );
                    (CallState::Connected, playback.description())
                } else if bridged {
                    (
                        CallState::Connected,
                        "Originating handset acknowledged the bridged call",
                    )
                } else {
                    (
                        CallState::Capturing,
                        "Handset connected for uplink speech capture. Downlink audio is unavailable",
                    )
                }
            }
            CallControlKind::Disconnect => {
                update.messages.push(
                    NetworkCallMessage::Release { cause: None }
                        .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                );
                job.deadline = now + CLEAR_TIMEOUT_SLOTS;
                (CallState::Clearing, "Handset disconnected")
            }
            CallControlKind::Release => {
                update.messages.push(
                    NetworkCallMessage::ReleaseComplete { cause: None }
                        .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                );
                update.finished = true;
                (CallState::Ended, "Handset released the call")
            }
            CallControlKind::ReleaseComplete => {
                update.finished = true;
                (CallState::Ended, "Handset completed call release")
            }
            _ => return Ok(None),
        };
        ledger.call_status(id, &self.run, state, detail)?;
        job.record.state = state as i32;
        log::info!("Call: id={id} state={state:?} detail={detail}");
        if update.finished {
            self.jobs.remove(&id);
        }
        Ok(Some(update))
    }
    pub fn poll(
        &mut self,
        ledger: &mut Ledger,
        queue: &CcchQueue,
        active: &[Assignment],
        now: u64,
    ) -> Result<Vec<CallUpdate>, BtsError> {
        let mut updates = self.poll_sip(ledger)?;
        let unix_ms = crate::operations::unix_ms();
        for record in ledger.pending_calls(&self.network, unix_ms)? {
            if self.jobs.len() >= MAX_CALLS {
                break;
            }
            if self
                .jobs
                .values()
                .any(|job| job.record.recipient_imsi == record.recipient_imsi)
            {
                continue;
            }
            if ledger.claim_call(record.id, &self.run, unix_ms)? {
                self.jobs.insert(
                    record.id,
                    Job {
                        record,
                        assignment: None,
                        next_page: now,
                        pages: 0,
                        deadline: now + RING_TIMEOUT_SLOTS,
                        transfer_requested: false,
                        failed_assignments: 0,
                        mobile_ti: HANDSET_TRANSACTION_ID,
                        speech_capture: SpeechCapture::Disabled,
                        playback: None,
                        playback_answer_at: None,
                    },
                );
            }
        }
        for (origin, peer) in &mut self.peers {
            let source = ledger.call(*origin)?;
            let destination = ledger.call(peer.destination)?;
            let ending = |record: &CallRecord| {
                record.cancellation_requested
                    || matches!(
                        CallState::try_from(record.state),
                        Ok(CallState::Clearing | CallState::Ended | CallState::Failed)
                    )
            };
            if ending(&source) && !ending(&destination) {
                ledger.cancel_call(destination.id)?;
            }
            if ending(&destination) && !ending(&source) {
                ledger.cancel_call(source.id)?;
            }
            if destination.state == CallState::Ringing as i32
                && !peer.alerted
                && let Some(job) = self.jobs.get(origin)
                && let Some(assignment) = job.assignment
            {
                updates.push(CallUpdate {
                    assignment,
                    messages: vec![alerting_message(
                        job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG,
                        Some(GsmSignalMeaning::RingBackToneOn),
                    )?],
                    finished: false,
                    request_transfer: false,
                });
                peer.alerted = true;
            }
        }
        let ids = self.jobs.keys().copied().collect::<Vec<_>>();
        for id in ids {
            let peer_ready = match self.peer_id(id) {
                Some(peer) => {
                    ledger.call(peer)?.state == CallState::Connected as i32
                        && self
                            .jobs
                            .get(&peer)
                            .and_then(|job| job.assignment)
                            .is_some_and(|assignment| {
                                assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser
                            })
                }
                None => self
                    .sip_calls
                    .get(&id)
                    .is_none_or(|call| call.incoming || (call.connected && !call.ended)),
            };
            let mut job = self.jobs.remove(&id).expect("job ID exists");
            let current = ledger.call(id)?;
            if let Some(assignment) = job.assignment {
                ledger.link_record_assignment(
                    crate::operations::proto::RecordKind::Call,
                    id,
                    &self.run,
                    &assignment,
                )?;
            }
            if matches!(
                CallState::try_from(current.state),
                Ok(CallState::Ended | CallState::Failed)
            ) {
                if let Some(assignment) = job.assignment {
                    updates.push(CallUpdate {
                        assignment,
                        messages: Vec::new(),
                        finished: true,
                        request_transfer: false,
                    });
                }
                continue;
            }
            if job.record.state == CallState::Connected as i32 && now >= job.next_page {
                ledger.call_status(id, &self.run, CallState::Connected, &current.detail)?;
                job.next_page = now + LEASE_RENEW_SLOTS;
            }
            if job.assignment.is_some_and(|a| !active.contains(&a)) {
                ledger.call_status(
                    id,
                    &self.run,
                    CallState::Failed,
                    "Dedicated channel expired",
                )?;
                continue;
            }
            if let Some(assignment) = job.assignment {
                if job.speech_capture == SpeechCapture::Ready
                    && peer_ready
                    && matches!(
                        CallState::try_from(current.state),
                        Ok(CallState::Setup | CallState::Ringing)
                    )
                    && !current.cancellation_requested
                    && now < job.deadline
                {
                    if job
                        .playback_answer_at
                        .is_some_and(|answer_at| now < answer_at)
                    {
                        self.jobs.insert(id, job);
                        continue;
                    }
                    updates.push(CallUpdate {
                        assignment,
                        messages: vec![
                            NetworkCallMessage::Connect
                                .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                        ],
                        finished: false,
                        request_transfer: false,
                    });
                    job.speech_capture = SpeechCapture::AwaitingConnectAck;
                    job.deadline = now + CONNECT_ACK_TIMEOUT_SLOTS;
                    ledger.call_status(
                        id,
                        &self.run,
                        CallState::Setup,
                        if job.playback.is_some() {
                            "Connecting handset for test playback"
                        } else if self.peers.contains_key(&id) {
                            "Connecting handsets for routed voice call"
                        } else {
                            "Connecting handset for uplink speech capture. Downlink audio is unavailable"
                        },
                    )?;
                }
                if job.record.state == CallState::Clearing as i32 {
                    if now >= job.deadline {
                        ledger.call_status(
                            id,
                            &self.run,
                            CallState::Ended,
                            "Call clearing timed out",
                        )?;
                        updates.push(CallUpdate {
                            assignment,
                            messages: Vec::new(),
                            finished: true,
                            request_transfer: false,
                        });
                        continue;
                    }
                } else if current.cancellation_requested || now >= job.deadline {
                    let (cause, detail) = if current.cancellation_requested {
                        (
                            self.sip_calls
                                .get(&id)
                                .map_or(CAUSE_NORMAL_CLEARING, |call| call.end_cause),
                            "Clearing canceled call",
                        )
                    } else if job.playback.is_some() && job.speech_capture == SpeechCapture::Active
                    {
                        (
                            CAUSE_NORMAL_CLEARING,
                            if job
                                .playback
                                .as_ref()
                                .is_some_and(|playback| playback.is_looping())
                            {
                                "Looping test call ended"
                            } else {
                                "Test WAV playback complete"
                            },
                        )
                    } else if job.speech_capture == SpeechCapture::Active {
                        (
                            CAUSE_NORMAL_CLEARING,
                            "Uplink speech capture interval complete",
                        )
                    } else if job.speech_capture == SpeechCapture::AwaitingConnectAck {
                        (CAUSE_NO_ANSWER, "Handset did not acknowledge CONNECT")
                    } else {
                        (CAUSE_NO_ANSWER, "Clearing unanswered call")
                    };
                    updates.push(CallUpdate {
                        assignment,
                        messages: vec![
                            NetworkCallMessage::Disconnect { cause }
                                .encode(job.mobile_ti ^ TRANSACTION_DIRECTION_FLAG)?,
                        ],
                        finished: false,
                        request_transfer: false,
                    });
                    ledger.call_status(id, &self.run, CallState::Clearing, detail)?;
                    job.record.state = CallState::Clearing as i32;
                    job.deadline = now + CLEAR_TIMEOUT_SLOTS;
                }
            } else if current.cancellation_requested {
                ledger.call_status(id, &self.run, CallState::Ended, "Canceled during paging")?;
                continue;
            } else if now >= job.deadline || job.pages >= MAX_PAGES && now >= job.next_page {
                ledger.call_status(
                    id,
                    &self.run,
                    CallState::Failed,
                    "Handset did not answer call paging",
                )?;
                continue;
            } else if now >= job.next_page {
                let mobile_identity = if job.pages < TMSI_PAGE_ATTEMPTS {
                    match ledger.sms_tmsi(&self.network, &job.record.recipient_imsi) {
                        Ok(tmsi) => dimrs_l3::ie::MobileIdentity::Tmsi(tmsi),
                        Err(crate::operations::StoreError::NotFound) => {
                            ledger.call_status(
                                id,
                                &self.run,
                                CallState::Failed,
                                "Recipient has not registered",
                            )?;
                            continue;
                        }
                        Err(error) => return Err(error.into()),
                    }
                } else {
                    let identity = dimrs_l3::registration::MobileIdentity::Imsi(
                        job.record.recipient_imsi.clone(),
                    )
                    .encode()?;
                    dimrs_l3::ie::MobileIdentity::from_value(&identity)
                };
                let page = dimrs_l3::ccch::PageRequest { mobile_identity }.encode()?;
                if queue
                    .push_page_for_imsi(CcchUnit::page_request(page), &job.record.recipient_imsi)
                {
                    job.pages += 1;
                    job.next_page = now + PAGE_INTERVAL_SLOTS;
                }
            }
            self.jobs.insert(id, job);
        }
        let mut completed = Vec::new();
        for (origin, peer) in &self.peers {
            let terminal = |state| {
                matches!(
                    CallState::try_from(state),
                    Ok(CallState::Ended | CallState::Failed)
                )
            };
            if terminal(ledger.call(*origin)?.state)
                && terminal(ledger.call(peer.destination)?.state)
            {
                completed.push(*origin);
            }
        }
        for origin in completed {
            self.peers.remove(&origin);
        }
        Ok(updates)
    }
    pub fn connected(&self, assignment: Assignment) -> bool {
        self.jobs.values().any(|job| {
            job.assignment == Some(assignment)
                && matches!(
                    CallState::try_from(job.record.state),
                    Ok(CallState::Connected | CallState::Capturing)
                )
        })
    }

    pub fn extend_deadlines(&mut self, slots: u64) {
        for job in self.jobs.values_mut() {
            if job.speech_capture != SpeechCapture::Active
                || job.record.state == CallState::Clearing as i32
            {
                job.deadline = job.deadline.saturating_add(slots);
            }
            if job.assignment.is_none() {
                job.next_page = job.next_page.saturating_add(slots);
            }
        }
    }

    pub fn radio_link_lost(
        &mut self,
        ledger: &mut Ledger,
        assignment: Assignment,
    ) -> Result<bool, BtsError> {
        let ids = self
            .jobs
            .iter()
            .filter(|(_, job)| job.assignment == Some(assignment))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        for id in &ids {
            match ledger.call_status(*id, &self.run, CallState::Failed, "Radio link lost") {
                Ok(()) | Err(crate::operations::StoreError::Conflict) => {}
                Err(error) => return Err(error.into()),
            }
            self.jobs.remove(id);
        }
        Ok(!ids.is_empty())
    }

    pub fn discontinue(&mut self, ledger: &mut Ledger) -> Result<(), BtsError> {
        for id in self.jobs.keys() {
            ledger.call_status(
                *id,
                &self.run,
                CallState::Failed,
                "Call interrupted by cell stop",
            )?;
        }
        if let Some(gateway) = &self.sip {
            for call in self.sip_calls.values() {
                if let Err(error) = gateway.release(&call.session, 503) {
                    log::warn!("SIP call stop failed: {error}");
                }
            }
        }
        self.sip_calls.clear();
        self.jobs.clear();
        self.peers.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::SlotNumber;
    use std::path::Path;

    fn assert_handset_ringback(messages: &[Vec<u8>]) {
        assert_eq!(messages.len(), 1);
        let DcchL3Body::CallControl(message) = DcchL3Message::parse(&messages[0]).unwrap().body
        else {
            panic!("expected alerting")
        };
        assert_eq!(message.kind, CallControlKind::Alerting);
        assert_eq!(
            message.ies,
            vec![CallControlIe::Signal {
                value: GsmSignalMeaning::RingBackToneOn as u8
            }]
        );
    }

    fn setup() -> (CallController, Ledger, CcchQueue, Assignment, i64) {
        let config = crate::BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut store = Ledger::detached();
        store
            .admit_registration(
                &config,
                &dimrs_l3::registration::MobileIdentity::Imsi("316010123450001".into()),
            )
            .unwrap();
        let record = store
            .queue_call(crate::operations::proto::StartCallRequest {
                recipient_imsi: "316010123450001".into(),
                caller_number: "1000".into(),
                request_id: "incoming".into(),
            })
            .unwrap();
        let controller = CallController::new("run".into(), record.network.clone(), 0);
        let queue = crate::downlink::DownlinkScheduler::new(&config)
            .unwrap()
            .ccch_queue();
        let assignment = crate::control::ControlPlane::new(&config)
            .unwrap()
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::IncomingResponse,
                    random_reference: 1,
                },
                SlotNumber::new(0).unwrap(),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        (controller, store, queue, assignment, record.id)
    }

    #[test]
    fn unanswered_temporary_identity_page_retries_with_imsi() {
        let (mut calls, mut store, _, _, _) = setup();
        let config = crate::BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        let imsi = "316010123450001";
        let identity = dimrs_l3::registration::MobileIdentity::Imsi(imsi.into())
            .encode()
            .unwrap();
        let expected = [
            dimrs_l3::ie::MobileIdentity::Tmsi(store.sms_tmsi(&calls.network, imsi).unwrap()),
            dimrs_l3::ie::MobileIdentity::from_value(&identity),
        ];
        for (attempt, expected) in expected.into_iter().enumerate() {
            let mut scheduler = crate::downlink::DownlinkScheduler::new(&config).unwrap();
            calls
                .poll(
                    &mut store,
                    &scheduler.ccch_queue(),
                    &[],
                    attempt as u64 * PAGE_INTERVAL_SLOTS,
                )
                .unwrap();
            let mut received = Vec::new();
            for sn in 0..300 {
                let slot = scheduler
                    .next_slot(SlotNumber::new(sn).unwrap(), 0)
                    .unwrap();
                if slot.kind != crate::downlink::SlotKind::Ccch {
                    continue;
                }
                for unit in slot.units {
                    if let Ok(dimrs_l3::CcchMessage::PageRequest(page)) =
                        dimrs_l3::CcchMessage::parse(&unit)
                    {
                        received.push(page.mobile_identity);
                    }
                }
            }
            assert_eq!(received, [expected]);
        }
    }

    #[cfg(feature = "sip-backend")]
    #[test]
    fn sip_inbound_preserves_international_caller_id_and_returns_busy_on_decline() {
        let (mut calls, mut store, queue, assignment, queued) = setup();
        store.cancel_call(queued).unwrap();
        store
            .write_subscriber(crate::operations::proto::SubscriberWrite {
                name: "Phone".into(),
                phone_number: "1001".into(),
                identity: "316010123450001".into(),
                identity_kind: crate::operations::proto::IdentityKind::Imsi as i32,
                enabled: true,
                ..Default::default()
            })
            .unwrap();
        let gateway = crate::sip::test_support::TestGateway::new();
        calls = calls.with_sip(Some(gateway.gateway.clone()));
        gateway
            .calls
            .send(crate::sip::Event::Incoming {
                id: "incoming-sip".into(),
                destination: crate::sip::Destination::SubscriberNumber("1001".into()),
                caller: "+15551234567".into(),
                audio: Default::default(),
            })
            .unwrap();
        calls.poll(&mut store, &queue, &[assignment], 1).unwrap();
        let setup = calls
            .bind(&mut store, assignment, "316010123450001", 2)
            .unwrap()
            .unwrap();
        let DcchL3Body::Setup(setup) = DcchL3Message::parse(&setup).unwrap().body else {
            panic!("expected SETUP");
        };
        assert!(setup.ies.iter().any(|ie| matches!(ie, SetupIe::CallingPartyBcd { digits, metadata, .. } if digits == "15551234567" && metadata.type_of_number == 1)));
        calls
            .receive(
                &mut store,
                assignment,
                &NetworkCallMessage::Alerting.encode(8).unwrap(),
                3,
            )
            .unwrap();
        calls.poll(&mut store, &queue, &[assignment], 4).unwrap();
        assert_eq!(gateway.next_command(), "ring:incoming-sip");
        calls
            .receive(
                &mut store,
                assignment,
                &NetworkCallMessage::Disconnect {
                    cause: CAUSE_USER_BUSY,
                }
                .encode(8)
                .unwrap(),
                5,
            )
            .unwrap();
        calls.poll(&mut store, &queue, &[assignment], 6).unwrap();
        assert_eq!(gateway.next_command(), "release:incoming-sip:486");
    }

    #[cfg(feature = "sip-backend")]
    #[test]
    fn sip_dial_of_an_unsendable_number_rejects_the_call_without_stopping_the_cell() {
        let (mut calls, mut store, _, source, queued) = setup();
        store.cancel_call(queued).unwrap();
        let gateway = crate::sip::test_support::TestGateway::new();
        calls = calls.with_sip(Some(gateway.gateway.clone()));
        let setup = Setup {
            ies: vec![SetupIe::called_party("*67".into(), vec![0x81]).unwrap()],
        }
        .encode(2)
        .unwrap();
        let update = calls
            .receive_session(&mut store, source, Some("316010123450001"), &setup, 1)
            .unwrap()
            .unwrap();
        assert!(update.finished);
        let DcchL3Body::CallControl(release) =
            DcchL3Message::parse(&update.messages[0]).unwrap().body
        else {
            panic!("call control expected");
        };
        assert!(format!("{release:?}").contains("ReleaseComplete"));
        let call = store
            .calls()
            .unwrap()
            .into_iter()
            .find(|call| call.mobile_originated)
            .unwrap();
        assert_eq!(call.state, CallState::Failed as i32);
    }

    #[cfg(feature = "sip-backend")]
    #[test]
    fn sip_outbound_waits_for_answer_handles_digits_and_propagates_hangup() {
        for answer in [true, false] {
            let (mut calls, mut store, queue, source, queued) = setup();
            store.cancel_call(queued).unwrap();
            let gateway = crate::sip::test_support::TestGateway::new();
            store
                .write_subscriber(crate::operations::proto::SubscriberWrite {
                    name: "Phone".into(),
                    identity: "316010123450001".into(),
                    phone_number: "1001".into(),
                    identity_kind: crate::operations::proto::IdentityKind::Imsi as i32,
                    enabled: true,
                    ..Default::default()
                })
                .unwrap();
            calls = calls.with_sip(Some(gateway.gateway.clone()));
            let setup = Setup {
                ies: vec![SetupIe::called_party("2000".into(), vec![0x81]).unwrap()],
            }
            .encode(2)
            .unwrap();
            calls
                .receive_session(&mut store, source, Some("316010123450001"), &setup, 1)
                .unwrap();
            let id = store
                .calls()
                .unwrap()
                .into_iter()
                .find(|call| call.mobile_originated)
                .unwrap()
                .id;
            let session = calls.sip_calls[&id].session.clone();
            assert_eq!(gateway.next_command(), format!("dial:{session}:2000:1001"));
            let audio = calls.sip_calls[&id].audio.clone();
            gateway
                .calls
                .send(crate::sip::Event::Progress {
                    id: session.clone(),
                    ringing: true,
                    early_media: false,
                })
                .unwrap();
            let updates = calls.poll(&mut store, &queue, &[source], 2).unwrap();
            let DcchL3Body::CallControl(alerting) =
                DcchL3Message::parse(&updates[0].messages[0]).unwrap().body
            else {
                panic!("expected alerting");
            };
            assert_eq!(alerting.kind, CallControlKind::Alerting);
            assert!(alerting.ies.iter().any(|ie| matches!(
                ie,
                dimrs_l3::call_control::CallControlIe::Signal { value: 1 }
            )));
            gateway
                .calls
                .send(crate::sip::Event::Progress {
                    id: session.clone(),
                    ringing: false,
                    early_media: true,
                })
                .unwrap();
            assert!(
                calls
                    .poll(&mut store, &queue, &[source], 2)
                    .unwrap()
                    .is_empty()
            );
            let frames = [dimrs_coding::speech::PrioritizedSpeechFrame::idle(); 2];
            audio.downlink.push(frames.into()).unwrap();
            let tx = crate::traffic::TrafficTx::new();
            let speech = tx.speech_queue();
            calls.poll_audio(&speech, 2).unwrap();
            assert_eq!(
                speech.counts(),
                (0, 0),
                "early audio waits for the speech assignment"
            );
            let target = Assignment {
                channel_type: dimrs_l3::ie::ChannelType::TchSingleUser,
                channel: crate::control::DedicatedChannel {
                    channel_identifier: 0x19,
                    channel: dimrs_l2::ChannelIdTable::UsIden.decode(0x19).unwrap(),
                },
                ..source
            };
            calls.transferred(source, target);
            let updates = calls.poll(&mut store, &queue, &[target], 2).unwrap();
            assert_eq!(updates.len(), 1);
            assert_eq!(
                updates[0].messages,
                [dimrs_l3::call_control::DiagnosticMessage::Progress {
                    location: 2,
                    description: 8
                }
                .encode(10)
                .unwrap()]
            );
            assert_ne!(store.call(id).unwrap().state, CallState::Connected as i32);
            calls.poll_audio(&speech, 2).unwrap();
            assert_eq!(
                tx.forwarded(target, 2).unwrap().ntu,
                crate::traffic::speech_ntu(&frames)
            );
            assert!(
                !calls.has_sip_audio(target),
                "pre-answer microphone decode stays gated"
            );
            calls.receive_sip_audio(target, frames.into());
            assert!(audio.uplink.is_empty());
            gateway
                .calls
                .send(crate::sip::Event::Progress {
                    id: session.clone(),
                    ringing: true,
                    early_media: false,
                })
                .unwrap();
            assert!(
                calls
                    .poll(&mut store, &queue, &[target], 2)
                    .unwrap()
                    .is_empty()
            );
            if !answer {
                gateway
                    .calls
                    .send(crate::sip::Event::Ended {
                        id: session.clone(),
                        status: 486,
                    })
                    .unwrap();
                let updates = calls.poll(&mut store, &queue, &[target], 3).unwrap();
                assert!(
                    updates
                        .iter()
                        .flat_map(|update| &update.messages)
                        .all(
                            |message| !matches!(DcchL3Message::parse(message).unwrap().body, DcchL3Body::CallControl(control) if control.kind == CallControlKind::Connect)
                        )
                );
                assert_ne!(store.call(id).unwrap().state, CallState::Connected as i32);
                audio.downlink.push(frames.into()).unwrap();
                calls.poll_audio(&speech, 4).unwrap();
                assert!(
                    tx.forwarded(target, 4).is_none(),
                    "rejected early media must stop"
                );
                continue;
            }
            gateway
                .calls
                .send(crate::sip::Event::Connected {
                    id: session.clone(),
                })
                .unwrap();
            let updates = calls.poll(&mut store, &queue, &[target], 3).unwrap();
            assert_eq!(updates.len(), 1);
            assert_eq!(
                updates[0].messages,
                [NetworkCallMessage::Connect.encode(10).unwrap()]
            );
            calls
                .receive(
                    &mut store,
                    target,
                    &NetworkCallMessage::ConnectAcknowledge.encode(2).unwrap(),
                    4,
                )
                .unwrap();
            assert_eq!(store.call(id).unwrap().state, CallState::Connected as i32);
            calls.sip_calls[&id]
                .audio
                .dtmf
                .store(true, std::sync::atomic::Ordering::Relaxed);
            for message in [
                dimrs_l3::call_control::SupplementaryMessage::StartDtmf { digit: b'5' },
                dimrs_l3::call_control::SupplementaryMessage::StopDtmf,
            ] {
                assert!(
                    calls
                        .receive(&mut store, target, &message.encode(2).unwrap(), 5)
                        .unwrap()
                        .is_some()
                );
            }
            assert_eq!(gateway.next_command(), format!("digit:{session}:5"));
            assert_eq!(gateway.next_command(), format!("digit:{session}:-"));
            gateway
                .calls
                .send(crate::sip::Event::Ended {
                    id: session,
                    status: 200,
                })
                .unwrap();
            let updates = calls.poll(&mut store, &queue, &[target], 6).unwrap();
            assert_eq!(
                updates[0].messages,
                [NetworkCallMessage::Disconnect {
                    cause: CAUSE_NORMAL_CLEARING
                }
                .encode(10)
                .unwrap()]
            );
        }
    }

    #[test]
    fn routed_call_pages_peer_relays_alerting_connects_both_and_clears_both() {
        for (disconnect_caller, decline) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let (calls, mut store, queue, source, queued) = setup();
            store.cancel_call(queued).unwrap();
            let config = crate::BtsConfig::parse(
                include_str!("../tests/data/bts.example.yaml"),
                std::path::Path::new("bts.example.yaml"),
            )
            .unwrap();
            const ORIGINAL: &str = "316010123450001";
            const DESTINATION: &str = "316010123450003";
            store
                .admit_registration(
                    &config,
                    &dimrs_l3::registration::MobileIdentity::Imsi(DESTINATION.into()),
                )
                .unwrap();
            for imsi in [ORIGINAL, DESTINATION] {
                store
                    .write_subscriber(crate::operations::proto::SubscriberWrite {
                        name: imsi.into(),
                        phone_number: if imsi == ORIGINAL { "1001" } else { "1002" }.into(),
                        identity: imsi.into(),
                        identity_kind: crate::operations::proto::IdentityKind::Imsi as i32,
                        enabled: true,
                        ..Default::default()
                    })
                    .unwrap();
            }
            let mut calls = calls;
            calls.test_audio = Some(
                crate::test_audio::AudioSource::open(Path::new(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../assets/sample-sound.wav"
                )))
                .unwrap(),
            );
            let raw = Setup {
                ies: vec![SetupIe::called_party("1002".into(), vec![0x81]).unwrap()],
            }
            .encode(2)
            .unwrap();
            let update = calls
                .receive_session(&mut store, source, Some(ORIGINAL), &raw, 1)
                .unwrap()
                .unwrap();
            assert!(update.request_transfer);
            assert!(calls.jobs.values().all(|job| job.playback.is_none()));
            let (&origin, peer) = calls.peers.first_key_value().unwrap();
            let destination = peer.destination;
            let mut caller_tch = source;
            caller_tch.channel.channel_identifier = 0x19;
            caller_tch.channel.channel.interleave = 3;
            caller_tch.channel_type = dimrs_l3::ie::ChannelType::TchSingleUser;
            let mut callee_source = source;
            callee_source.random_reference += 1;
            callee_source.channel.channel_identifier = 0x62;
            callee_source.channel.channel.offset = 2;
            calls.transferred(source, caller_tch);
            assert!(
                calls
                    .poll(&mut store, &queue, &[caller_tch, callee_source], 2)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                store.call(destination).unwrap().state,
                CallState::Paging as i32
            );
            calls
                .bind(&mut store, callee_source, DESTINATION, 3)
                .unwrap()
                .unwrap();
            assert!(
                calls
                    .receive(&mut store, callee_source, &[0x83, 8], 4)
                    .unwrap()
                    .unwrap()
                    .request_transfer
            );
            let mut callee_tch = callee_source;
            callee_tch.channel.channel_identifier = 0x1A;
            callee_tch.channel.channel.interleave = 3;
            callee_tch.channel_type = dimrs_l3::ie::ChannelType::TchSingleUser;
            calls.transferred(callee_source, callee_tch);
            calls
                .receive(&mut store, callee_tch, &[0x83, 1], 5)
                .unwrap();
            let updates = calls
                .poll(&mut store, &queue, &[caller_tch, callee_tch], 6)
                .unwrap();
            assert_handset_ringback(&updates[0].messages);
            assert!(calls.speech_peer(caller_tch).is_none());
            if !decline {
                let answer = calls
                    .receive(&mut store, callee_tch, &[0x83, 7], 7)
                    .unwrap()
                    .unwrap();
                assert_eq!(answer.messages, [vec![3, 0x0F]]);
                let updates = calls
                    .poll(&mut store, &queue, &[caller_tch, callee_tch], 8)
                    .unwrap();
                assert_eq!(updates[0].messages, [vec![0xA3, 7]]);
                calls
                    .receive(&mut store, caller_tch, &[0x23, 0x0F], 9)
                    .unwrap();
                assert_eq!(
                    store.call(origin).unwrap().state,
                    CallState::Connected as i32
                );
                assert_eq!(calls.speech_peer(caller_tch), Some(callee_tch));
                assert_eq!(calls.speech_peer(callee_tch), Some(caller_tch));
            }
            let (ending, remaining, ending_ti, remaining_ti) = if disconnect_caller {
                (caller_tch, callee_tch, 0x23, 0x83)
            } else {
                (callee_tch, caller_tch, 0x83, 0x23)
            };
            let termination = if decline && !disconnect_caller {
                vec![ending_ti, 0x2A, 8, 2, 0x80, 0x95]
            } else {
                vec![ending_ti, 0x25, 2, 0x80, 0x90]
            };
            calls.receive(&mut store, ending, &termination, 10).unwrap();
            assert!(calls.speech_peer(caller_tch).is_none());
            let updates = calls
                .poll(&mut store, &queue, &[caller_tch, callee_tch], 11)
                .unwrap();
            assert_eq!(updates[0].assignment, remaining);
            assert_eq!(
                updates[0].messages,
                [vec![remaining_ti ^ 0x80, 0x25, 2, 0x82, 0x90]]
            );
            calls
                .receive(&mut store, remaining, &[remaining_ti, 0x2D], 12)
                .unwrap();
            calls
                .receive(&mut store, ending, &[ending_ti, 0x2A], 13)
                .unwrap();
            calls
                .poll(&mut store, &queue, &[caller_tch, callee_tch], 14)
                .unwrap();
            assert!(calls.peers.is_empty());
            assert!(calls.jobs.is_empty());
            for id in [origin, destination] {
                assert_eq!(store.call(id).unwrap().state, CallState::Ended as i32);
            }
            let mut retry_source = source;
            retry_source.assigned_at_slot = 15;
            let retry = calls
                .receive_session(&mut store, retry_source, Some(ORIGINAL), &raw, 15)
                .unwrap()
                .unwrap();
            assert!(retry.request_transfer);
            assert!(!retry.finished);
        }
    }

    #[test]
    fn undecodable_called_numbers_do_not_route_or_start_test_audio() {
        let (mut calls, mut store, _, assignment, _) = setup();
        for raw in [
            vec![0x13, 5, 0x5E, 2, 0x81, 0x1F],
            vec![0x13, 5, 0x5E, 2, 1, 0x21],
            vec![0x13, 5],
        ] {
            let count = store.calls().unwrap().len();
            let update = calls
                .receive_session(&mut store, assignment, Some("316010123450001"), &raw, 1)
                .unwrap()
                .unwrap();
            assert_eq!(update.messages, [vec![0x93, 0x2A, 8, 2, 0x82, 0x9C]]);
            assert!(update.finished);
            assert!(!update.request_transfer);
            assert!(calls.jobs.is_empty());
            assert_eq!(store.calls().unwrap().len(), count);
        }
    }

    #[test]
    fn originated_setup_is_durable_and_clears_using_the_handsets_transaction_identifier() {
        let (mut calls, mut store, queue, assignment, incoming_id) = setup();
        let setup = Setup {
            ies: vec![
                SetupIe::Other {
                    iei: IE_BEARER_CAPABILITY,
                    octets: vec![0x80],
                },
                SetupIe::called_party("1000".into(), vec![0x81]).unwrap(),
            ],
        }
        .encode(2)
        .unwrap();
        let update = calls
            .receive_session(&mut store, assignment, Some("316010123450001"), &setup, 1)
            .unwrap()
            .unwrap();
        assert_eq!(update.messages, [vec![0xA3, 2]]);
        assert!(update.request_transfer);
        let record = store
            .calls()
            .unwrap()
            .into_iter()
            .find(|call| call.mobile_originated)
            .unwrap();
        assert_eq!(record.called_number, "1000");
        assert_eq!(record.recipient_imsi, "316010123450001");
        assert_eq!(record.state, CallState::Setup as i32);
        assert!(
            calls
                .receive_session(&mut store, assignment, Some("316010123450001"), &setup, 2)
                .unwrap()
                .is_none()
        );
        assert_eq!(store.calls().unwrap().len(), 2);
        let other_setup = Setup {
            ies: vec![SetupIe::called_party("555".into(), vec![0x81]).unwrap()],
        }
        .encode(3)
        .unwrap();
        let busy = calls
            .receive_session(
                &mut store,
                assignment,
                Some("316010123450001"),
                &other_setup,
                2,
            )
            .unwrap()
            .unwrap();
        assert_eq!(busy.messages[0], [0xB3, 0x2A, 8, 2, 0x82, 0xAF]);
        assert!(!busy.finished);
        assert!(!busy.request_transfer);
        assert_eq!(store.calls().unwrap().len(), 2);
        calls.poll(&mut store, &queue, &[assignment], 2).unwrap();
        assert_eq!(
            store.call(incoming_id).unwrap().state,
            CallState::Queued as i32
        );
        assert!(queue.is_empty());
        assert!(
            calls
                .receive(&mut store, assignment, &[0x33, 0x25, 2, 0x80, 0x90], 3)
                .unwrap()
                .is_none()
        );
        let clearing = calls
            .receive(&mut store, assignment, &[0x23, 0x25, 2, 0x80, 0x90], 3)
            .unwrap()
            .unwrap();
        assert_eq!(clearing.messages, [vec![0xA3, 0x2D]]);
        let ended = calls
            .receive(&mut store, assignment, &[0x23, 0x2D], 4)
            .unwrap()
            .unwrap();
        assert_eq!(ended.messages, [vec![0xA3, 0x2A]]);
        assert!(ended.finished);
        assert_eq!(
            store.call(record.id).unwrap().state,
            CallState::Ended as i32
        );
        let repeated = calls
            .receive_session(&mut store, assignment, Some("316010123450001"), &setup, 5)
            .unwrap()
            .unwrap();
        assert!(repeated.finished);
        assert!(!repeated.request_transfer);
        assert_eq!(store.calls().unwrap().len(), 2);
    }

    #[test]
    fn canceling_an_originated_call_sends_disconnect_with_the_network_direction_bit() {
        let (mut calls, mut store, queue, assignment, _) = setup();
        let raw = Setup {
            ies: vec![SetupIe::called_party("555".into(), vec![0x81]).unwrap()],
        }
        .encode(3)
        .unwrap();
        calls
            .receive_session(&mut store, assignment, Some("316010123450001"), &raw, 1)
            .unwrap()
            .unwrap();
        let record = store
            .calls()
            .unwrap()
            .into_iter()
            .find(|call| call.mobile_originated)
            .unwrap();
        store.cancel_call(record.id).unwrap();
        let updates = calls.poll(&mut store, &queue, &[assignment], 2).unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].messages[0], [0xB3, 0x25, 2, 0x82, 0x90]);
    }

    #[test]
    fn paging_response_setup_alerting_and_handset_release_produce_durable_call_states() {
        let (mut calls, mut store, queue, a, id) = setup();
        calls.poll(&mut store, &queue, &[a], 0).unwrap();
        assert_eq!(store.call(id).unwrap().state, CallState::Paging as i32);
        assert!(
            calls
                .bind(&mut store, a, "999999999999999", 1)
                .unwrap()
                .is_none()
        );
        let raw = calls
            .bind(&mut store, a, "316010123450001", 1)
            .unwrap()
            .unwrap();
        let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
            panic!("Setup expected")
        };
        assert_eq!(setup.calling(), Some("1000"));
        assert!(
            calls
                .receive(&mut store, a, &[0x03, 1], 2)
                .unwrap()
                .is_none()
        );
        calls.receive(&mut store, a, &[0x83, 8], 3).unwrap();
        calls.receive(&mut store, a, &[0x83, 1], 4).unwrap();
        assert_eq!(store.call(id).unwrap().state, CallState::Ringing as i32);
        let release = calls
            .receive(&mut store, a, &[0x83, 0x2D], 5)
            .unwrap()
            .unwrap();
        assert_eq!(release.messages, [vec![3, 0x2A]]);
        assert!(release.finished);
        assert_eq!(store.call(id).unwrap().state, CallState::Ended as i32);
    }

    #[test]
    fn cancellation_sends_disconnect_then_clears_without_false_media_success() {
        let (mut calls, mut store, queue, a, id) = setup();
        calls.poll(&mut store, &queue, &[a], 0).unwrap();
        calls.bind(&mut store, a, "316010123450001", 1).unwrap();
        store.cancel_call(id).unwrap();
        let updates = calls.poll(&mut store, &queue, &[a], 2).unwrap();
        assert_eq!(updates[0].messages, [vec![3, 0x25, 2, 0x82, 0x90]]);
        assert_eq!(store.call(id).unwrap().state, CallState::Clearing as i32);
        calls.receive(&mut store, a, &[0x83, 1], 3).unwrap();
        assert_eq!(store.call(id).unwrap().state, CallState::Clearing as i32);
        let updates = calls
            .poll(&mut store, &queue, &[a], 2 + CLEAR_TIMEOUT_SLOTS)
            .unwrap();
        assert!(updates[0].finished);
        assert_eq!(store.call(id).unwrap().state, CallState::Ended as i32);
    }

    #[test]
    fn answered_capture_is_bounded_and_repeated_connect_does_not_extend_it() {
        let (mut calls, mut store, queue, assignment, id) = setup();
        calls.speech_capture_slots = 400;
        calls.poll(&mut store, &queue, &[assignment], 0).unwrap();
        calls
            .bind(&mut store, assignment, "316010123450001", 1)
            .unwrap();
        let update = calls
            .receive(&mut store, assignment, &[0x83, 7], 2)
            .unwrap()
            .unwrap();
        assert_eq!(update.messages, [vec![3, 0x0F]]);
        assert_eq!(store.call(id).unwrap().state, CallState::Capturing as i32);
        let repeated = calls
            .receive(&mut store, assignment, &[0x83, 7], 100)
            .unwrap()
            .unwrap();
        assert_eq!(repeated.messages, [vec![3, 0x0F]]);
        assert!(
            calls
                .poll(&mut store, &queue, &[assignment], 401)
                .unwrap()
                .is_empty()
        );
        let clearing = calls.poll(&mut store, &queue, &[assignment], 402).unwrap();
        assert_eq!(clearing[0].messages, [vec![3, 0x25, 2, 0x82, 0x90]]);
        let late = calls
            .receive(&mut store, assignment, &[0x83, 7], 403)
            .unwrap()
            .unwrap();
        assert!(late.messages.is_empty());
        assert_eq!(store.call(id).unwrap().state, CallState::Clearing as i32);
        let release = calls
            .receive(&mut store, assignment, &[0x83, 0x2D], 404)
            .unwrap()
            .unwrap();
        assert!(release.finished);
        assert_eq!(store.call(id).unwrap().state, CallState::Ended as i32);
    }

    #[test]
    fn answered_capture_cancellation_clears_and_cannot_be_reopened() {
        let (mut calls, mut store, queue, assignment, id) = setup();
        calls.speech_capture_slots = 400;
        calls.poll(&mut store, &queue, &[assignment], 0).unwrap();
        calls
            .bind(&mut store, assignment, "316010123450001", 1)
            .unwrap();
        calls
            .receive(&mut store, assignment, &[0x83, 7], 2)
            .unwrap();
        store.cancel_call(id).unwrap();
        let clearing = calls.poll(&mut store, &queue, &[assignment], 3).unwrap();
        assert_eq!(clearing[0].messages, [vec![3, 0x25, 2, 0x82, 0x90]]);
        let late = calls
            .receive(&mut store, assignment, &[0x83, 7], 4)
            .unwrap()
            .unwrap();
        assert!(late.messages.is_empty());
        assert_eq!(store.call(id).unwrap().state, CallState::Clearing as i32);
        let timeout = calls
            .poll(&mut store, &queue, &[assignment], 3 + CLEAR_TIMEOUT_SLOTS)
            .unwrap();
        assert!(timeout[0].finished);
        assert_eq!(store.call(id).unwrap().state, CallState::Ended as i32);
    }

    #[test]
    fn answer_is_acknowledged_then_cleared_while_voice_media_is_unavailable() {
        let (mut calls, mut store, queue, a, id) = setup();
        calls.poll(&mut store, &queue, &[a], 0).unwrap();
        calls.bind(&mut store, a, "316010123450001", 1).unwrap();
        let update = calls
            .receive(&mut store, a, &[0x83, 7], 2)
            .unwrap()
            .unwrap();
        assert_eq!(
            update.messages,
            [vec![3, 0x0F], vec![3, 0x25, 2, 0x82, 0xBF]]
        );
        assert_eq!(store.call(id).unwrap().state, CallState::Clearing as i32);
        assert!(
            store
                .call(id)
                .unwrap()
                .detail
                .contains("media is unavailable")
        );
    }
    #[test]
    fn unmatched_number_rings_before_answer_and_transcodes_only_after_connect_ack() {
        for ((mode, cancel_while_ringing, handset_hangup), rate) in [
            (crate::test_audio::PlaybackMode::Once, false, false),
            (crate::test_audio::PlaybackMode::Loop, false, false),
            (crate::test_audio::PlaybackMode::Once, true, false),
            (crate::test_audio::PlaybackMode::Once, true, true),
        ]
        .into_iter()
        .flat_map(|scenario| {
            [crate::VoiceCodec::Vselp8000, crate::VoiceCodec::Vselp4200]
                .map(|rate| (scenario, rate))
        }) {
            let (mut calls, mut store, queue, source, _) = setup();
            calls.test_audio_mode = mode;
            calls.test_audio = Some(
                crate::test_audio::AudioSource::open(Path::new(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../assets/sample-sound.wav"
                )))
                .unwrap(),
            );
            let raw = Setup {
                ies: vec![SetupIe::called_party("555".into(), vec![0x81]).unwrap()],
            }
            .encode(2)
            .unwrap();
            let update = calls
                .receive_session(&mut store, source, Some("316010123450001"), &raw, 1)
                .unwrap()
                .unwrap();
            assert_handset_ringback(&update.messages);
            assert!(update.request_transfer);
            let id = store
                .calls()
                .unwrap()
                .into_iter()
                .find(|call| call.mobile_originated)
                .unwrap()
                .id;
            let mut target = source;
            let channel_identifier = if rate == crate::VoiceCodec::Vselp4200 {
                0x29
            } else {
                0x19
            };
            target.channel = crate::control::DedicatedChannel {
                channel: dimrs_l2::ChannelIdTable::UsIden
                    .decode(channel_identifier)
                    .unwrap(),
                channel_identifier,
            };
            target.channel_type = dimrs_l3::ie::ChannelType::TchSingleUser;
            calls.transferred(source, target);
            let tx = crate::traffic::TrafficTx::new();
            let speech = tx.speech_queue();
            calls.poll_audio(&speech, 2).unwrap();
            assert_eq!(speech.counts(), (0, 0));
            let updates = calls.poll(&mut store, &queue, &[target], 3).unwrap();
            assert!(updates.is_empty());
            assert_eq!(store.call(id).unwrap().state, CallState::Ringing as i32);
            calls.poll_audio(&speech, 4).unwrap();
            assert_eq!(speech.counts(), (0, 0));
            if cancel_while_ringing {
                let updates = if handset_hangup {
                    let disconnect = NetworkCallMessage::Disconnect {
                        cause: CAUSE_NORMAL_CLEARING,
                    }
                    .encode(2)
                    .unwrap();
                    vec![
                        calls
                            .receive(&mut store, target, &disconnect, 4)
                            .unwrap()
                            .unwrap(),
                    ]
                } else {
                    store.cancel_call(id).unwrap();
                    calls.poll(&mut store, &queue, &[target], 4).unwrap()
                };
                let DcchL3Body::CallControl(message) =
                    DcchL3Message::parse(&updates[0].messages[0]).unwrap().body
                else {
                    panic!("expected disconnect")
                };
                assert_eq!(
                    message.kind,
                    if handset_hangup {
                        CallControlKind::Release
                    } else {
                        CallControlKind::Disconnect
                    }
                );
                let updates = calls
                    .poll(&mut store, &queue, &[target], 1 + TEST_RINGBACK_SLOTS)
                    .unwrap();
                assert!(updates.iter().all(|update| update.messages.is_empty()));
                calls.poll_audio(&speech, 1 + TEST_RINGBACK_SLOTS).unwrap();
                assert_eq!(speech.counts(), (0, 0));
                continue;
            }
            assert!(
                calls
                    .poll(&mut store, &queue, &[target], 1 + TEST_RINGBACK_SLOTS - 1)
                    .unwrap()
                    .is_empty()
            );
            let updates = calls
                .poll(&mut store, &queue, &[target], 1 + TEST_RINGBACK_SLOTS)
                .unwrap();
            assert_eq!(updates[0].messages, [vec![0xA3, 0x07]]);
            calls
                .receive(&mut store, target, &[0x23, 0x0F], 4 + TEST_RINGBACK_SLOTS)
                .unwrap()
                .unwrap();
            assert_eq!(store.call(id).unwrap().state, CallState::Connected as i32);
            if mode == crate::test_audio::PlaybackMode::Loop {
                assert_eq!(calls.jobs[&id].deadline, NO_DEADLINE);
            }
            calls.poll_audio(&speech, 5 + TEST_RINGBACK_SLOTS).unwrap();
            assert_eq!(speech.counts(), (3, 0));
            calls.poll_audio(&speech, 5 + TEST_RINGBACK_SLOTS).unwrap();
            assert_eq!(speech.counts(), (3, 0));
            for _ in 0..3 {
                assert!(tx.forwarded(target, 6 + TEST_RINGBACK_SLOTS).is_some());
            }
            calls.poll_audio(&speech, 7 + TEST_RINGBACK_SLOTS).unwrap();
            assert_eq!(speech.counts(), (6, 3));
            store.cancel_call(id).unwrap();
            calls
                .poll(&mut store, &queue, &[target], 8 + TEST_RINGBACK_SLOTS)
                .unwrap();
            for _ in 0..3 {
                assert!(tx.forwarded(target, 9 + TEST_RINGBACK_SLOTS).is_some());
            }
            calls.poll_audio(&speech, 9 + TEST_RINGBACK_SLOTS).unwrap();
            assert_eq!(speech.counts(), (6, 6));
        }
    }

    #[test]
    fn speech_capture_connects_after_transfer_and_clears_after_the_acknowledged_interval() {
        let (mut calls, mut store, queue, source, _) = setup();
        calls.speech_capture_slots = 400;
        let raw = Setup {
            ies: vec![SetupIe::called_party("555".into(), vec![0x81]).unwrap()],
        }
        .encode(2)
        .unwrap();
        calls
            .receive_session(&mut store, source, Some("316010123450001"), &raw, 1)
            .unwrap()
            .unwrap();
        let id = store
            .calls()
            .unwrap()
            .into_iter()
            .find(|call| call.mobile_originated)
            .unwrap()
            .id;
        assert!(
            calls
                .poll(&mut store, &queue, &[source], 2)
                .unwrap()
                .is_empty()
        );
        let mut target = source;
        target.channel.channel_identifier = 0x19;
        calls.transferred(source, target);
        let updates = calls.poll(&mut store, &queue, &[target], 3).unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].assignment, target);
        assert_eq!(updates[0].messages, [vec![0xA3, 0x07]]);
        assert!(!updates[0].finished);
        assert!(
            calls
                .poll(&mut store, &queue, &[target], 4)
                .unwrap()
                .is_empty()
        );
        assert!(
            calls
                .receive(&mut store, target, &[0x33, 0x0F], 5)
                .unwrap()
                .is_none()
        );
        calls
            .receive(&mut store, target, &[0x23, 0x0F], 6)
            .unwrap()
            .unwrap();
        let record = store.call(id).unwrap();
        assert_eq!(record.state, CallState::Capturing as i32);
        assert!(record.detail.contains("Downlink audio is unavailable"));
        assert!(
            calls
                .receive(&mut store, target, &[0x23, 0x0F], 100)
                .unwrap()
                .is_none()
        );
        assert!(
            calls
                .poll(&mut store, &queue, &[target], 405)
                .unwrap()
                .is_empty()
        );
        let updates = calls.poll(&mut store, &queue, &[target], 406).unwrap();
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].messages, [vec![0xA3, 0x25, 2, 0x82, 0x90]]);
        assert_eq!(
            store.call(id).unwrap().detail,
            "Uplink speech capture interval complete"
        );
        let update = calls
            .receive(&mut store, target, &[0x23, 0x2D], 407)
            .unwrap()
            .unwrap();
        assert!(update.finished);
        assert_eq!(update.messages, [vec![0xA3, 0x2A]]);
        assert_eq!(store.call(id).unwrap().state, CallState::Ended as i32);
    }

    #[test]
    fn speech_capture_connect_ack_timeout_and_cancellation_release_the_call() {
        for cancel in [false, true] {
            let (mut calls, mut store, queue, source, _) = setup();
            calls.speech_capture_slots = 400;
            let raw = Setup {
                ies: vec![SetupIe::called_party("555".into(), vec![0x81]).unwrap()],
            }
            .encode(2)
            .unwrap();
            calls
                .receive_session(&mut store, source, Some("316010123450001"), &raw, 1)
                .unwrap()
                .unwrap();
            let id = store
                .calls()
                .unwrap()
                .into_iter()
                .find(|call| call.mobile_originated)
                .unwrap()
                .id;
            let mut target = source;
            target.channel.channel_identifier = 0x19;
            calls.transferred(source, target);
            if cancel {
                store.cancel_call(id).unwrap();
            }
            let updates = calls.poll(&mut store, &queue, &[target], 3).unwrap();
            assert_eq!(updates.len(), 1);
            if cancel {
                assert_eq!(updates[0].messages, [vec![0xA3, 0x25, 2, 0x82, 0x90]]);
            } else {
                assert_eq!(updates[0].messages, [vec![0xA3, 0x07]]);
                assert!(
                    calls
                        .receive(
                            &mut store,
                            target,
                            &[0x23, 0x0F],
                            3 + CONNECT_ACK_TIMEOUT_SLOTS
                        )
                        .unwrap()
                        .is_none()
                );
                let updates = calls
                    .poll(&mut store, &queue, &[target], 3 + CONNECT_ACK_TIMEOUT_SLOTS)
                    .unwrap();
                assert_eq!(updates[0].messages, [vec![0xA3, 0x25, 2, 0x82, 0x93]]);
                assert_eq!(
                    store.call(id).unwrap().detail,
                    "Handset did not acknowledge CONNECT"
                );
            }
            assert_eq!(store.call(id).unwrap().state, CallState::Clearing as i32);
            let update = calls
                .receive(&mut store, target, &[0x23, 0x0F], 204)
                .unwrap();
            assert!(update.is_none());
            assert_eq!(store.call(id).unwrap().state, CallState::Clearing as i32);
        }
    }

    #[test]
    fn speech_capture_is_disabled_by_default_after_transfer() {
        let (mut calls, mut store, queue, source, _) = setup();
        let raw = Setup {
            ies: vec![SetupIe::called_party("555".into(), vec![0x81]).unwrap()],
        }
        .encode(2)
        .unwrap();
        calls
            .receive_session(&mut store, source, Some("316010123450001"), &raw, 1)
            .unwrap()
            .unwrap();
        let mut target = source;
        target.channel.channel_identifier = 0x19;
        calls.transferred(source, target);
        assert!(
            calls
                .poll(&mut store, &queue, &[target], 3)
                .unwrap()
                .is_empty()
        );
    }
}
