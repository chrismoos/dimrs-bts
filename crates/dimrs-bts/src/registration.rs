//! US DCCH contention echo, stop-and-wait delivery, and MM registration (STD-32 §4.4.3.4).

use std::collections::{HashMap, VecDeque};

use dimrs_coding::dcch::DCCH_OCTETS;
use dimrs_l2::dcch_frame::{DCCH_MAX_PAYLOAD_OCTETS, SAPI_SIGNALLING};
use dimrs_l2::{DcchControl, DcchFrame, DcchFrameOutcome, DcchLink};
use dimrs_l3::ie::NetworkCode;
use dimrs_l3::registration::{self as wire, DispatchAccept, DispatchRequest, MobileIdentity};

use crate::control::{Assignment, TrafficTransfer};
use crate::dedicated::DedicatedQueue;
use crate::operations::{
    Hub,
    ledger::{Admission, Ledger},
    proto,
    telemetry::Telemetry,
};
use crate::{BtsConfig, BtsError};

const SEQUENCE_MODULUS: u8 = 8;
const ECHO_CONTROL: u8 = 0xC4;
const RECEIVE_READY: u8 = 0x80;
const RECEIVE_SEQUENCE_MASK: u8 = 0x0F;
const MORE_BIT: u8 = 0x80;
const CONTROL_NS_SHIFT: u32 = 4;
const PROTOCOL_DISCRIMINATOR_MASK: u8 = 0x0F;
const MM_TYPE_MASK: u8 = 0x3F;
const MM_ID_IMSI: u8 = 1;
const MM_ID_IMEI: u8 = 2;
const REJECT_ILLEGAL_MS: u8 = 3;
const RELEASE_GRACE_SLOTS: u64 = 24;
const RR_PD: u8 = 0x06;
const RR_CAUSE_NORMAL: u8 = 0;
const MAX_OUTBOUND_MESSAGES: usize = 8;
const CM_SERVICE_ACCEPT: u8 = 0x21;
const CM_SERVICE_REJECT: u8 = 0x22;
const REJECT_IMSI_UNKNOWN: u8 = 4;
const REJECT_SERVICE_UNSUPPORTED: u8 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Identity,
    EquipmentIdentity,
    Accept,
    Reject,
    Release,
    ServiceAccept,
    ServiceReject,
    Call,
    CallRelease,
    Transfer,
}
struct Outbound {
    bytes: Vec<u8>,
    offset: usize,
    purpose: Purpose,
}
struct Pending {
    frame: DcchFrame,
    expected_nr: u8,
    deadline: u64,
    retries: u8,
    final_segment: bool,
    purpose: Purpose,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Request,
    Identity,
    EquipmentIdentity { deadline: u64 },
    Accept,
    Complete { deadline: u64 },
    Release { deadline: u64 },
    Service { deadline: u64 },
    Transfer { deadline: u64, retire_source: bool },
}
struct Session {
    assignment: Assignment,
    link: DcchLink,
    rx_nr: u8,
    tx_ns: u8,
    initial: Option<DcchFrame>,
    link_confirmed: bool,
    out: VecDeque<Outbound>,
    pending: Option<Pending>,
    phase: Phase,
    service: proto::RegistrationService,
    us_format: bool,
    record: Option<proto::Registration>,
    service_imsi: Option<String>,
    mobile_originated: bool,
    equipment_identity_known: bool,
}
impl Session {
    fn new(assignment: Assignment) -> Self {
        Self {
            assignment,
            link: DcchLink::new(),
            rx_nr: 0,
            tx_ns: 0,
            initial: None,
            link_confirmed: false,
            out: VecDeque::new(),
            pending: None,
            phase: Phase::Request,
            service: proto::RegistrationService::Unspecified,
            us_format: true,
            record: None,
            service_imsi: None,
            mobile_originated: false,
            equipment_identity_known: false,
        }
    }
}

pub(crate) struct RegistrationController {
    config: BtsConfig,
    queue: DedicatedQueue,
    sessions: HashMap<u8, Session>,
    hub: Option<Hub>,
    ledger: Ledger,
    sms: crate::sms::SmsController,
    calls: crate::calls::CallController,
    transfer_requests: Vec<Assignment>,
    prepared_transfers: Vec<TrafficTransfer>,
    cancelled_transfers: Vec<TrafficTransfer>,
}
impl RegistrationController {
    pub fn new(
        config: &BtsConfig,
        queue: DedicatedQueue,
        hub: Option<Hub>,
    ) -> Result<Self, BtsError> {
        let ledger = match &hub {
            Some(hub) => hub.take_ledger(config)?,
            None => Ledger::detached(),
        };
        let run = hub.as_ref().map_or_else(
            || format!("{}-{}", crate::operations::unix_ms(), std::process::id()),
            |hub| (*hub.run_id).clone(),
        );
        let network = format!(
            "{:03}-{:0width$}",
            config.cell.mcc,
            config.cell.ndc,
            width = usize::from(config.cell.ndc_digits)
        );
        let calls = crate::calls::CallController::new(
            run.clone(),
            network.clone(),
            config.calls.speech_capture_seconds,
        )
        .with_test_audio(
            config
                .calls
                .unmatched_number_audio
                .as_deref()
                .map(crate::test_audio::AudioSource::open)
                .transpose()?,
            if config.calls.unmatched_number_audio_loop {
                crate::test_audio::PlaybackMode::Loop
            } else {
                crate::test_audio::PlaybackMode::Once
            },
        );
        let sms = crate::sms::SmsController::new(queue.clone(), run, network);
        Ok(Self {
            calls,
            transfer_requests: Vec::new(),
            prepared_transfers: Vec::new(),
            cancelled_transfers: Vec::new(),
            sms,
            config: config.clone(),
            queue,
            sessions: HashMap::new(),
            hub,
            ledger,
        })
    }
    pub(crate) fn ledger_mut(&mut self) -> &mut Ledger {
        &mut self.ledger
    }
    pub fn with_sip(mut self, gateway: Option<crate::sip::Gateway>) -> Self {
        self.calls = self.calls.with_sip(gateway);
        self
    }
    pub fn has_sip_audio(&self, assignment: Assignment) -> bool {
        self.calls.has_sip_audio(assignment)
    }
    pub fn receive_sip_audio(&self, assignment: Assignment, frames: crate::sip::SpeechFrames) {
        self.calls.receive_sip_audio(assignment, frames);
    }
    pub fn renew_dispatch(
        &mut self,
        request: dimrs_l3::renewal::RegistrationRenewal,
    ) -> Result<bool, BtsError> {
        if !self.config.registration.enabled {
            return Ok(false);
        }
        let run = self.ledger.run().to_owned();
        Ok(self
            .ledger
            .renew_dispatch_registration(&self.config, request, &run)?)
    }
    pub fn assigned(&mut self, assignment: Assignment) -> Result<(), BtsError> {
        if !self.config.registration.enabled {
            return Ok(());
        }
        if !self.queue.install(assignment) {
            return Err(BtsError::ControlQueueFull);
        }
        self.sessions.insert(
            assignment.channel.channel_identifier,
            Session::new(assignment),
        );
        Ok(())
    }
    fn send_frame(&self, assignment: Assignment, frame: DcchFrame) -> Result<(), BtsError> {
        if !self.queue.frame(assignment, frame) {
            return Err(BtsError::ControlQueueFull);
        }
        Ok(())
    }
    fn status(
        &mut self,
        session: &mut Session,
        state: proto::RegistrationState,
        detail: &str,
    ) -> Result<(), BtsError> {
        if let Some(record) = session.record.as_mut() {
            record.state = state as i32;
            record.detail = detail.into();
            record.unix_ms = crate::operations::unix_ms();
            if let Some(hub) = &self.hub {
                record.run_id = (*hub.run_id).clone();
                record.session_id = hub.session(&session.assignment);
            }
            self.ledger.registration(record)?;
            log::info!(
                "registration: identity={} service={:?} state={state:?} detail={detail}",
                record.identity,
                session.service
            );
        }
        Ok(())
    }
    fn admit(&mut self, identity: &MobileIdentity) -> Result<Admission, BtsError> {
        Ok(self.ledger.admit_registration(&self.config, identity)?)
    }
    pub(crate) fn detach(
        &mut self,
        identity: &MobileIdentity,
        service: proto::RegistrationService,
    ) -> Result<(), BtsError> {
        let network = crate::operations::ledger::network_code(&self.config);
        let run = self.ledger.run().to_owned();
        let changed = self
            .ledger
            .detach_registration(&network, identity, service, &run)?;
        log::info!(
            "Handset detach: identity={identity:?} service={service:?} registrations_changed={changed}"
        );
        Ok(())
    }
    fn enqueue(
        &self,
        session: &mut Session,
        bytes: Vec<u8>,
        purpose: Purpose,
    ) -> Result<(), BtsError> {
        // One session's backlog drops its newest message. The procedure's own timers recover,
        // and the cell keeps running for every other mobile.
        if session.out.len() >= MAX_OUTBOUND_MESSAGES {
            log::warn!(
                "Dedicated channel message dropped: channel={} queued={} purpose={purpose:?}",
                session.assignment.channel.channel_identifier,
                session.out.len()
            );
            return Ok(());
        }
        session.out.push_back(Outbound {
            bytes,
            offset: 0,
            purpose,
        });
        Ok(())
    }
    fn transmit_next(&self, session: &mut Session, now: u64) -> Result<(), BtsError> {
        if session.pending.is_some() {
            return Ok(());
        }
        let Some(message) = session.out.front_mut() else {
            return Ok(());
        };
        let capacity =
            if session.assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser {
                crate::traffic::CONTROL_PAYLOAD_OCTETS
            } else {
                DCCH_MAX_PAYLOAD_OCTETS
            };
        let end = (message.offset + capacity).min(message.bytes.len());
        let final_segment = end == message.bytes.len();
        let mut octets = [0; DCCH_OCTETS];
        octets[0] = (session.tx_ns << CONTROL_NS_SHIFT) | session.rx_nr;
        octets[1] = (end - message.offset) as u8 | if final_segment { 0 } else { MORE_BIT };
        octets[2..2 + end - message.offset].copy_from_slice(&message.bytes[message.offset..end]);
        let frame = DcchFrame::from_octets(SAPI_SIGNALLING, octets);
        if message.purpose == Purpose::Transfer
            && final_segment
            && matches!(
                session.phase,
                Phase::Transfer {
                    retire_source: true,
                    ..
                }
            )
        {
            if !self.queue.transfer_frame(session.assignment, frame) {
                return Err(BtsError::ControlQueueFull);
            }
        } else {
            self.send_frame(session.assignment, frame)?;
        }
        session.pending = Some(Pending {
            frame,
            expected_nr: (session.tx_ns + 1) % SEQUENCE_MODULUS,
            deadline: now + self.acknowledgement_slots(),
            retries: 0,
            final_segment,
            purpose: message.purpose,
        });
        message.offset = end;
        Ok(())
    }
    fn acknowledgement_slots(&self) -> u64 {
        crate::protocol::REGISTRATION_ACK_TIMEOUT_MS.div_ceil(crate::config::SLOT_PERIOD_MS)
    }
    fn completion_slots(&self) -> u64 {
        crate::protocol::REGISTRATION_COMPLETION_TIMEOUT_MS.div_ceil(crate::config::SLOT_PERIOD_MS)
    }
    fn ready(&self, session: &mut Session) -> Result<(), BtsError> {
        if let Some(pending) = &mut session.pending {
            let mut octets = *pending.frame.octets();
            octets[0] = (octets[0] & !RECEIVE_SEQUENCE_MASK) | session.rx_nr;
            pending.frame = DcchFrame::from_octets(SAPI_SIGNALLING, octets);
            return self.send_frame(session.assignment, pending.frame);
        }
        let mut octets = [0; DCCH_OCTETS];
        octets[0] = RECEIVE_READY | session.rx_nr;
        self.send_frame(
            session.assignment,
            DcchFrame::from_octets(SAPI_SIGNALLING, octets),
        )
    }
    /// Returns whether a Receive Ready was queued.
    fn ack(&mut self, session: &mut Session, nr: u8, now: u64) -> Result<bool, BtsError> {
        if !session
            .pending
            .as_ref()
            .is_some_and(|pending| pending.expected_nr == nr)
        {
            return Ok(false);
        }
        let pending = session.pending.take().expect("acknowledged frame exists");
        if !self.queue.acknowledge(session.assignment, pending.frame) {
            return Err(BtsError::ControlQueueFull);
        }
        session.link_confirmed = true;
        session.tx_ns = nr;
        if pending.final_segment {
            session.out.pop_front();
            match pending.purpose {
                Purpose::Accept => {
                    self.status(
                        session,
                        proto::RegistrationState::AcceptSent,
                        "acceptance acknowledged by handset L2",
                    )?;
                    session.phase = Phase::Complete {
                        deadline: now + self.completion_slots(),
                    };
                }
                Purpose::Reject | Purpose::Release => {
                    session.phase = Phase::Release {
                        deadline: now + RELEASE_GRACE_SLOTS,
                    }
                }
                Purpose::ServiceReject => {
                    self.enqueue(
                        session,
                        dimrs_l3::dcch::ChannelRelease {
                            cause: RR_CAUSE_NORMAL,
                            options: Vec::new(),
                        }
                        .encode(),
                        Purpose::Release,
                    )?;
                }
                Purpose::ServiceAccept => {
                    if !matches!(session.phase, Phase::Transfer { .. }) {
                        session.phase = Phase::Service {
                            deadline: session.assignment.expires_at_slot,
                        };
                    }
                    if let Some(imsi) = &session.service_imsi
                        && !session.mobile_originated
                    {
                        self.sms.bind(session.assignment, imsi.clone(), now);
                    }
                }
                Purpose::CallRelease => {
                    self.enqueue(
                        session,
                        dimrs_l3::dcch::ChannelRelease {
                            cause: RR_CAUSE_NORMAL,
                            options: Vec::new(),
                        }
                        .encode(),
                        Purpose::Release,
                    )?;
                    session.phase = Phase::Release {
                        deadline: session.assignment.expires_at_slot,
                    };
                }
                Purpose::Identity
                | Purpose::EquipmentIdentity
                | Purpose::Call
                | Purpose::Transfer => {}
            }
        }
        let ready = session.out.is_empty();
        if ready {
            self.ready(session)?;
        }
        self.transmit_next(session, now)?;
        Ok(ready)
    }
    pub fn receive(
        &mut self,
        assignment: Assignment,
        frame: DcchFrame,
        now: u64,
    ) -> Result<(), BtsError> {
        if usize::from(frame.length) > DCCH_MAX_PAYLOAD_OCTETS {
            return Ok(());
        }
        if frame.sapi == dimrs_l2::dcch_frame::SAPI_SMS {
            let sms = &mut self.sms;
            return sms.receive(&mut self.ledger, assignment, frame, now);
        }
        if frame.sapi != SAPI_SIGNALLING {
            return Ok(());
        }
        let id = assignment.channel.channel_identifier;
        let Some(mut session) = self.sessions.remove(&id) else {
            return Ok(());
        };
        if session.assignment != assignment {
            self.sessions.insert(id, session);
            return Ok(());
        }
        let result = (|| -> Result<(), BtsError> {
            match frame.control {
                DcchControl::ReceiveReady { nr } => {
                    self.ack(&mut session, nr, now)?;
                }
                DcchControl::Idle => {}
                DcchControl::Establish | DcchControl::Echo => {
                    if frame.control == DcchControl::Establish
                        && frame.payload().is_empty()
                        && matches!(session.phase, Phase::Transfer { .. })
                        && session
                            .initial
                            .as_ref()
                            .is_some_and(|initial| !initial.payload().is_empty())
                    {
                        log::info!(
                            "Handset reestablishes old control link after transfer: channel={id}"
                        );
                        self.release_transfers(assignment)?;
                        if !self.queue.install(assignment) {
                            return Err(BtsError::ControlQueueFull);
                        }
                        session.initial = Some(frame);
                        session.pending = None;
                        session.out.clear();
                        session.link = DcchLink::new();
                        session.rx_nr = 0;
                        session.tx_ns = 0;
                        session.link_confirmed = false;
                    }
                    if session.initial.is_some() {
                        if !session.link_confirmed
                            && session
                                .initial
                                .as_ref()
                                .is_some_and(|initial| initial.payload() == frame.payload())
                        {
                            let mut echoed = *frame.octets();
                            echoed[0] = ECHO_CONTROL;
                            self.send_frame(
                                assignment,
                                DcchFrame::from_octets(frame.sapi, echoed),
                            )?;
                            if let Some(pending) = &session.pending {
                                self.send_frame(assignment, pending.frame)?;
                            }
                        }
                    } else {
                        session.initial = Some(frame);
                        let mut echoed = *frame.octets();
                        echoed[0] = ECHO_CONTROL;
                        self.send_frame(assignment, DcchFrame::from_octets(frame.sapi, echoed))?;
                        if let DcchFrameOutcome::Message(message) = session.link.push(&frame)? {
                            let bytes = message.octets.to_vec();
                            self.message(&mut session, &bytes, now)?;
                        }
                    }
                }
                DcchControl::Information { ns, nr } => {
                    if session.initial.is_none() && session.phase == Phase::Request {
                        session.initial = Some(frame);
                        let mut echoed = *frame.octets();
                        echoed[0] = ECHO_CONTROL;
                        self.send_frame(assignment, DcchFrame::from_octets(frame.sapi, echoed))?;
                    }
                    if ns == session.rx_nr {
                        session.rx_nr = (session.rx_nr + 1) % SEQUENCE_MODULUS;
                        let bytes = match session.link.push(&frame)? {
                            DcchFrameOutcome::Message(message) => Some(message.octets.to_vec()),
                            _ => None,
                        };
                        if !self.ack(&mut session, nr, now)? {
                            self.ready(&mut session)?;
                        }
                        if let Some(bytes) = bytes {
                            self.message(&mut session, &bytes, now)?;
                        }
                    } else {
                        self.ack(&mut session, nr, now)?;
                        self.ready(&mut session)?;
                    }
                }
            }
            self.transmit_next(&mut session, now)
        })();
        self.sessions.insert(id, session);
        match result {
            Err(BtsError::L3(error)) => {
                log::warn!("registration malformed MM: channel={id} error={error}");
                Ok(())
            }
            Err(BtsError::L2(error)) => {
                log::warn!("registration malformed DCCH: channel={id} error={error}");
                self.sessions
                    .get_mut(&id)
                    .expect("session was restored")
                    .link = DcchLink::new();
                Ok(())
            }
            result => result,
        }
    }
    fn message(&mut self, session: &mut Session, raw: &[u8], now: u64) -> Result<(), BtsError> {
        if matches!(session.phase, Phase::Transfer { .. })
            && let dimrs_l3::DcchL3Body::AssignmentFailure { cause, .. } =
                dimrs_l3::DcchL3Message::parse(raw)?.body
        {
            log::warn!(
                "Handset assignment failure: channel={} rf_cause={cause:#04X}",
                session.assignment.channel.channel_identifier
            );
            let retry =
                self.calls
                    .assignment_failed(&mut self.ledger, session.assignment, cause)?;
            self.release_transfers(session.assignment)?;
            if retry {
                session.pending = None;
                session.phase = Phase::Service {
                    deadline: session.assignment.expires_at_slot,
                };
                self.transfer_requests.push(session.assignment);
                return self.transmit_next(session, now);
            }
            session.pending = None;
            session.out.clear();
            self.enqueue(
                session,
                dimrs_l3::dcch::ChannelRelease {
                    cause: RR_CAUSE_NORMAL,
                    options: Vec::new(),
                }
                .encode(),
                Purpose::Release,
            )?;
            session.phase = Phase::Release {
                deadline: now + RELEASE_GRACE_SLOTS,
            };
            return self.transmit_next(session, now);
        }
        if raw.first().is_some_and(|first| {
            first & PROTOCOL_DISCRIMINATOR_MASK
                == dimrs_l3::ProtocolDiscriminator::CallControl.wire()
        }) {
            let originator = if session.mobile_originated {
                session.service_imsi.as_deref()
            } else {
                None
            };
            let update = self.calls.receive_session(
                &mut self.ledger,
                session.assignment,
                originator,
                raw,
                now,
            )?;
            if let Some(update) = update {
                self.apply_call_update(session, update, now)?;
            }
            return Ok(());
        }
        if raw.len() >= 2
            && raw[0] & PROTOCOL_DISCRIMINATOR_MASK == RR_PD
            && raw[1] & MM_TYPE_MASK == dimrs_l3::dcch::RR_PAGE_RESPONSE
            && let dimrs_l3::DcchL3Body::PageResponse(response) =
                dimrs_l3::DcchL3Message::parse(raw)?.body
        {
            return self.service_connection(session, response.mobile_identity, None, now);
        }
        if wire::mm_type(raw) == Some(dimrs_l3::dcch::MM_CM_SERVICE_REQUEST)
            && let dimrs_l3::DcchL3Body::CmServiceRequest(request) =
                dimrs_l3::DcchL3Message::parse(raw)?.body
        {
            return self.service_connection(
                session,
                request.mobile_identity,
                Some(request.service),
                now,
            );
        }
        let Some(mt) = wire::mm_type(raw) else {
            return Ok(());
        };
        if mt == wire::IMSI_DETACH_INDICATION {
            let request = wire::ImsiDetachIndication::parse(raw)?;
            self.detach(&request.identity, proto::RegistrationService::Interconnect)?;
            session.record = None;
            session.pending = None;
            session.out.clear();
            self.enqueue(
                session,
                dimrs_l3::dcch::ChannelRelease {
                    cause: RR_CAUSE_NORMAL,
                    options: Vec::new(),
                }
                .encode(),
                Purpose::Release,
            )?;
            session.phase = Phase::Release {
                deadline: session.assignment.expires_at_slot,
            };
            return self.transmit_next(session, now);
        }
        if matches!(
            mt,
            wire::US_REGISTRATION_REQUEST | wire::STD_REGISTRATION_REQUEST
        ) {
            let request = match DispatchRequest::parse(raw) {
                Ok(request) => request,
                Err(error) => {
                    log::warn!("registration request malformed: {error}");
                    return Ok(());
                }
            };
            if session.phase != Phase::Request {
                return Ok(());
            }
            session.service = proto::RegistrationService::Dispatch;
            session.us_format = request.us_format;
            self.identity(session, request.identity, now)?;
        } else if mt & MM_TYPE_MASK == wire::LOCATION_UPDATE_REQUEST {
            if session.phase != Phase::Request {
                return Ok(());
            }
            let identity = wire::LocationUpdateRequest::parse(raw)?.identity;
            session.service = proto::RegistrationService::Interconnect;
            self.identity(session, identity, now)?;
        } else if mt & MM_TYPE_MASK == wire::IDENTITY_RESPONSE
            && matches!(session.phase, Phase::EquipmentIdentity { .. })
        {
            if let MobileIdentity::Imei(imei) = wire::identity_response(raw)? {
                self.store_equipment(session, &imei)?;
                session.equipment_identity_known = true;
                self.finish_registration(session, now)?;
            }
        } else if mt & MM_TYPE_MASK == wire::IDENTITY_RESPONSE && session.phase == Phase::Identity {
            let identity = wire::identity_response(raw)?;
            self.identity(session, identity, now)?;
        } else if matches!(
            mt,
            wire::US_REGISTRATION_COMPLETE
                | wire::STD_REGISTRATION_COMPLETE
                | wire::TMSI_REALLOCATION_COMPLETE
        ) && raw.len() == 2
            && matches!(session.phase, Phase::Complete { .. })
        {
            self.complete(session, now, "MM registration completion received")?;
        }
        Ok(())
    }
    fn service_connection(
        &mut self,
        session: &mut Session,
        identity: dimrs_l3::dcch::DcchMobileIdentity,
        service: Option<dimrs_l3::dcch::ServiceType>,
        now: u64,
    ) -> Result<(), BtsError> {
        if session.phase != Phase::Request {
            return Ok(());
        }
        let identity = identity.registration_identity()?;
        let Admission::Allowed(record) = self.admit(&identity)? else {
            self.enqueue(
                session,
                vec![wire::MM_PD, CM_SERVICE_REJECT, REJECT_IMSI_UNKNOWN],
                Purpose::ServiceReject,
            )?;
            session.phase = Phase::Release {
                deadline: session.assignment.expires_at_slot,
            };
            return self.transmit_next(session, now);
        };
        if service.is_some_and(|service| {
            !matches!(
                service,
                dimrs_l3::dcch::ServiceType::Sms
                    | dimrs_l3::dcch::ServiceType::MobileOriginatedCall
            )
        }) {
            log::warn!(
                "CM service unavailable: identity={} service={service:?}",
                record.imsi
            );
            self.enqueue(
                session,
                vec![wire::MM_PD, CM_SERVICE_REJECT, REJECT_SERVICE_UNSUPPORTED],
                Purpose::ServiceReject,
            )?;
            session.phase = Phase::Release {
                deadline: session.assignment.expires_at_slot,
            };
            return self.transmit_next(session, now);
        }
        session.mobile_originated =
            service == Some(dimrs_l3::dcch::ServiceType::MobileOriginatedCall);
        session.service_imsi = Some(record.imsi.clone());
        session.phase = Phase::Service {
            deadline: session.assignment.expires_at_slot,
        };
        if service.is_some() {
            self.enqueue(
                session,
                vec![wire::MM_PD, CM_SERVICE_ACCEPT],
                Purpose::ServiceAccept,
            )?;
        } else {
            let setup = self
                .calls
                .bind(&mut self.ledger, session.assignment, &record.imsi, now)?;
            if let Some(setup) = setup {
                self.enqueue(session, setup, Purpose::Call)?;
            } else {
                self.sms.bind(session.assignment, record.imsi, now);
            }
        }
        self.transmit_next(session, now)
    }
    fn apply_call_update(
        &mut self,
        session: &mut Session,
        update: crate::calls::CallUpdate,
        now: u64,
    ) -> Result<(), BtsError> {
        if update.request_transfer {
            self.transfer_requests.push(session.assignment);
        }
        let total = update.messages.len();
        for (index, bytes) in update.messages.into_iter().enumerate() {
            let purpose = if update.finished && index + 1 == total {
                Purpose::CallRelease
            } else {
                Purpose::Call
            };
            self.enqueue(session, bytes, purpose)?;
        }
        if update.finished && total == 0 {
            session.pending = None;
            session.out.clear();
            self.enqueue(
                session,
                dimrs_l3::dcch::ChannelRelease {
                    cause: RR_CAUSE_NORMAL,
                    options: Vec::new(),
                }
                .encode(),
                Purpose::Release,
            )?;
            session.phase = Phase::Release {
                deadline: session.assignment.expires_at_slot,
            };
        }
        self.transmit_next(session, now)
    }
    /// Whether the mobile has not yet established the DCCH it was assigned.
    pub fn in_request(&self, assignment: Assignment) -> bool {
        self.sessions
            .get(&assignment.channel.channel_identifier)
            .is_some_and(|session| {
                session.assignment == assignment
                    && matches!(session.phase, Phase::Request)
                    && !session.link_confirmed
            })
    }

    pub fn take_cancelled_transfers(&mut self) -> Vec<TrafficTransfer> {
        std::mem::take(&mut self.cancelled_transfers)
    }
    pub fn pending_transfer_requests(&mut self) -> Vec<Assignment> {
        self.transfer_requests.retain(|source| {
            self.sessions
                .get(&source.channel.channel_identifier)
                .is_some_and(|session| {
                    session.assignment == *source && matches!(session.phase, Phase::Service { .. })
                })
                && self.calls.awaiting_transfer(*source)
        });
        self.transfer_requests.clone()
    }

    pub fn prepare_transfer(
        &mut self,
        transfer: TrafficTransfer,
        now: u64,
    ) -> Result<bool, BtsError> {
        let id = transfer.source.channel.channel_identifier;
        let Some(mut session) = self.sessions.remove(&id) else {
            return Ok(false);
        };
        let result = (|| {
            if session.assignment != transfer.source {
                return Ok(false);
            }
            let information = self.config.tcch_system_information()?.encode()?;
            if !self.queue.tcch(transfer.target, &information)? {
                return Err(BtsError::ControlQueueFull);
            }
            let message = dimrs_l3::dcch::AssignmentCommand {
                channel_type: transfer.target.channel_type.wire(),
                carrier: transfer.target.carrier,
                channel_identifier: transfer.target.channel.channel_identifier,
                option: Vec::new(),
            }
            .encode()?;
            log::info!(
                "Call assignment: source={:#04X} target={:#04X} interleave={} offset={} command={:02X?}",
                transfer.source.channel.channel_identifier,
                transfer.target.channel.channel_identifier,
                transfer.target.channel.channel.interleave,
                transfer.target.channel.channel.offset,
                message,
            );
            self.enqueue(&mut session, message, Purpose::Transfer)?;
            session.phase = Phase::Transfer {
                deadline: now + self.completion_slots(),
                retire_source: transfer
                    .source
                    .channel
                    .channel
                    .overlaps(transfer.target.channel.channel),
            };
            self.transfer_requests
                .retain(|source| *source != transfer.source);
            self.prepared_transfers.push(transfer);
            self.transmit_next(&mut session, now)?;
            Ok(true)
        })();
        self.sessions.insert(id, session);
        result
    }

    pub fn activate_transfer(
        &mut self,
        transfer: TrafficTransfer,
        now: u64,
    ) -> Result<bool, BtsError> {
        let source_id = transfer.source.channel.channel_identifier;
        let target_id = transfer.target.channel.channel_identifier;
        if !self.prepared_transfers.contains(&transfer)
            || self.sessions.contains_key(&target_id)
            || !self
                .sessions
                .get(&source_id)
                .is_some_and(|session| session.assignment == transfer.source)
        {
            return Ok(false);
        }
        if !self.queue.release(transfer.source)
            || !self.queue.release(transfer.target)
            || !self.queue.install(transfer.target)
        {
            return Err(BtsError::ControlQueueFull);
        }
        let mut session = self
            .sessions
            .remove(&source_id)
            .expect("source session was checked");
        session.assignment = transfer.target;
        session.link = DcchLink::new();
        session.rx_nr = 0;
        session.tx_ns = 0;
        session.initial = None;
        session.link_confirmed = true;
        session.pending = None;
        // Call messages queued behind the Assignment Command were never sent on the old channel.
        let sent = session
            .out
            .iter()
            .position(|message| message.purpose == Purpose::Transfer)
            .map_or(session.out.len(), |command| command + 1);
        session.out.drain(..sent);
        session
            .out
            .retain(|message| matches!(message.purpose, Purpose::Call | Purpose::CallRelease));
        session.phase = Phase::Service {
            deadline: transfer.target.expires_at_slot,
        };
        self.transmit_next(&mut session, now)?;
        self.sessions.insert(target_id, session);
        self.calls.transferred(transfer.source, transfer.target);
        if let Some(hub) = &self.hub {
            hub.push(Telemetry::Handoff {
                run_id: (*hub.run_id).clone(),
                source: hub.session(&transfer.source),
                target: hub.session(&transfer.target),
            });
        }
        self.prepared_transfers
            .retain(|current| *current != transfer);
        Ok(true)
    }

    fn release_transfers(&mut self, source: Assignment) -> Result<(), BtsError> {
        for transfer in self
            .prepared_transfers
            .iter()
            .filter(|transfer| transfer.source == source)
        {
            if !self.queue.release(transfer.target) {
                return Err(BtsError::ControlQueueFull);
            }
            self.cancelled_transfers.push(*transfer);
        }
        self.prepared_transfers
            .retain(|transfer| transfer.source != source);
        self.transfer_requests.retain(|request| *request != source);
        Ok(())
    }

    pub fn poll_call_audio(
        &mut self,
        queue: &crate::traffic::SpeechQueue,
        now: u64,
    ) -> Result<(), BtsError> {
        self.calls.poll_audio(queue, now)
    }

    pub fn speech_peer(&self, assignment: Assignment) -> Option<Assignment> {
        self.calls.speech_peer(assignment)
    }

    pub fn poll_sms(
        &mut self,
        queue: &crate::downlink::CcchQueue,
        active: &[Assignment],
        now: u64,
    ) -> Result<(), BtsError> {
        let (released, calls) = (
            self.sms.poll(&mut self.ledger, queue, active, now)?,
            self.calls.poll(&mut self.ledger, queue, active, now)?,
        );
        for update in calls {
            let id = update.assignment.channel.channel_identifier;
            if let Some(mut session) = self.sessions.remove(&id) {
                if session.assignment == update.assignment {
                    self.apply_call_update(&mut session, update, now)?;
                }
                self.sessions.insert(id, session);
            }
        }
        for assignment in released {
            let id = assignment.channel.channel_identifier;
            if let Some(mut session) = self.sessions.remove(&id) {
                if active.contains(&assignment) {
                    self.enqueue(
                        &mut session,
                        dimrs_l3::dcch::ChannelRelease {
                            cause: RR_CAUSE_NORMAL,
                            options: Vec::new(),
                        }
                        .encode(),
                        Purpose::Release,
                    )?;
                    session.phase = Phase::Release {
                        deadline: now + RELEASE_GRACE_SLOTS,
                    };
                    self.transmit_next(&mut session, now)?;
                }
                self.sessions.insert(id, session);
            }
        }
        Ok(())
    }
    fn identity(
        &mut self,
        session: &mut Session,
        identity: MobileIdentity,
        now: u64,
    ) -> Result<(), BtsError> {
        match self.admit(&identity)? {
            Admission::IdentityRequired => {
                session.phase = Phase::Identity;
                let kind = if session.service == proto::RegistrationService::Dispatch {
                    MM_ID_IMEI
                } else {
                    MM_ID_IMSI
                };
                self.enqueue(
                    session,
                    wire::RegistrationControl::IdentityRequest {
                        identity_type: kind,
                    }
                    .encode(wire::IDENTITY_REQUEST)?,
                    Purpose::Identity,
                )?;
            }
            Admission::Rejected(reason) => {
                log::warn!("registration rejected: identity={identity:?} reason={reason}");
                let event = proto::Event {
                    unix_ms: crate::operations::unix_ms(),
                    level: proto::EventLevel::Warning as i32,
                    component: "registration".into(),
                    message: format!(
                        "Registration rejected: identity={identity:?} reason={reason}"
                    ),
                    ..Default::default()
                };
                if let Some(hub) = &self.hub {
                    hub.push(Telemetry::Event(event));
                }

                let reject = if session.service == proto::RegistrationService::Interconnect {
                    wire::LOCATION_UPDATE_REJECT
                } else if session.us_format {
                    wire::US_REGISTRATION_REJECT
                } else {
                    wire::REGISTRATION_REJECT
                };
                self.enqueue(
                    session,
                    wire::RegistrationControl::Reject {
                        cause: REJECT_ILLEGAL_MS,
                    }
                    .encode(reject)?,
                    Purpose::Reject,
                )?;
                session.phase = Phase::Release {
                    deadline: now + self.completion_slots(),
                };
            }
            Admission::Allowed(record) => {
                let mut record = *record;
                record.service = session.service as i32;
                session.record = Some(record.clone());
                self.status(
                    session,
                    proto::RegistrationState::Requested,
                    "identity admitted. No authentication performed",
                )?;
                let network = NetworkCode::from_digits(
                    self.config.cell.mcc,
                    self.config.cell.ndc,
                    self.config.cell.ndc_digits,
                )?;
                let bytes = if session.service == proto::RegistrationService::Dispatch {
                    DispatchAccept {
                        us_format: session.us_format,
                        network,
                        location_area: self.config.cell.location_area.dispatch,
                        groups: record.group_ids.clone(),
                        individual_id: Some(record.individual_id),
                        trailing: if matches!(identity, MobileIdentity::Imei(_)) {
                            let value = MobileIdentity::Imsi(record.imsi.clone()).encode()?;
                            let mut ie = vec![wire::IE_MOBILE_IDENTITY, value.len() as u8];
                            ie.extend(value);
                            ie
                        } else {
                            Vec::new()
                        },
                    }
                    .encode()?
                } else {
                    wire::RegistrationControl::LocationUpdateAccept {
                        network,
                        location_area: self.config.cell.location_area.interconnect,
                        identity: Some(MobileIdentity::Tmsi(record.tmsi)),
                        trailing: Vec::new(),
                    }
                    .encode(wire::LOCATION_UPDATE_ACCEPT)?
                };
                if let MobileIdentity::Imei(imei) = &identity {
                    self.store_equipment(session, imei)?;
                    session.equipment_identity_known = true;
                }
                self.enqueue(session, bytes, Purpose::Accept)?;
                session.phase = Phase::Accept;
            }
        }
        self.transmit_next(session, now)
    }
    fn store_equipment(&mut self, session: &Session, imei: &str) -> Result<(), BtsError> {
        if let Some(record) = &session.record {
            self.ledger.equipment_identity(record, imei)?;
            log::info!("Equipment identity: imsi={} imei={imei}", record.imsi);
        }
        Ok(())
    }
    fn complete(&mut self, session: &mut Session, now: u64, detail: &str) -> Result<(), BtsError> {
        self.status(session, proto::RegistrationState::Registered, detail)?;
        if self.config.registration.request_imei && !session.equipment_identity_known {
            self.enqueue(
                session,
                wire::RegistrationControl::IdentityRequest {
                    identity_type: MM_ID_IMEI,
                }
                .encode(wire::IDENTITY_REQUEST)?,
                Purpose::EquipmentIdentity,
            )?;
            session.phase = Phase::EquipmentIdentity {
                deadline: now + self.completion_slots(),
            };
            self.transmit_next(session, now)
        } else {
            self.finish_registration(session, now)
        }
    }
    fn finish_registration(&mut self, session: &mut Session, now: u64) -> Result<(), BtsError> {
        if session.service == proto::RegistrationService::Interconnect {
            self.enqueue(
                session,
                dimrs_l3::dcch::ChannelRelease {
                    cause: RR_CAUSE_NORMAL,
                    options: Vec::new(),
                }
                .encode(),
                Purpose::Release,
            )?;
            self.transmit_next(session, now)?;
        }
        session.phase = Phase::Release {
            deadline: now
                + if session.service == proto::RegistrationService::Interconnect {
                    self.completion_slots()
                } else {
                    RELEASE_GRACE_SLOTS
                },
        };
        Ok(())
    }
    pub fn extend_deadlines(&mut self, slots: u64) {
        for session in self.sessions.values_mut() {
            if let Some(pending) = &mut session.pending {
                pending.deadline = pending.deadline.saturating_add(slots);
            }
            match &mut session.phase {
                Phase::EquipmentIdentity { deadline }
                | Phase::Complete { deadline }
                | Phase::Release { deadline }
                | Phase::Service { deadline }
                | Phase::Transfer { deadline, .. } => *deadline = deadline.saturating_add(slots),
                Phase::Request | Phase::Identity | Phase::Accept => {}
            }
        }
        self.sms.extend_deadlines(slots);
        self.calls.extend_deadlines(slots);
    }

    pub fn releasing(&self, assignment: Assignment) -> bool {
        self.sessions
            .get(&assignment.channel.channel_identifier)
            .is_some_and(|session| {
                session.assignment == assignment && matches!(session.phase, Phase::Release { .. })
            })
    }

    pub fn radio_link_lost(&mut self, assignment: Assignment, now: u64) -> Result<bool, BtsError> {
        let id = assignment.channel.channel_identifier;
        let Some(mut session) = self.sessions.remove(&id) else {
            return Ok(false);
        };
        let result = (|| {
            if session.assignment != assignment {
                return Ok(false);
            }
            if !self.calls.radio_link_lost(&mut self.ledger, assignment)? {
                return Ok(false);
            }
            let update = crate::calls::CallUpdate {
                assignment,
                messages: Vec::new(),
                finished: true,
                request_transfer: false,
            };
            self.apply_call_update(&mut session, update, now)?;
            Ok(true)
        })();
        self.sessions.insert(id, session);
        result
    }

    pub fn discontinue(&mut self, detail: &str) -> Result<Vec<Assignment>, BtsError> {
        self.sms.discontinue(&mut self.ledger)?;
        self.calls.discontinue(&mut self.ledger)?;
        self.ledger.close();
        let assignments = self
            .sessions
            .values()
            .map(|s| s.assignment)
            .collect::<Vec<_>>();
        for assignment in &assignments {
            self.release_transfers(*assignment)?;
            let mut session = self
                .sessions
                .remove(&assignment.channel.channel_identifier)
                .expect("active session exists");
            if session.record.as_ref().is_some_and(|r| {
                !matches!(
                    proto::RegistrationState::try_from(r.state),
                    Ok(proto::RegistrationState::Registered | proto::RegistrationState::Rejected)
                )
            }) {
                self.status(&mut session, proto::RegistrationState::Failed, detail)?;
            }
            if !self.queue.release(*assignment) {
                return Err(BtsError::ControlQueueFull);
            }
        }
        Ok(assignments)
    }
    pub fn poll(&mut self, now: u64, active: &[Assignment]) -> Result<Vec<Assignment>, BtsError> {
        let ids = self.sessions.keys().copied().collect::<Vec<_>>();
        let mut released = Vec::new();
        for id in ids {
            let mut session = self
                .sessions
                .remove(&id)
                .expect("session ID came from the registry");
            let active = active.contains(&session.assignment);
            let mut expired = false;
            if matches!(session.phase, Phase::EquipmentIdentity { deadline } if now >= deadline) {
                session.pending = None;
                session.out.clear();
                log::warn!(
                    "IMEI request unanswered: channel={id}. Registration remains complete without equipment identity"
                );
                self.finish_registration(&mut session, now)?;
            }
            if let Some(pending) = session.pending.as_mut()
                && pending.purpose != Purpose::Transfer
                && now >= pending.deadline
            {
                pending.retries += 1;
                pending.deadline = now + self.acknowledgement_slots();
                if pending.retries >= crate::protocol::REGISTRATION_MAX_RETRIES
                    && pending.purpose == Purpose::Call
                    && session.assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser
                    && self.calls.connected(session.assignment)
                {
                    log::warn!(
                        "Handset has not acknowledged a message during a connected call, still sending: channel={id}"
                    );
                    pending.retries = 0;
                }
                if pending.retries >= crate::protocol::REGISTRATION_MAX_RETRIES {
                    expired = true;
                } else {
                    self.send_frame(session.assignment, pending.frame)?;
                }
            }
            if matches!(session.phase, Phase::EquipmentIdentity { .. }) && expired {
                log::warn!(
                    "IMEI request unanswered: channel={id}. Registration remains complete without equipment identity"
                );
                session.pending = None;
                session.out.clear();
                expired = false;
                self.finish_registration(&mut session, now)?;
            }
            if let Phase::Complete { deadline } = session.phase
                && now >= deadline
            {
                if session.service == proto::RegistrationService::Dispatch {
                    self.complete(
                        &mut session,
                        now,
                        "acknowledged acceptance. MM completion timer expired (STD-32 T3291)",
                    )?;
                } else {
                    expired = true;
                }
            }
            if let Phase::Transfer { deadline, .. } = session.phase
                && now >= deadline
            {
                expired = true;
            }
            if let Phase::Service { deadline } = session.phase
                && now >= deadline
            {
                expired = true;
            }
            if let Phase::Release { deadline } = session.phase
                && now >= deadline
            {
                expired = true;
            }
            if !active || expired {
                self.release_transfers(session.assignment)?;
                if session.record.as_ref().is_some_and(|r| {
                    !matches!(
                        proto::RegistrationState::try_from(r.state),
                        Ok(proto::RegistrationState::Registered
                            | proto::RegistrationState::Rejected)
                    )
                }) {
                    self.status(
                        &mut session,
                        proto::RegistrationState::Failed,
                        "DCCH expired or acknowledgement timed out",
                    )?;
                }
                if !self.queue.release(session.assignment) {
                    return Err(BtsError::ControlQueueFull);
                }
                released.push(session.assignment);
            } else {
                self.sessions.insert(id, session);
            }
        }
        Ok(released)
    }
}

#[cfg(test)]
mod tests;
