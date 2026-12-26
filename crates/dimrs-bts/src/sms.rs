//! SMS paging and SAPI-3 stop-and-wait delivery (TS 24.011 §5 and §6).

use std::collections::{HashMap, VecDeque};

use dimrs_coding::dcch::DCCH_OCTETS;
use dimrs_l2::dcch_frame::{DCCH_MAX_PAYLOAD_OCTETS, SAPI_SMS};
use dimrs_l2::{CcchUnit, DcchControl, DcchFrame, DcchFrameOutcome, DcchLink};
use dimrs_l3::sms::{self as wire, CpMessage, RpMessage};

use crate::BtsError;
use crate::control::Assignment;
use crate::dedicated::DedicatedQueue;
use crate::downlink::CcchQueue;
use crate::operations::ledger::Ledger;
use crate::operations::proto::{SmsMessage, SmsState};

const PAGE_INTERVAL_SLOTS: u64 = 133;
const MAX_PAGES: u8 = 6;
const ACK_SLOTS: u64 = 48;
const REPORT_SLOTS: u64 = 1333;
const FINISH_SLOTS: u64 = 133;
const MAX_RETRIES: u8 = 5;
const SEQUENCE_MODULUS: u8 = 8;
const ECHO: u8 = 0xC4;
const RECEIVE_READY: u8 = 0x80;
const MORE: u8 = 0x80;
const TRANSACTION_FLAG: u8 = 0x80;
const SEND_SEQUENCE_SHIFT: u32 = 4;
const SEND_SEQUENCE_MASK: u8 = 0xF0;
const MAX_OUTBOUND_MESSAGES: usize = 8;

struct Pending {
    frame: DcchFrame,
    expected_nr: u8,
    deadline: u64,
    retries: u8,
    final_segment: bool,
}
struct Link {
    assignment: Assignment,
    imsi: String,
    rx_nr: u8,
    tx_ns: u8,
    reassembly: DcchLink,
    out: VecDeque<Vec<u8>>,
    offset: usize,
    pending: Option<Pending>,
    job: Option<i64>,
    reference: u8,
    cp_acknowledged: bool,
    terminal: bool,
    deadline: u64,
}
struct Job {
    message: SmsMessage,
    channel: Option<u8>,
    next_page: u64,
    pages: u8,
}

pub(crate) struct SmsController {
    queue: DedicatedQueue,
    run: String,
    network: String,
    jobs: HashMap<i64, Job>,
    links: HashMap<u8, Link>,
}

fn frame(control: u8, bytes: &[u8], more: bool) -> DcchFrame {
    let mut octets = [0; DCCH_OCTETS];
    octets[0] = control;
    octets[1] = bytes.len() as u8 | if more { MORE } else { 0 };
    octets[2..2 + bytes.len()].copy_from_slice(bytes);
    DcchFrame::from_octets(SAPI_SMS, octets)
}

impl SmsController {
    pub fn new(queue: DedicatedQueue, run: String, network: String) -> Self {
        Self {
            queue,
            run,
            network,
            jobs: HashMap::new(),
            links: HashMap::new(),
        }
    }

    pub fn bind(&mut self, assignment: Assignment, imsi: String, now: u64) {
        self.links
            .entry(assignment.channel.channel_identifier)
            .or_insert_with(|| Link {
                assignment,
                imsi,
                rx_nr: 0,
                tx_ns: 0,
                reassembly: DcchLink::new(),
                out: VecDeque::new(),
                offset: 0,
                pending: None,
                job: None,
                reference: 0,
                cp_acknowledged: false,
                terminal: false,
                deadline: now + REPORT_SLOTS,
            });
    }
    fn send(&self, link: &Link, frame: DcchFrame) -> Result<(), BtsError> {
        if !self.queue.frame(link.assignment, frame) {
            return Err(BtsError::ControlQueueFull);
        }
        Ok(())
    }
    fn next(&self, link: &mut Link, now: u64) -> Result<(), BtsError> {
        if link.pending.is_some() || link.out.is_empty() {
            return Ok(());
        }
        let bytes = link.out.front().expect("nonempty output");
        let end = (link.offset + DCCH_MAX_PAYLOAD_OCTETS).min(bytes.len());
        let final_segment = end == bytes.len();
        let frame = frame(
            (link.tx_ns << SEND_SEQUENCE_SHIFT) | link.rx_nr,
            &bytes[link.offset..end],
            !final_segment,
        );
        self.send(link, frame)?;
        link.offset = end;
        link.pending = Some(Pending {
            frame,
            expected_nr: (link.tx_ns + 1) % SEQUENCE_MODULUS,
            deadline: now + ACK_SLOTS,
            retries: 0,
            final_segment,
        });
        Ok(())
    }
    fn ack(&self, link: &mut Link, nr: u8, now: u64) -> Result<(), BtsError> {
        if !link.pending.as_ref().is_some_and(|p| p.expected_nr == nr) {
            return Ok(());
        }
        let pending = link.pending.take().expect("pending frame matched");
        link.tx_ns = nr;
        if pending.final_segment {
            link.out.pop_front();
            link.offset = 0;
        }
        self.next(link, now)
    }
    fn ready(&self, link: &mut Link) -> Result<(), BtsError> {
        if let Some(pending) = link.pending.as_mut() {
            let mut octets = *pending.frame.octets();
            octets[0] = (octets[0] & SEND_SEQUENCE_MASK) | link.rx_nr;
            pending.frame = DcchFrame::from_octets(SAPI_SMS, octets);
            let frame = pending.frame;
            return self.send(link, frame);
        }
        self.send(link, frame(RECEIVE_READY | link.rx_nr, &[], false))
    }
    pub fn receive(
        &mut self,
        ledger: &mut Ledger,
        assignment: Assignment,
        received: DcchFrame,
        now: u64,
    ) -> Result<(), BtsError> {
        let id = assignment.channel.channel_identifier;
        let Some(mut link) = self.links.remove(&id) else {
            if matches!(
                received.control,
                DcchControl::ReceiveReady { .. } | DcchControl::Idle
            ) {
                log::debug!("SMS acknowledgement after channel release: channel={id}");
            } else {
                log::debug!("SMS payload on unidentified channel={id}");
            }
            return Ok(());
        };
        if link.assignment != assignment {
            self.links.insert(id, link);
            return Ok(());
        }
        let result = self.receive_link(ledger, &mut link, received, now);
        self.links.insert(id, link);
        match result {
            Err(BtsError::L2(error)) => {
                log::warn!("SMS link rejected a malformed frame: channel={id} error={error}");
                if let Some(link) = self.links.get_mut(&id) {
                    link.reassembly = DcchLink::new();
                }
                Ok(())
            }
            Err(BtsError::L3(error)) => {
                log::warn!("SMS rejected a malformed message: channel={id} error={error}");
                Ok(())
            }
            result => result,
        }
    }
    fn receive_link(
        &mut self,
        ledger: &mut Ledger,
        link: &mut Link,
        received: DcchFrame,
        now: u64,
    ) -> Result<(), BtsError> {
        if !received.payload().is_empty() && link.out.len() > MAX_OUTBOUND_MESSAGES - 2 {
            self.ready(link)?;
            return Ok(());
        }
        let payload = match received.control {
            DcchControl::Idle => None,
            DcchControl::ReceiveReady { nr } => {
                self.ack(link, nr, now)?;
                None
            }
            DcchControl::Echo => None,
            DcchControl::Establish => {
                self.send(link, frame(ECHO, received.payload(), received.more))?;
                match link.reassembly.push(&received)? {
                    DcchFrameOutcome::Message(m) => Some(m.octets.to_vec()),
                    _ => None,
                }
            }
            DcchControl::Information { ns, nr } => {
                if ns != link.rx_nr {
                    self.ack(link, nr, now)?;
                    self.ready(link)?;
                    return Ok(());
                }
                link.rx_nr = (link.rx_nr + 1) % SEQUENCE_MODULUS;
                let payload = match link.reassembly.push(&received)? {
                    DcchFrameOutcome::Message(m) => Some(m.octets.to_vec()),
                    _ => None,
                };
                self.ack(link, nr, now)?;
                self.ready(link)?;
                payload
            }
        };
        if let Some(raw) = payload {
            self.message(ledger, link, &raw, now)?;
        }
        self.next(link, now)
    }
    fn message(
        &mut self,
        ledger: &mut Ledger,
        link: &mut Link,
        raw: &[u8],
        now: u64,
    ) -> Result<(), BtsError> {
        let parsed = match wire::parse(raw) {
            Ok(message) => message,
            Err(error) => {
                log::warn!("SMS malformed: imsi={} error={error}", link.imsi);
                return Ok(());
            }
        };
        match parsed {
            CpMessage::Ack { transaction } => {
                if transaction == wire::PD | TRANSACTION_FLAG && link.job.is_some() {
                    link.cp_acknowledged = true;
                }
            }
            CpMessage::Error { transaction, cause } => {
                if transaction == wire::PD | TRANSACTION_FLAG
                    && let Some(job) = link.job
                {
                    ledger.sms_status(
                        job,
                        &self.run,
                        SmsState::Failed,
                        &format!("Handset CP-ERROR cause {cause}"),
                    )?;
                    link.pending = None;
                    link.out.clear();
                    link.offset = 0;
                    link.terminal = true;
                    link.deadline = now + FINISH_SLOTS;
                }
            }
            CpMessage::Data { transaction, rp } => {
                link.out.push_back(wire::acknowledgement(transaction));
                match rp {
                    RpMessage::Ack {
                        message_type: wire::RP_ACK_MS,
                        reference,
                        ..
                    } if transaction == wire::PD | TRANSACTION_FLAG
                        && reference == link.reference
                        && !link.terminal =>
                    {
                        if let Some(job) = link.job {
                            let complete = ledger.sms_part_complete(job, &self.run)?;
                            if complete {
                                ledger.sms_status(
                                    job,
                                    &self.run,
                                    SmsState::Delivered,
                                    "Handset RP-ACK received",
                                )?;
                            }
                            log::info!(
                                "SMS segment acknowledged: id={job} imsi={} complete={complete}",
                                link.imsi
                            );
                            link.pending = None;
                            link.out.clear();
                            link.offset = 0;
                            link.out.push_back(wire::acknowledgement(transaction));
                            link.terminal = true;
                            link.deadline = now + FINISH_SLOTS;
                        }
                    }
                    RpMessage::Error {
                        message_type: wire::RP_ERROR_MS,
                        reference,
                        cause,
                        ..
                    } if transaction == wire::PD | TRANSACTION_FLAG
                        && reference == link.reference =>
                    {
                        if let Some(job) = link.job {
                            ledger.sms_status(
                                job,
                                &self.run,
                                SmsState::Failed,
                                &format!("Handset RP-ERROR cause {cause}"),
                            )?;
                            link.pending = None;
                            link.out.clear();
                            link.offset = 0;
                            link.out.push_back(wire::acknowledgement(transaction));
                            link.terminal = true;
                            link.deadline = now + FINISH_SLOTS;
                        }
                    }
                    RpMessage::Data {
                        message_type: wire::RP_DATA_MS,
                        reference,
                        tpdu,
                        ..
                    } => {
                        let session = format!(
                            "{}/{}/{}",
                            self.run,
                            link.assignment.assigned_at_slot,
                            link.assignment.channel.channel_identifier
                        );
                        let cause =
                            ledger.incoming_sms(crate::operations::ledger::IncomingSubmission {
                                imsi: &link.imsi,
                                network: &self.network,
                                run: &self.run,
                                session: &session,
                                transaction,
                                reference,
                                pdu: raw,
                                tpdu: &tpdu,
                            })?;
                        let reply = if let Some(cause) = cause {
                            vec![wire::RP_ERROR_NETWORK, reference, 1, cause]
                        } else {
                            vec![wire::RP_ACK_NETWORK, reference]
                        };
                        log::info!(
                            "MO SMS: imsi={} destination={} reference={reference} rp_cause={cause:?}",
                            link.imsi,
                            tpdu.address.number
                        );
                        link.out
                            .push_back(wire::cp_data(transaction ^ TRANSACTION_FLAG, &reply)?);
                    }
                    RpMessage::MemoryAvailable { reference } => {
                        link.out.push_back(wire::cp_data(
                            transaction ^ TRANSACTION_FLAG,
                            &[wire::RP_ACK_NETWORK, reference],
                        )?);
                    }
                    _ => log::warn!(
                        "SMS mismatched relay response: imsi={} transaction={transaction:#04x}",
                        link.imsi
                    ),
                }
            }
        }
        Ok(())
    }
    pub fn poll(
        &mut self,
        ledger: &mut Ledger,
        queue: &CcchQueue,
        active: &[Assignment],
        now: u64,
    ) -> Result<Vec<Assignment>, BtsError> {
        let unix_ms = crate::operations::unix_ms();
        for message in ledger.pending_sms(&self.network, &self.run, unix_ms)? {
            if self.jobs.contains_key(&message.id)
                || self
                    .jobs
                    .values()
                    .any(|j| j.message.recipient_imsi == message.recipient_imsi)
            {
                continue;
            }
            if ledger.claim_sms(message.id, &self.run, unix_ms)? {
                self.jobs.insert(
                    message.id,
                    Job {
                        message,
                        channel: None,
                        next_page: now,
                        pages: 0,
                    },
                );
            }
        }
        let jobs = self.jobs.keys().copied().collect::<Vec<_>>();
        for id in jobs {
            let mut job = self.jobs.remove(&id).expect("job ID exists");
            if job.channel.is_none() {
                if let Some((&channel, link)) = self.links.iter_mut().find(|(_, l)| {
                    l.imsi == job.message.recipient_imsi
                        && l.job.is_none()
                        && active.contains(&l.assignment)
                }) {
                    link.job = Some(id);
                    let (reference, payload) = ledger.sms_delivery_payload(&job.message)?;
                    link.reference = reference;
                    link.terminal = false;
                    link.deadline = now + REPORT_SLOTS;
                    link.out.push_back(payload);
                    ledger.link_record_assignment(
                        crate::operations::proto::RecordKind::Sms,
                        id,
                        &self.run,
                        &link.assignment,
                    )?;
                    job.channel = Some(channel);
                    log::info!("SMS sending: id={id} imsi={} channel={channel}", link.imsi);
                    ledger.sms_status(id, &self.run, SmsState::Sending, "Sending SMS on SAPI 3")?;
                } else if now >= job.next_page {
                    if job.pages >= MAX_PAGES {
                        ledger.sms_status(
                            id,
                            &self.run,
                            SmsState::Queued,
                            "Handset did not answer paging. Waiting to retry",
                        )?;
                        continue;
                    }
                    let tmsi = match ledger.sms_tmsi(&self.network, &job.message.recipient_imsi) {
                        Ok(tmsi) => tmsi,
                        Err(crate::operations::StoreError::NotFound) => {
                            ledger.sms_status(
                                id,
                                &self.run,
                                SmsState::Queued,
                                "Recipient has not registered. Waiting to retry",
                            )?;
                            continue;
                        }
                        Err(error) => return Err(error.into()),
                    };
                    let page = dimrs_l3::ccch::PageRequest {
                        mobile_identity: dimrs_l3::ie::MobileIdentity::Tmsi(tmsi),
                    }
                    .encode()?;
                    if queue.push_page_for_imsi(
                        CcchUnit::page_request(page),
                        &job.message.recipient_imsi,
                    ) {
                        job.pages += 1;
                        job.next_page = now + PAGE_INTERVAL_SLOTS;
                        ledger.sms_status(id, &self.run, SmsState::Paging, "Paging the handset")?;
                    }
                }
            }
            self.jobs.insert(id, job);
        }
        let mut release = Vec::new();
        let channels = self.links.keys().copied().collect::<Vec<_>>();
        for id in channels {
            let mut link = self.links.remove(&id).expect("channel exists");
            let expired = !active.contains(&link.assignment) || now >= link.deadline;
            if link.terminal && (expired || link.pending.is_none() && link.out.is_empty()) {
                if let Some(job) = link.job {
                    self.jobs.remove(&job);
                }
                release.push(link.assignment);
                continue;
            }
            let mut retry_expired = false;
            if let Some(pending) = link.pending.as_mut()
                && now >= pending.deadline
            {
                pending.retries += 1;
                pending.deadline = now + ACK_SLOTS;
                if pending.retries >= MAX_RETRIES {
                    log::warn!(
                        "SMS link acknowledgement timed out: id={:?} imsi={} channel={} expected_nr={}",
                        link.job,
                        link.imsi,
                        link.assignment.channel.channel_identifier,
                        pending.expected_nr
                    );
                    retry_expired = true;
                } else {
                    let frame = pending.frame;
                    self.send(&link, frame)?;
                }
            }
            if expired || retry_expired {
                if let Some(job) = link.job {
                    if !link.terminal {
                        ledger.sms_status(
                            job,
                            &self.run,
                            SmsState::Queued,
                            if retry_expired {
                                "Handset did not acknowledge the SMS segment on SAPI 3. Waiting to retry"
                            } else {
                                "Delivery interrupted before RP-ACK. Waiting to retry"
                            },
                        )?;
                    }
                    self.jobs.remove(&job);
                }
                release.push(link.assignment);
                continue;
            }
            self.next(&mut link, now)?;
            if let Some(job) = link.job
                && !link.terminal
                && link.pending.is_none()
                && link.out.is_empty()
            {
                ledger.sms_status(
                    job,
                    &self.run,
                    SmsState::WaitingReport,
                    if link.cp_acknowledged {
                        "CP-ACK received. Waiting for handset RP report"
                    } else {
                        "SMS sent. Waiting for handset CP/RP acknowledgement"
                    },
                )?;
            }
            self.links.insert(id, link);
        }
        Ok(release)
    }
    pub fn extend_deadlines(&mut self, slots: u64) {
        for link in self.links.values_mut() {
            link.deadline = link.deadline.saturating_add(slots);
            if let Some(pending) = &mut link.pending {
                pending.deadline = pending.deadline.saturating_add(slots);
            }
        }
        for job in self.jobs.values_mut() {
            job.next_page = job.next_page.saturating_add(slots);
        }
    }
    pub fn discontinue(&mut self, ledger: &mut Ledger) -> Result<(), BtsError> {
        for (_, link) in self.links.drain() {
            if let Some(job) = link.job
                && !link.terminal
            {
                ledger.sms_status(
                    job,
                    &self.run,
                    SmsState::Queued,
                    "Cell stopped before handset RP-ACK. Waiting to retry",
                )?;
            }
        }
        for (_, job) in self.jobs.drain() {
            if job.channel.is_none() {
                ledger.sms_status(
                    job.message.id,
                    &self.run,
                    SmsState::Queued,
                    "Cell stopped while paging. Waiting to retry",
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::ControlPlane;
    use crate::dedicated::DedicatedTx;
    use crate::operations::ledger::Admission;
    use crate::operations::proto::SendSmsRequest;
    use dimrs_coding::SlotNumber;
    use std::path::Path;

    fn setup_with_text(
        text: &str,
    ) -> (
        SmsController,
        DedicatedTx,
        Ledger,
        Assignment,
        CcchQueue,
        SmsMessage,
    ) {
        let mut config = crate::BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        config.cell.mcc = 316;
        config.cell.ndc = 1;
        let mut store = Ledger::detached();
        let Admission::Allowed(_) = store
            .admit_registration(
                &config,
                &dimrs_l3::registration::MobileIdentity::Imsi("316010123450001".into()),
            )
            .unwrap()
        else {
            panic!("admitted")
        };
        let assignment = ControlPlane::new(&config)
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
        let tx = DedicatedTx::new();
        assert!(tx.queue().install(assignment));
        let controller = SmsController::new(tx.queue(), "test-run".into(), "316-01".into());
        let page_queue = crate::downlink::DownlinkScheduler::new(&config)
            .unwrap()
            .ccch_queue();
        let request = SendSmsRequest {
            recipient_imsi: "316010123450001".into(),
            sender: "1000".into(),
            text: text.into(),
            request_id: "test-request".into(),
        };
        let message = store.queue_sms(request.clone()).unwrap();
        assert_eq!(store.queue_sms(request).unwrap().id, message.id);
        (controller, tx, store, assignment, page_queue, message)
    }
    fn setup() -> (
        SmsController,
        DedicatedTx,
        Ledger,
        Assignment,
        CcchQueue,
        SmsMessage,
    ) {
        setup_with_text("hello")
    }
    fn next(tx: &mut DedicatedTx, a: Assignment) -> DcchFrame {
        tx.next(
            SlotNumber::new(u32::from(a.channel.channel.offset)).unwrap(),
            0,
        )
        .unwrap()
        .unwrap()
        .1
    }
    fn air_frame(frame: DcchFrame) -> DcchFrame {
        use dimrs_coding::dcch::{DcchPdu, encode_dcch_ntu};
        let sn = SlotNumber::new(1).unwrap();
        let mut pdu = DcchPdu::default();
        pdu.set_uint(0, 3, u64::from(frame.sapi));
        for (i, octet) in frame.octets().iter().enumerate() {
            pdu.set_uint(3 + i * 8, 8, u64::from(*octet));
        }
        let basic = dimrs_rx::BasicSlotReceiver::new(dimrs_rx::BasicSlotConfig::default(), 100_000)
            .unwrap();
        let color = dimrs_coding::ColorCode::new(4).unwrap();
        let samples = basic.modulate(&encode_dcch_ntu(&pdu, sn), color);
        let burst = basic
            .read_at(
                &samples,
                basic.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap();
        assert!(burst.crc_valid);
        assert!(burst.color_code_is(color));
        burst.frame.unwrap()
    }

    fn state(store: &Ledger) -> SmsState {
        SmsState::try_from(store.sms_messages().unwrap()[0].state).unwrap()
    }

    #[test]
    fn mt_delivery_requires_matching_rp_ack_after_sapi_three_and_cp_ack() {
        let (mut c, mut tx, mut store, a, pages, message) = setup();
        c.bind(a, message.recipient_imsi.clone(), 0);
        c.poll(&mut store, &pages, &[a], 0).unwrap();
        let cp_data = next(&mut tx, a);
        assert_eq!(
            (cp_data.sapi, cp_data.control),
            (SAPI_SMS, DcchControl::Information { ns: 0, nr: 0 })
        );
        let CpMessage::Data {
            rp: RpMessage::Data { tpdu, .. },
            ..
        } = wire::parse(cp_data.payload()).unwrap()
        else {
            panic!("SMS-DELIVER")
        };
        assert_eq!(tpdu.text.as_deref(), Some("hello"));
        c.receive(&mut store, a, frame(RECEIVE_READY | 1, &[], false), 2)
            .unwrap();
        c.poll(&mut store, &pages, &[a], 3).unwrap();
        assert_eq!(state(&store), SmsState::WaitingReport);
        c.receive(
            &mut store,
            a,
            air_frame(frame(1, &[0x89, wire::CP_ACK], false)),
            4,
        )
        .unwrap();
        next(&mut tx, a);
        c.poll(&mut store, &pages, &[a], 5).unwrap();
        assert_eq!(state(&store), SmsState::WaitingReport);
        c.receive(
            &mut store,
            a,
            frame(
                0x11,
                &[0x89, wire::CP_DATA, 2, wire::RP_ACK_MS, message.id as u8],
                false,
            ),
            6,
        )
        .unwrap();
        assert_eq!(state(&store), SmsState::Delivered);
        let ready = next(&mut tx, a);
        assert_eq!(ready.control, DcchControl::ReceiveReady { nr: 2 });
        assert_eq!(next(&mut tx, a).payload(), [wire::PD, wire::CP_ACK]);
        c.receive(&mut store, a, frame(RECEIVE_READY | 2, &[], false), 7)
            .unwrap();
        assert_eq!(c.poll(&mut store, &pages, &[a], 8).unwrap(), [a]);
        assert_eq!(store.sms_messages().unwrap().len(), 1);
    }

    #[test]
    fn repeated_rp_ack_does_not_skip_a_multipart_sms_segment() {
        let (mut controller, _, mut store, assignment, pages, message) =
            setup_with_text(&"a".repeat(350));
        controller.bind(assignment, message.recipient_imsi.clone(), 0);
        controller
            .poll(&mut store, &pages, &[assignment], 0)
            .unwrap();
        let mut link = controller
            .links
            .remove(&assignment.channel.channel_identifier)
            .unwrap();
        let response = wire::cp_data(
            wire::PD | TRANSACTION_FLAG,
            &[wire::RP_ACK_MS, message.id as u8],
        )
        .unwrap();
        controller
            .message(&mut store, &mut link, &response, 1)
            .unwrap();
        controller
            .message(&mut store, &mut link, &response, 2)
            .unwrap();
        let (_, payload) = store.sms_delivery_payload(&message).unwrap();
        let CpMessage::Data {
            rp: RpMessage::Data { tpdu, .. },
            ..
        } = wire::parse(&payload).unwrap()
        else {
            panic!("SMS-DELIVER")
        };
        assert!(matches!(
            tpdu.header_elements[0],
            wire::udh::Element::Concatenation16 { part: 2, .. }
        ));
        assert_eq!(state(&store), SmsState::Queued);
    }

    #[test]
    fn unanswered_paging_requeues_instead_of_claiming_delivery() {
        let (mut c, _, mut store, a, pages, _) = setup();
        for n in 0..=u64::from(MAX_PAGES) {
            c.poll(&mut store, &pages, &[a], n * PAGE_INTERVAL_SLOTS)
                .unwrap();
        }
        assert_eq!(pages.len(), usize::from(MAX_PAGES));
        assert_eq!(state(&store), SmsState::Queued);
        assert!(c.jobs.is_empty());
    }

    #[test]
    fn mismatched_reports_cannot_deliver_and_cell_stop_keeps_pending_sms() {
        let (mut c, _, mut store, a, pages, message) = setup();
        c.bind(a, message.recipient_imsi.clone(), 0);
        c.poll(&mut store, &pages, &[a], 0).unwrap();
        c.receive(
            &mut store,
            a,
            frame(
                0,
                &[
                    0x89,
                    wire::CP_DATA,
                    2,
                    wire::RP_ACK_MS,
                    (message.id + 1) as u8,
                ],
                false,
            ),
            2,
        )
        .unwrap();
        assert_ne!(state(&store), SmsState::Delivered);
        c.discontinue(&mut store).unwrap();
        assert_eq!(state(&store), SmsState::Queued);
    }

    #[test]
    fn long_mt_sms_segments_start_directly_and_survive_retransmission() {
        let text = "^".repeat(80);
        let (mut c, mut tx, mut store, a, pages, _) = setup_with_text(&text);
        c.bind(a, "316010123450001".into(), 0);
        c.poll(&mut store, &pages, &[a], 0).unwrap();
        let mut recovered = Vec::new();
        let mut sequence = 0;
        loop {
            let segment = next(&mut tx, a);
            assert_eq!(
                segment.control,
                DcchControl::Information {
                    ns: sequence,
                    nr: 0
                }
            );
            recovered.extend_from_slice(segment.payload());
            assert_eq!(next(&mut tx, a), segment);
            sequence = (sequence + 1) % SEQUENCE_MODULUS;
            c.receive(
                &mut store,
                a,
                frame(RECEIVE_READY | sequence, &[], false),
                3,
            )
            .unwrap();
            if !segment.more {
                break;
            }
        }
        let CpMessage::Data {
            rp: RpMessage::Data { tpdu, .. },
            ..
        } = wire::parse(&recovered).unwrap()
        else {
            panic!("SMS-DELIVER");
        };
        assert_eq!(tpdu.text.as_deref(), Some(text.as_str()));
        c.poll(&mut store, &pages, &[a], 4).unwrap();
        assert_eq!(state(&store), SmsState::WaitingReport);
        assert!(recovered.len() > DCCH_MAX_PAYLOAD_OCTETS);
    }

    #[test]
    fn handset_cp_error_fails_delivery_and_stops_retransmission() {
        let (mut c, mut tx, mut store, a, pages, message) = setup();
        c.bind(a, message.recipient_imsi, 0);
        c.poll(&mut store, &pages, &[a], 0).unwrap();
        next(&mut tx, a);
        c.receive(
            &mut store,
            a,
            air_frame(frame(0, &[0x89, wire::CP_ERROR, 17], false)),
            2,
        )
        .unwrap();
        assert_eq!(state(&store), SmsState::Failed);
        assert!(c.links[&a.channel.channel_identifier].pending.is_none());
        assert_eq!(c.poll(&mut store, &pages, &[a], 3).unwrap(), [a]);
    }

    #[test]
    fn mt_sms_decodes_from_the_production_downlink_waveform() {
        use dimrs_phy::prep::{CenterMode, PrepConfig, SymbolRateMode};
        use dimrs_rx::layer2::{DcchOutcome, Layer2EventKind};
        use dimrs_rx::{BatchConfig, BatchReceiver};
        let text = "A".repeat(140);
        let (_, _, mut store, assignment, _, message) = setup_with_text(&text);
        let mut config = crate::BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        config.radio.sample_rate_hz = dimrs_phy::SAMPLE_RATE_HZ;
        let mut scheduler = crate::downlink::DownlinkScheduler::new(&config).unwrap();
        let queue = scheduler.dedicated_queue();
        assert!(queue.install(assignment));
        let pages = scheduler.ccch_queue();
        let mut controller = SmsController::new(queue, "test-run".into(), "316-01".into());
        controller.bind(assignment, message.recipient_imsi, 0);
        let mut samples = Vec::new();
        let mut acknowledged = None;
        for now in 0..240 {
            controller
                .poll(&mut store, &pages, &[assignment], now)
                .unwrap();
            let scheduled = scheduler
                .next_slot(SlotNumber::new(now as u32).unwrap(), 0)
                .unwrap();
            samples.extend_from_slice(scheduled.samples);
            let Some((_, sent)) = scheduled.dedicated else {
                continue;
            };
            if acknowledged == Some(sent) {
                continue;
            }
            acknowledged = Some(sent);
            match sent.control {
                DcchControl::Establish => controller
                    .receive(&mut store, assignment, frame(ECHO, &[], false), now)
                    .unwrap(),
                DcchControl::Information { ns, .. } => controller
                    .receive(
                        &mut store,
                        assignment,
                        frame(RECEIVE_READY | ((ns + 1) % SEQUENCE_MODULUS), &[], false),
                        now,
                    )
                    .unwrap(),
                _ => {}
            }
        }
        samples.extend_from_slice(scheduler.flush());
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
        let recovered = output
            .record
            .events
            .iter()
            .filter_map(|event| {
                let Layer2EventKind::Dcch(event) = &event.kind else {
                    return None;
                };
                if event.sapi != SAPI_SMS {
                    return None;
                }
                let DcchOutcome::Message { octets, .. } = &event.outcome else {
                    return None;
                };
                let CpMessage::Data {
                    rp: RpMessage::Data { tpdu, .. },
                    ..
                } = wire::parse(octets).ok()?
                else {
                    return None;
                };
                tpdu.text
            })
            .collect::<Vec<_>>();
        assert_eq!(recovered, [text]);
        assert_eq!(state(&store), SmsState::WaitingReport);
    }
    #[test]
    fn handset_submit_gets_cp_and_rp_ack_only_after_local_forwarding_is_stored() {
        let (mut controller, _, mut store, assignment, _, _) = setup();
        for (number, imsi) in [("1001", "316010123450001"), ("1002", "316010123450003")] {
            let existing = store
                .subscribers()
                .unwrap()
                .into_iter()
                .find(|s| s.identity == imsi);
            store
                .write_subscriber(crate::operations::proto::SubscriberWrite {
                    id: existing.as_ref().map_or(0, |s| s.id),
                    expected_revision: existing.as_ref().map_or(0, |s| s.revision),
                    name: imsi.into(),
                    identity: imsi.into(),
                    identity_kind: crate::operations::proto::IdentityKind::Imsi as i32,
                    enabled: true,
                    phone_number: number.into(),
                    ..Default::default()
                })
                .unwrap();
        }
        controller.bind(assignment, "316010123450001".into(), 0);
        let channel = assignment.channel.channel_identifier;
        let mut link = controller.links.remove(&channel).unwrap();
        let tpdu = [1, 7, 4, 0x81, 0x01, 0x20, 0x1F, 0xF7, 2, b'o', b'k'];
        let mut rp = vec![wire::RP_DATA_MS, 7, 0, 0, tpdu.len() as u8];
        rp.extend(tpdu);
        let raw = wire::cp_data(wire::PD, &rp).unwrap();
        controller.message(&mut store, &mut link, &raw, 1).unwrap();
        assert_eq!(
            link.out.pop_front().unwrap(),
            wire::acknowledgement(wire::PD)
        );
        let ack = link.out.pop_front().unwrap();
        assert!(matches!(
            wire::parse(&ack).unwrap(),
            CpMessage::Data {
                rp: RpMessage::Ack {
                    message_type: wire::RP_ACK_NETWORK,
                    reference: 7,
                    ..
                },
                ..
            }
        ));
        assert_eq!(store.incoming_sms_messages().unwrap().len(), 1);
        let count = store.sms_messages().unwrap().len();
        controller.message(&mut store, &mut link, &raw, 2).unwrap();
        assert_eq!(store.sms_messages().unwrap().len(), count);
        link.out.clear();
        let target = store
            .subscribers()
            .unwrap()
            .into_iter()
            .find(|s| s.phone_number == "1002")
            .unwrap();
        store.delete_subscriber(target.id, target.revision).unwrap();
        rp[1] = 8;
        let raw = wire::cp_data(wire::PD, &rp).unwrap();
        controller.message(&mut store, &mut link, &raw, 3).unwrap();
        link.out.pop_front();
        assert!(matches!(
            wire::parse(&link.out.pop_front().unwrap()).unwrap(),
            CpMessage::Data {
                rp: RpMessage::Error {
                    cause: wire::RP_CAUSE_UNASSIGNED_NUMBER,
                    reference: 8,
                    ..
                },
                ..
            }
        ));
        assert_eq!(store.sms_messages().unwrap().len(), count);
    }
    #[test]
    fn segmented_handset_submit_forwards_only_after_complete_sapi_three_reassembly() {
        let (mut controller, _, _, assignment, _, _) = setup();
        let (sender, outcomes) = crate::operations::ledger::outcome_channel();
        let mut store = Ledger::new(
            "test-run".into(),
            None,
            false,
            Default::default(),
            crate::operations::ledger::RecordIds::starting_at(1),
            Some(sender),
            None,
        );
        for (number, imsi) in [("1001", "316010123450001"), ("1002", "316010123450003")] {
            let existing = store
                .subscribers()
                .unwrap()
                .into_iter()
                .find(|s| s.identity == imsi);
            store
                .write_subscriber(crate::operations::proto::SubscriberWrite {
                    id: existing.as_ref().map_or(0, |s| s.id),
                    expected_revision: existing.as_ref().map_or(0, |s| s.revision),
                    name: imsi.into(),
                    identity: imsi.into(),
                    identity_kind: crate::operations::proto::IdentityKind::Imsi as i32,
                    enabled: true,
                    phone_number: number.into(),
                    ..Default::default()
                })
                .unwrap();
        }
        controller.bind(assignment, "316010123450001".into(), 0);
        let text = b"message from phone";
        let mut tpdu = vec![1, 7, 4, 0x81, 0x01, 0x20, 0x1F, 0xF7, text.len() as u8];
        tpdu.extend(text);
        let mut rp = vec![wire::RP_DATA_MS, 7, 0, 0, tpdu.len() as u8];
        rp.extend(tpdu);
        let raw = wire::cp_data(wire::PD, &rp).unwrap();
        let chunks = raw.chunks(DCCH_MAX_PAYLOAD_OCTETS).collect::<Vec<_>>();
        for (index, chunk) in chunks.iter().enumerate() {
            let more = index + 1 < chunks.len();
            let received = frame((index as u8) << SEND_SEQUENCE_SHIFT, chunk, more);
            controller
                .receive(&mut store, assignment, received, index as u64 + 1)
                .unwrap();
            assert_eq!(
                store.incoming_sms_messages().unwrap().len(),
                usize::from(!more)
            );
        }
        let received = store.incoming_sms_messages().unwrap();
        assert_eq!(received.len(), 1);
        assert_eq!(received[0].sender_imsi, "316010123450001");
        assert_eq!(received[0].text, "message from phone");
        let submissions = outcomes
            .try_iter()
            .filter_map(|outcome| match outcome {
                crate::operations::ledger::Outcome::Submission(submission) => Some(submission),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(submissions.len(), 1);
        assert_eq!(
            submissions[0].recipient_imsi.as_deref(),
            Some("316010123450003")
        );
        assert_eq!(submissions[0].rp_cause, None);
    }
}
