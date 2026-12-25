use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dimrs_l2::segment_assembler::{Segment, SegmentAssembler};
use dimrs_l2::{DcchFrameOutcome, DcchLink};

use crossbeam_channel::Receiver;

use super::ledger::{Command, Outcome};
use super::proto::{self, Direction, EventLevel, IdentityKind, Integrity, Metric};
use super::store::{
    self,
    mobiles::{PhoneIndex, Sighting},
};
use super::telemetry::{Telemetry, message, number, unavailable};
use super::{Hub, SNAPSHOT_INTERVAL, StoreError, decode, unix_ms};
use crate::downlink::SlotKind;

const JOURNAL_IDLE_POLL_INTERVAL: Duration = Duration::from_millis(5);
const SWEEP_INTERVAL: Duration = Duration::from_secs(1);
const SIGHTING_INTERVAL: Duration = Duration::from_secs(5);
const MAX_OUTCOMES_PER_TRANSACTION: usize = 512;
const UNASSIGNED_TMSI: &str = "FFFFFFFF";

#[derive(Default)]
struct BroadcastAssemblers {
    bcch: SegmentAssembler,
    tcch: HashMap<u8, TcchAssembly>,
}

struct TcchAssembly {
    session: String,
    segments: SegmentAssembler,
}

/// State of the operations thread, the only writer of radio outcomes to the database.
pub(crate) struct Ops {
    hub: Hub,
    outcomes: Option<Receiver<Outcome>>,
    index: PhoneIndex,
    sightings: HashMap<i64, Sighting>,
    network: String,
    handed: HashSet<i64>,
    sequence: u64,
    store_revision: u64,
    swept: Instant,
    flushed: Instant,
    errors: u64,
}

impl Ops {
    pub(crate) fn new(hub: Hub, outcomes: Option<Receiver<Outcome>>) -> Result<Self, StoreError> {
        let index = PhoneIndex::load(&*hub.store.lock().map_err(|_| poisoned())?)?;
        Ok(Self {
            hub,
            outcomes,
            index,
            sightings: HashMap::new(),
            network: String::new(),
            handed: HashSet::new(),
            sequence: 0,
            store_revision: 0,
            swept: Instant::now(),
            flushed: Instant::now(),
            errors: 0,
        })
    }

    /// Writes every outcome the cell has reported in one transaction.
    fn apply_outcomes(&mut self) -> Result<bool, StoreError> {
        let Some(receiver) = &self.outcomes else {
            return Ok(false);
        };
        let outcomes: Vec<Outcome> = receiver
            .try_iter()
            .take(MAX_OUTCOMES_PER_TRANSACTION)
            .collect();
        if outcomes.is_empty() {
            return Ok(false);
        }
        let mut links = Vec::new();
        let mut store = self.hub.store.lock().map_err(|_| poisoned())?;
        let now = unix_ms();
        let index = &mut self.index;
        let network = &mut self.network;
        let handed = &mut self.handed;
        store.transaction(|tx| {
            for outcome in outcomes {
                match outcome {
                    Outcome::Run {
                        network: run_network,
                        handed: seeded,
                    } => {
                        *network = run_network;
                        *handed = seeded;
                    }
                    Outcome::Call(call) => store::calls::apply_call(tx, &call, None, "")?,
                    Outcome::Dispatch(call) => store::calls::apply_dispatch(tx, &call, None, "")?,
                    Outcome::Sms {
                        id,
                        run,
                        state,
                        detail,
                        attempts,
                        part_index,
                        next_attempt_unix_ms,
                        unix_ms,
                    } => store::sms::apply_status(
                        tx,
                        id,
                        &run,
                        state,
                        &detail,
                        attempts,
                        part_index,
                        next_attempt_unix_ms,
                        unix_ms,
                    )?,
                    Outcome::Submission(submission) => {
                        store::sms::apply_submission(tx, &submission)?;
                    }
                    Outcome::Mobile(mobile) => {
                        index.allocate(tx, &mobile, now)?;
                    }
                    Outcome::Registration(record) => {
                        if let Some(mobile) =
                            index.by_individual(&record.network, record.individual_id)
                        {
                            store::mobiles::save_registration(tx, mobile, &record)?;
                            links.push(Link::Phone(
                                record.run_id.clone(),
                                record.session_id.clone(),
                                mobile,
                            ));
                        }
                    }
                    Outcome::Session {
                        kind,
                        id,
                        run,
                        session,
                        role,
                    } => links.push(Link::Record(kind, id, run, session, role)),
                    Outcome::DispatchTalker {
                        run,
                        session,
                        network,
                        individual_id,
                    } => {
                        if let Some(mobile) = index.by_individual(&network, individual_id) {
                            links.push(Link::Phone(run, session, mobile));
                        }
                    }
                    Outcome::Media { id, diagnostics } => {
                        store::calls::apply_media(tx, id, &diagnostics)?;
                    }
                    Outcome::Peer { id, peer } => {
                        store::calls::link_peer(tx, id, peer)?;
                    }
                }
            }
            Ok(())
        })?;
        drop(store);
        if !links.is_empty() {
            let mut recent = self.hub.recent.lock().map_err(|_| poisoned())?;
            for link in links {
                match link {
                    Link::Phone(run, session, mobile) => {
                        recent.link_session(&run, &session, mobile)
                    }
                    Link::Record(kind, id, run, session, role) => {
                        recent.link_record(kind, id, &run, &session, &role)
                    }
                }
            }
        }
        Ok(true)
    }

    /// Hands queued SMS to the running cell and queues the delivery reports handsets asked for.
    fn sweep(&mut self) -> Result<(), StoreError> {
        if self.swept.elapsed() < SWEEP_INTERVAL {
            return Ok(());
        }
        self.swept = Instant::now();
        let mut store = self.hub.store.lock().map_err(|_| poisoned())?;
        store.transaction(store::sms::queue_handset_reports)?;
        if self.network.is_empty() || !self.hub.link.is_attached() {
            return Ok(());
        }
        for job in store.pending_air_sms(&self.network, &self.handed)? {
            let id = job.message.id;
            if !self.hub.link.send(Command::Sms(Box::new(job))) {
                break;
            }
            self.handed.insert(id);
        }
        Ok(())
    }

    fn flush_sightings(&mut self, force: bool) -> Result<(), StoreError> {
        if self.sightings.is_empty() || (!force && self.flushed.elapsed() < SIGHTING_INTERVAL) {
            return Ok(());
        }
        self.flushed = Instant::now();
        let sightings = std::mem::take(&mut self.sightings);
        self.hub
            .store
            .lock()
            .map_err(|_| poisoned())?
            .transaction(|tx| store::mobiles::touch(tx, &sightings))
    }

    fn event(&self, event: proto::Event) -> Result<(), StoreError> {
        self.hub
            .recent
            .lock()
            .map_err(|_| poisoned())?
            .push_event(event);
        Ok(())
    }

    /// The phone an identity seen on air belongs to. Adds a phone for an identity never seen.
    fn phone(
        &mut self,
        message: &proto::L3Message,
        kind: IdentityKind,
        value: &str,
    ) -> Result<i64, StoreError> {
        if kind == IdentityKind::Imei {
            let phones = self
                .hub
                .recent
                .lock()
                .map_err(|_| poisoned())?
                .session_phones(&message.run_id, &message.session_id);
            if let [phone] = phones.as_slice()
                && self.index.imsi(*phone).is_some()
            {
                let phone = *phone;
                let index = &mut self.index;
                self.hub
                    .store
                    .lock()
                    .map_err(|_| poisoned())?
                    .transaction(|tx| index.set_imei(tx, phone, value))?;
                return Ok(phone);
            }
        }
        if let Some(phone) = self.index.find(&self.network, kind, value) {
            return Ok(phone);
        }
        let index = &mut self.index;
        let network = &self.network;
        self.hub
            .store
            .lock()
            .map_err(|_| poisoned())?
            .transaction(|tx| index.observe(tx, network, kind, value, message.unix_ms))
    }

    fn persist(&mut self, mut message: proto::L3Message) -> Result<(), StoreError> {
        if message.channel == "CCCH"
            && matches!(
                dimrs_l3::CcchMessage::parse(&message.raw_pdu),
                Ok(dimrs_l3::CcchMessage::Null)
            )
        {
            return Ok(());
        }
        if message.direction == proto::Direction::Uplink as i32
            && message.integrity == proto::Integrity::CrcValid as i32
        {
            self.hub
                .counters
                .last_uplink_unix_ms
                .fetch_max(message.unix_ms.max(0) as u64, Ordering::Relaxed);
        }
        if !self
            .hub
            .recent
            .lock()
            .map_err(|_| poisoned())?
            .is_new_broadcast(&message)
        {
            return Ok(());
        }
        self.sequence += 1;
        message.sequence = self.sequence;
        let decoded = decode::decode(message);
        let mut message = decoded.message;
        if let Some((kind, value)) = &decoded.identity {
            message.sent_identity_kind = *kind as i32;
            message.sent_identity = value.clone();
        }
        let identity = decoded.identity.filter(|(kind, value)| {
            *kind != IdentityKind::Tmsi || !value.eq_ignore_ascii_case(UNASSIGNED_TMSI)
        });
        if let Some((kind, value)) = identity.filter(|_| !message.session_id.is_empty()) {
            let phone = self.phone(&message, kind, &value)?;
            message.phone_id = Some(phone);
            self.hub
                .recent
                .lock()
                .map_err(|_| poisoned())?
                .link_session(&message.run_id, &message.session_id, phone);
        }
        let mut recent = self.hub.recent.lock().map_err(|_| poisoned())?;
        recent.push_message(message.clone());
        drop(recent);
        if let Some(phone) = message.phone_id.or_else(|| {
            self.hub.recent.lock().ok().and_then(|recent| {
                match recent
                    .session_phones(&message.run_id, &message.session_id)
                    .as_slice()
                {
                    [phone] => Some(*phone),
                    _ => None,
                }
            })
        }) {
            let sighting = self.sightings.entry(phone).or_insert(Sighting {
                unix_ms: message.unix_ms,
                channel: String::new(),
                run: String::new(),
                session: String::new(),
            });
            sighting.unix_ms = sighting.unix_ms.max(message.unix_ms);
            sighting.channel = message.channel.clone();
            sighting.run = message.run_id.clone();
            sighting.session = message.session_id.clone();
        }
        Ok(())
    }
}

enum Link {
    Phone(String, String, i64),
    Record(proto::RecordKind, i64, String, String, String),
}

fn poisoned() -> StoreError {
    StoreError::Invalid("operations storage lock poisoned")
}

pub(crate) fn run(mut ops: Ops, stop: Arc<AtomicBool>) {
    let hub = ops.hub.clone();
    let mut snapshot = hub.snapshot();
    let fft =
        rustfft::FftPlanner::<f32>::new().plan_fft_forward(super::telemetry::SPECTRUM_SAMPLES);
    let mut broadcast = BroadcastAssemblers::default();
    let mut links: HashMap<String, DcchLink> = HashMap::new();
    let mut published = Instant::now();
    let mut previous_drops = 0u64;
    let mut previous_errors = 0u64;
    let mut assembly_generation = 0u64;
    loop {
        let stopping = stop.load(Ordering::Acquire);
        let mut busy = match ops.apply_outcomes() {
            Ok(busy) => busy,
            Err(error) => {
                log::error!("operations outcome: {error}");
                ops.errors += 1;
                true
            }
        };
        if let Some((generation, event)) = hub.events.pop() {
            busy = true;
            if generation != assembly_generation {
                links.clear();
                broadcast = BroadcastAssemblers::default();
                assembly_generation = generation;
            }
            if let Err(error) = process(event, &mut ops, &mut snapshot, &mut broadcast, &mut links)
            {
                log::error!("operations journal: {error}");
                ops.errors += 1;
            }
        }
        if stopping && !busy {
            break;
        }
        if let Err(error) = ops.sweep().and_then(|()| ops.flush_sightings(false)) {
            log::error!("operations sweep: {error}");
        }
        if !busy {
            std::thread::sleep(JOURNAL_IDLE_POLL_INTERVAL);
        }
        if let Some(mut block) = hub.spectra.pop() {
            let size = block.samples.len();
            let mut scale = 0.0f32;
            for (index, sample) in block.samples.iter_mut().enumerate() {
                let window =
                    0.5 - 0.5 * (std::f32::consts::TAU * index as f32 / (size - 1) as f32).cos();
                *sample *= window;
                scale += window;
            }
            fft.process(&mut block.samples);
            let mut spectrum = proto::Spectrum {
                sample_rate_hz: block.sample_rate_hz,
                unix_ms: block.unix_ms,
                provenance: "Hann-windowed digital TX samples. Not antenna/RF power.".into(),
                ..Default::default()
            };
            for index in 0..size {
                let bin = (index + size / 2) % size;
                spectrum.offset_hz.push(
                    (index as f32 - size as f32 / 2.0) * block.sample_rate_hz as f32 / size as f32,
                );
                spectrum
                    .dbfs
                    .push(20.0 * (block.samples[bin].norm() / scale).max(1e-8).log10());
            }
            snapshot.spectrum = Some(spectrum);
            snapshot.radio.retain(|metric| metric.name != "Spectrum");
        }
        let dropped = hub.dropped.load(Ordering::Relaxed);
        let mut losses = Vec::new();
        if dropped != previous_drops {
            losses.push(format!(
                "Telemetry loss: {} additional events. Partial L2 assemblies reset.",
                dropped.saturating_sub(previous_drops)
            ));
            previous_drops = dropped;
        }
        if ops.errors != previous_errors {
            losses.push(format!(
                "Storage errors: {} updates not saved. Partial L2 assemblies reset.",
                ops.errors - previous_errors
            ));
            previous_errors = ops.errors;
        }
        if !losses.is_empty() {
            links.clear();
            broadcast = BroadcastAssemblers::default();
            for message in losses {
                let _ = ops.event(proto::Event {
                    run_id: snapshot.run_id.clone(),
                    unix_ms: unix_ms(),
                    level: EventLevel::Warning as i32,
                    component: "journal".into(),
                    message,
                    ..Default::default()
                });
            }
        }
        if published.elapsed() >= SNAPSHOT_INTERVAL {
            publish(&mut ops, &mut snapshot);
            published = Instant::now();
        }
    }
    if let Err(error) = ops.flush_sightings(true) {
        log::error!("operations sweep: {error}");
    }
    publish(&mut ops, &mut snapshot);
}

fn process(
    event: Telemetry,
    ops: &mut Ops,
    snapshot: &mut proto::Snapshot,
    broadcast: &mut BroadcastAssemblers,
    links: &mut HashMap<String, DcchLink>,
) -> Result<(), StoreError> {
    let hub = ops.hub.clone();
    let hub = &hub;
    match event {
        Telemetry::Run(initial) => {
            let revision = snapshot.revision;
            *snapshot = *initial;
            snapshot.revision = revision;
            links.clear();
            *broadcast = BroadcastAssemblers::default();
            snapshot.assignments.clear();
            snapshot.counters.clear();
            ops.sequence = 0;
        }
        Telemetry::Message(message) => ops.persist(message)?,
        Telemetry::Event(mut event) => {
            if event.run_id == *hub.run_id {
                event.run_id = snapshot.run_id.clone();
            }
            ops.event(event)?;
        }
        Telemetry::Capture(capture) => hub
            .recent
            .lock()
            .map_err(|_| poisoned())?
            .push_capture(capture),
        Telemetry::Tx(slot) => match slot.kind {
            SlotKind::Bcch => {
                for unit in slot.units {
                    if let Ok(segment) = Segment::parse(&unit)
                        && let Some(assembled) = broadcast.bcch.push(&segment)
                    {
                        ops.persist(message(
                            &slot.run_id,
                            "BCCH",
                            slot.slot,
                            assembled.octets().to_vec(),
                            Direction::Downlink,
                            Integrity::TxSubmitted,
                        ))?;
                    }
                }
            }
            SlotKind::Ccch => {
                for unit in slot.units {
                    ops.persist(message(
                        &slot.run_id,
                        "CCCH",
                        slot.slot,
                        unit.to_vec(),
                        Direction::Downlink,
                        Integrity::TxSubmitted,
                    ))?;
                }
            }
            SlotKind::Dcch | SlotKind::Tch => {
                if let Some((assignment, frame)) = slot.dedicated {
                    let session = format!(
                        "{}/{}/{}",
                        slot.run_id,
                        assignment.assigned_at_slot,
                        assignment.channel.channel_identifier
                    );
                    let key = format!("{session}/downlink");
                    let link = links.entry(key).or_default();
                    let frame = for_reassembly(frame);
                    if let Ok(DcchFrameOutcome::Message(decoded)) = link.push(&frame) {
                        let mut message = message(
                            &slot.run_id,
                            if slot.kind == SlotKind::Tch {
                                "ACCH"
                            } else {
                                "DCCH"
                            },
                            slot.slot,
                            decoded.octets.to_vec(),
                            Direction::Downlink,
                            Integrity::TxSubmitted,
                        );
                        message.session_id = session;
                        message.sapi = Some(u32::from(decoded.sapi));
                        ops.persist(message)?;
                    }
                }
            }
            SlotKind::Tcch => {
                if let Some(assignment) = slot.transfer {
                    let session = format!(
                        "{}/{}/{}",
                        slot.run_id,
                        assignment.assigned_at_slot,
                        assignment.channel.channel_identifier
                    );
                    let current = broadcast
                        .tcch
                        .entry(assignment.channel.channel_identifier)
                        .or_insert_with(|| TcchAssembly {
                            session: session.clone(),
                            segments: SegmentAssembler::new(),
                        });
                    if current.session != session {
                        current.session = session.clone();
                        current.segments = SegmentAssembler::new();
                    }
                    let assembler = &mut current.segments;
                    for unit in slot.units {
                        if let Ok(segment) = Segment::parse(&unit)
                            && let Some(assembled) = assembler.push(&segment)
                        {
                            let mut record = message(
                                &slot.run_id,
                                "TCCH",
                                slot.slot,
                                assembled.octets().to_vec(),
                                Direction::Downlink,
                                Integrity::TxSubmitted,
                            );
                            record.session_id = session.clone();
                            ops.persist(record)?;
                        }
                    }
                }
            }
            SlotKind::Unassigned => {}
        },
        Telemetry::Basic {
            channel,
            session,
            slot,
            sample_index,
            frame,
        } => {
            let frame = for_reassembly(frame);
            let raw = match links.entry(session.clone()).or_default().push(&frame) {
                Ok(DcchFrameOutcome::Message(m)) => Some((m.sapi, m.octets.to_vec())),
                Ok(DcchFrameOutcome::Retransmission) => {
                    hub.event(
                        EventLevel::Info,
                        "dcch",
                        format!("Retransmission in session {session}, SAPI {}", frame.sapi),
                    );
                    None
                }
                Ok(_) => None,
                Err(error) => {
                    hub.event(
                        EventLevel::Warning,
                        "dcch",
                        format!("Session {session}: {error}"),
                    );
                    None
                }
            };
            if let Some((sapi, raw)) = raw {
                let mut message = message(
                    session.split('/').next().unwrap_or(&hub.run_id),
                    channel,
                    slot,
                    raw,
                    Direction::Uplink,
                    Integrity::CrcValid,
                );
                message.session_id = session;
                message.sample_index = Some(sample_index);
                message.sapi = Some(u32::from(sapi));
                ops.persist(message)?;
            }
        }
        Telemetry::Handoff {
            run_id,
            source,
            target,
        } => {
            hub.recent
                .lock()
                .map_err(|_| poisoned())?
                .transfer_session(&run_id, &source, &target);
        }
        Telemetry::Gap => {
            links.clear();
            *broadcast = BroadcastAssemblers::default();
            hub.event(
                EventLevel::Warning,
                "rx",
                "Receive discontinuity. Partial L2 assemblies reset.".into(),
            );
        }
        Telemetry::Receiver {
            uplink,
            control,
            assignments,
            cfo_hz,
            evm,
        } => {
            snapshot.counters = vec![
                number("CRC-19 valid", uplink.crc_valid as f64, "", "receiver"),
                number(
                    "Channel requests",
                    control.channel_requests as f64,
                    "",
                    "control",
                ),
                number("Assignments", control.assignments as f64, "", "control"),
                number(
                    "Repeated assignments",
                    control.repeated_assignments as f64,
                    "",
                    "control",
                ),
                number(
                    "Refused assignments",
                    control.refused_for_no_channel as f64,
                    "",
                    "control",
                ),
                number(
                    "Expired assignments",
                    control.expired_assignments as f64,
                    "",
                    "control",
                ),
            ];
            snapshot.assignments = assignments
                .iter()
                .map(|a| proto::Assignment {
                    session_id: format!(
                        "{}/{}/{}",
                        snapshot.run_id, a.assigned_at_slot, a.channel.channel_identifier
                    ),
                    random_reference: a.random_reference,
                    channel_identifier: u32::from(a.channel.channel_identifier),
                    interleave: u32::from(a.channel.channel.interleave),
                    offset: u32::from(a.channel.channel.offset),
                    assigned_at_slot: a.assigned_at_slot,
                    expires_at_slot: a.expires_at_slot,
                    setup_reason: a.setup_reason.to_string(),
                })
                .collect();
            let active: HashSet<&str> = snapshot
                .assignments
                .iter()
                .map(|a| a.session_id.as_str())
                .collect();
            links.retain(|key, _| {
                active.contains(key.strip_suffix("/downlink").unwrap_or(key.as_str()))
            });
            if let Some(cfo) = cfo_hz {
                replace(
                    &mut snapshot.radio,
                    number("Last uplink CFO", cfo, "Hz", "last decoded burst"),
                );
            }
            if let Some(evm) = evm {
                replace(
                    &mut snapshot.radio,
                    number("Last uplink EVM", evm * 100.0, "%", "last decoded burst"),
                );
            }
        }
        Telemetry::State(state) => {
            snapshot.lifecycle = state as i32;
            if matches!(
                state,
                proto::Lifecycle::Starting | proto::Lifecycle::Stopped | proto::Lifecycle::Faulted
            ) {
                links.clear();
                *broadcast = BroadcastAssemblers::default();
                snapshot.assignments.clear();
            }
            hub.event(
                EventLevel::Info,
                "runtime",
                format!("Cell state: {state:?}"),
            );
        }
    }
    Ok(())
}
const DCCH_NS_SHIFT: u32 = 4;
fn for_reassembly(frame: dimrs_l2::DcchFrame) -> dimrs_l2::DcchFrame {
    let mut raw = *frame.octets();
    match frame.control {
        dimrs_l2::DcchControl::Establish | dimrs_l2::DcchControl::Echo => raw[0] = 0,
        // N(R) may advance while N(S) and payload are retransmitted.
        dimrs_l2::DcchControl::Information { ns, .. } => raw[0] = ns << DCCH_NS_SHIFT,
        _ => return frame,
    }
    dimrs_l2::DcchFrame::from_octets(frame.sapi, raw)
}

fn publish(ops: &mut Ops, snapshot: &mut proto::Snapshot) {
    let hub = ops.hub.clone();
    let c = &hub.counters;
    snapshot.unix_ms = unix_ms();
    snapshot.revision += 1;
    snapshot.slot_number = c.slot_number.load(Ordering::Relaxed);
    snapshot.slots_elapsed = c.slots.load(Ordering::Relaxed);
    snapshot.dropped_events = hub.dropped.load(Ordering::Relaxed);
    snapshot.last_rx_unix_ms = c.last_rx_unix_ms.load(Ordering::Relaxed) as i64;
    snapshot.last_uplink_unix_ms = c.last_uplink_unix_ms.load(Ordering::Relaxed) as i64;
    for (name, count) in [
        (
            "Speech units queued",
            c.speech_queued.load(Ordering::Relaxed),
        ),
        (
            "Speech units scheduled",
            c.speech_scheduled.load(Ordering::Relaxed),
        ),
    ] {
        replace(
            &mut snapshot.counters,
            number(name, count as f64, "units", "interconnect speech relay"),
        );
    }

    for (name, count) in [
        (
            "Dispatch speech units queued",
            c.dispatch_speech_queued.load(Ordering::Relaxed),
        ),
        (
            "Dispatch speech units scheduled",
            c.dispatch_speech_scheduled.load(Ordering::Relaxed),
        ),
    ] {
        replace(
            &mut snapshot.counters,
            number(name, count as f64, "units", "dispatch encoded speech relay"),
        );
    }

    snapshot.lifecycle = c.lifecycle.load(Ordering::Relaxed) as i32;
    replace(
        &mut snapshot.counters,
        number(
            "Slots submitted",
            snapshot.slots_elapsed as f64,
            "slots",
            "runtime",
        ),
    );
    for (name, bits, unit) in [
        ("TX peak magnitude", &c.peak_bits, "FS complex magnitude"),
        ("Final I/Q peak", &c.component_bits, "FS per component"),
        ("TX RMS", &c.rms_bits, "FS"),
        ("TX PAPR", &c.papr_bits, "dB"),
    ] {
        let value = f32::from_bits(bits.load(Ordering::Relaxed));
        if value.is_finite() && snapshot.slots_elapsed > 0 {
            replace(
                &mut snapshot.radio,
                number(
                    name,
                    f64::from(value),
                    unit,
                    "transmitted samples since start",
                ),
            );
        } else {
            replace(
                &mut snapshot.radio,
                unavailable(name, "No transmitted samples"),
            );
        }
    }
    for (name, value, unit) in [
        (
            "RX queue occupancy",
            c.rx_queue_samples.load(Ordering::Relaxed),
            "samples",
        ),
        (
            "RX queue high water",
            c.rx_high_water_samples.load(Ordering::Relaxed),
            "samples",
        ),
        (
            "RX dropped samples",
            c.rx_drops.load(Ordering::Relaxed),
            "samples",
        ),
        (
            "RX overflow reports",
            c.rx_overflows.load(Ordering::Relaxed),
            "reports",
        ),
    ] {
        replace(
            &mut snapshot.radio,
            number(name, value as f64, unit, "reader queue"),
        );
    }
    for (name, value) in [
        ("TX underflows", c.underflows.load(Ordering::Relaxed)),
        ("TX late packets", c.late_packets.load(Ordering::Relaxed)),
        (
            "TX dropped packets",
            c.dropped_packets.load(Ordering::Relaxed),
        ),
        (
            "TX sequence errors",
            c.sequence_errors.load(Ordering::Relaxed),
        ),
    ] {
        replace(
            &mut snapshot.radio,
            if c.has_health.load(Ordering::Relaxed) {
                number(name, value as f64, "", "radio HAL")
            } else {
                unavailable(name, "Backend health counters unavailable")
            },
        );
    }
    if let Ok(store) = hub.store.try_lock()
        && let Ok(revision) = store.revision()
    {
        ops.store_revision = revision;
    }
    if let Ok(recent) = hub.recent.lock() {
        snapshot.records_revision = ops.store_revision.wrapping_add(recent.revision());
    }
    hub.snapshots.send_replace(Arc::new(snapshot.clone()));
}
fn replace(metrics: &mut Vec<Metric>, metric: Metric) {
    if let Some(existing) = metrics.iter_mut().find(|m| m.name == metric.name) {
        *existing = metric;
    } else {
        metrics.push(metric);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::dcch::DCCH_OCTETS;
    use dimrs_l2::DcchFrame;
    use std::path::Path;
    fn frame(control: u8, more: bool, payload: &[u8]) -> DcchFrame {
        let mut raw = [0u8; DCCH_OCTETS];
        raw[0] = control;
        raw[1] = payload.len() as u8 | if more { 0x80 } else { 0 };
        raw[2..2 + payload.len()].copy_from_slice(payload);
        DcchFrame::from_octets(0, raw)
    }
    #[test]
    fn null_fill_is_not_persisted_or_assigned_a_sequence() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let mut ops = Ops::new(hub.clone(), None).unwrap();
        ops.persist(message(
            "test",
            "CCCH",
            0,
            dimrs_l3::CcchMessage::Null
                .encode()
                .unwrap()
                .unwrap()
                .to_vec(),
            Direction::Downlink,
            Integrity::TxSubmitted,
        ))
        .unwrap();
        assert_eq!(ops.sequence, 0);
        assert!(
            hub.recent
                .lock()
                .unwrap()
                .messages(&proto::MessageQuery {
                    limit: 20,
                    ..Default::default()
                })
                .unwrap()
                .messages
                .is_empty()
        );
        journal.finish();
    }

    #[test]
    fn activity_status_distinguishes_received_samples_from_valid_decoded_uplink() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let mut ops = Ops::new(hub.clone(), None).unwrap();
        for (direction, integrity, time) in [
            (
                proto::Direction::Downlink,
                proto::Integrity::TxSubmitted,
                500,
            ),
            (proto::Direction::Uplink, proto::Integrity::CrcFailed, 400),
            (proto::Direction::Uplink, proto::Integrity::CrcValid, 100),
            (proto::Direction::Uplink, proto::Integrity::CrcValid, 50),
        ] {
            ops.persist(proto::L3Message {
                direction: direction as i32,
                integrity: integrity as i32,
                unix_ms: time,
                raw_pdu: vec![5, 8],
                ..Default::default()
            })
            .unwrap();
        }
        hub.counters.last_rx_unix_ms.store(200, Ordering::Relaxed);
        let mut snapshot = hub.snapshot();
        publish(&mut ops, &mut snapshot);
        assert_eq!(snapshot.last_rx_unix_ms, 200);
        assert_eq!(snapshot.last_uplink_unix_ms, 100);
        journal.finish();
    }

    #[test]
    fn tcch_and_bcch_with_the_same_segment_tag_reassemble_separately() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let source = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::IncomingResponse,
                    random_reference: 1,
                },
                dimrs_coding::SlotNumber::new(0).unwrap(),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        let transfer = control
            .reserve_transfer(source, 0x31, dimrs_l3::ie::ChannelType::TchSingleUser, 0)
            .unwrap();
        let bcch = config.system_information_0().unwrap().encode().unwrap();
        let tcch = [6, 0x1F, 0xD3, 0xA4, 0x60, 0x70, 0, 0x86, 2, 0x37, 0x42];
        let bcch_segments = dimrs_l2::MessageSegments::new(&bcch, 0, 0)
            .unwrap()
            .map(|s| s.to_pdu())
            .collect::<Vec<_>>();
        let tcch_segments = dimrs_l2::MessageSegments::new(&tcch, 0, 0)
            .unwrap()
            .map(|s| s.to_pdu())
            .collect::<Vec<_>>();
        assert_eq!(bcch_segments.len(), 2);
        let mut snapshot = hub.snapshot();
        let mut broadcast = BroadcastAssemblers::default();
        let mut links = HashMap::new();
        let mut ops = Ops::new(hub.clone(), None).unwrap();
        for (kind, units, assignment) in [
            (SlotKind::Bcch, [bcch_segments[0]; 3], None),
            (SlotKind::Tcch, [tcch_segments[1]; 3], Some(transfer.target)),
            (SlotKind::Bcch, [bcch_segments[1]; 3], None),
            (SlotKind::Tcch, [tcch_segments[0]; 3], Some(transfer.target)),
        ] {
            process(
                Telemetry::Tx(super::super::telemetry::TxSlot {
                    run_id: hub.run_id.clone(),
                    slot: 1,
                    kind,
                    transfer: assignment,
                    dedicated: None,
                    units,
                }),
                &mut ops,
                &mut snapshot,
                &mut broadcast,
                &mut links,
            )
            .unwrap();
        }
        let recent = hub.recent.lock().unwrap();
        let store = hub.store.lock().unwrap();
        let records = recent
            .messages(&proto::MessageQuery {
                limit: 20,
                ..Default::default()
            })
            .unwrap()
            .messages;
        assert_eq!(records.len(), 2);
        assert!(
            records
                .iter()
                .any(|r| r.channel == "BCCH" && r.raw_pdu.starts_with(&bcch))
        );
        assert!(records.iter().any(|r| r.channel == "TCCH"
            && r.raw_pdu.starts_with(&tcch)
            && !r.session_id.is_empty()));
        assert_eq!(broadcast.tcch.len(), 1);
        drop(store);
        drop(recent);
        journal.finish();
    }

    #[test]
    fn traffic_handoff_uses_the_cell_run_instead_of_the_journal_startup_run() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let run = "cell-run";
        let source = format!("{run}/100/98");
        let target = format!("{run}/200/25");
        let mut snapshot = hub.snapshot();
        snapshot.run_id = run.into();
        let mut broadcast = BroadcastAssemblers::default();
        let mut links = HashMap::new();
        let mut ops = Ops::new(hub.clone(), None).unwrap();
        let opening = proto::L3Message {
            run_id: run.into(),
            session_id: source.clone(),
            ..Default::default()
        };
        let phone = ops
            .phone(&opening, IdentityKind::Imsi, "316010123450001")
            .unwrap();
        hub.recent.lock().unwrap().link_session(run, &source, phone);
        for event in [
            Telemetry::Handoff {
                run_id: run.into(),
                source,
                target: target.clone(),
            },
            Telemetry::Basic {
                channel: "ACCH",
                session: target,
                slot: 373,
                sample_index: 0,
                frame: frame(0, false, &[0x83, 0x41]),
            },
        ] {
            process(event, &mut ops, &mut snapshot, &mut broadcast, &mut links).unwrap();
        }
        let recent = hub.recent.lock().unwrap();
        let store = hub.store.lock().unwrap();
        let records = recent
            .messages(&proto::MessageQuery {
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        let alerting = records
            .messages
            .iter()
            .find(|message| message.name == "Alerting")
            .unwrap();
        assert_eq!(alerting.channel, "ACCH");
        assert_eq!(
            alerting.phone_id,
            Some(store.phones(&recent).unwrap()[0].id)
        );
        drop(store);
        drop(recent);
        journal.finish();
    }

    #[test]
    fn receiver_updates_preserve_assemblies_for_the_active_run() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let mut snapshot = hub.snapshot();
        snapshot.run_id = "active-run".into();
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let assignment = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 1,
                },
                dimrs_coding::SlotNumber::new(0).unwrap(),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        let session = format!(
            "{}/{}/{}",
            snapshot.run_id, assignment.assigned_at_slot, assignment.channel.channel_identifier
        );
        let mut broadcast = BroadcastAssemblers::default();
        let mut links = HashMap::new();
        let mut ops = Ops::new(hub.clone(), None).unwrap();
        for event in [
            Telemetry::Basic {
                channel: "DCCH",
                session: session.clone(),
                slot: 1,
                sample_index: 0,
                frame: frame(0, true, &[0x05]),
            },
            Telemetry::Receiver {
                uplink: Default::default(),
                control: control.summary(),
                assignments: vec![assignment],
                cfo_hz: None,
                evm: None,
            },
            Telemetry::Basic {
                channel: "DCCH",
                session: session.clone(),
                slot: 13,
                sample_index: 100,
                frame: frame(0x10, false, &[0x21]),
            },
        ] {
            process(event, &mut ops, &mut snapshot, &mut broadcast, &mut links).unwrap();
        }
        let records = hub
            .recent
            .lock()
            .unwrap()
            .messages(&proto::MessageQuery {
                limit: 20,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(records.messages.len(), 1);
        assert_eq!(records.messages[0].raw_pdu, [0x05, 0x21]);
        assert_eq!(records.messages[0].session_id, session);
        assert_eq!(records.messages[0].run_id, "active-run");
        assert_eq!(snapshot.assignments[0].session_id, session);
        journal.finish();
    }

    #[test]
    fn l3_spans_windows_retransmissions_are_not_duplicates_and_gaps_reset_links() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let mut snapshot = hub.snapshot();
        let mut broadcast = BroadcastAssemblers::default();
        let mut links = HashMap::new();
        let mut ops = Ops::new(hub.clone(), None).unwrap();
        let bytes = [
            0x05, 0x24, 0x04, 0x03, 0x05, 0x09, 0x80, 0x05, 0xf4, 0xAB, 0xCD, 0xEF, 0x10, 0x20,
            0x03, 0, 0x04, 0x40,
        ];
        let first = frame(0x00, true, &bytes[..9]);
        let second = frame(0x10, false, &bytes[9..]);
        for frame in [first, first, second, second] {
            process(
                Telemetry::Basic {
                    channel: "DCCH",
                    session: "one/assignment/61".into(),
                    slot: 12,
                    sample_index: 400,
                    frame,
                },
                &mut ops,
                &mut snapshot,
                &mut broadcast,
                &mut links,
            )
            .unwrap();
        }
        let records = hub
            .recent
            .lock()
            .unwrap()
            .messages(&proto::MessageQuery {
                limit: 20,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(records.messages.len(), 1);
        assert_eq!(records.messages[0].raw_pdu, bytes);
        assert!(records.messages[0].phone_id.is_some());
        process(
            Telemetry::Basic {
                channel: "DCCH",
                session: "new/assignment/61".into(),
                slot: 24,
                sample_index: 800,
                frame: first,
            },
            &mut ops,
            &mut snapshot,
            &mut broadcast,
            &mut links,
        )
        .unwrap();
        process(
            Telemetry::Gap,
            &mut ops,
            &mut snapshot,
            &mut broadcast,
            &mut links,
        )
        .unwrap();
        process(
            Telemetry::Basic {
                channel: "DCCH",
                session: "new/assignment/61".into(),
                slot: 36,
                sample_index: 1200,
                frame: second,
            },
            &mut ops,
            &mut snapshot,
            &mut broadcast,
            &mut links,
        )
        .unwrap();
        let records = hub
            .recent
            .lock()
            .unwrap()
            .messages(&proto::MessageQuery {
                limit: 20,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(records.messages.len(), 2);
        assert_ne!(records.messages[0].raw_pdu, bytes);
        assert!(records.messages[0].phone_id.is_none());
        journal.finish();
    }
    #[test]
    fn registration_messages_keep_direction_and_phone_association_without_repeated_echoes() {
        let yaml = include_str!("../../tests/data/bts.example.yaml");
        let config = crate::BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            "bts.example.yaml".into(),
        )
        .unwrap();
        let mut run = hub.clone();
        run.run_id = std::sync::Arc::new("active-run".into());
        let mut snapshot = hub.snapshot();
        snapshot.run_id = (*run.run_id).clone();
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let assignment = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 1,
                },
                dimrs_coding::SlotNumber::new(0).unwrap(),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        let request = [
            0x05, 0x80, 0x05, 0x08, 0x39, 0x61, 0x10, 0x10, 0x32, 0x54, 0x00, 0x10, 0x01, 0xF1,
            0x52, 0x01, 0x06,
        ];
        let accept = [0x05, 0x81, 0, 0xF1, 0x10, 0, 5, 0x16, 0x12, 0x34, 0x56];
        let mut broadcast = BroadcastAssemblers::default();
        let mut links = HashMap::new();
        let mut ops = Ops::new(hub.clone(), None).unwrap();
        for _ in 0..2 {
            process(
                Telemetry::Basic {
                    channel: "DCCH",
                    session: run.session(&assignment),
                    slot: 1,
                    sample_index: 1500,
                    frame: frame(0xC2, false, &request),
                },
                &mut ops,
                &mut snapshot,
                &mut broadcast,
                &mut links,
            )
            .unwrap();
            process(
                Telemetry::Tx(super::super::telemetry::TxSlot {
                    run_id: run.run_id.clone(),
                    slot: 1,
                    kind: SlotKind::Dcch,
                    transfer: None,
                    units: [[0; dimrs_l2::segment_assembler::PDU_OCTETS];
                        dimrs_l2::ccch::UNITS_PER_SLOT],
                    dedicated: Some((assignment, frame(0xC4, false, &request))),
                }),
                &mut ops,
                &mut snapshot,
                &mut broadcast,
                &mut links,
            )
            .unwrap();
        }
        process(
            Telemetry::Tx(super::super::telemetry::TxSlot {
                run_id: run.run_id.clone(),
                slot: 13,
                kind: SlotKind::Dcch,
                transfer: None,
                units: [[0; dimrs_l2::segment_assembler::PDU_OCTETS];
                    dimrs_l2::ccch::UNITS_PER_SLOT],
                dedicated: Some((assignment, frame(0, false, &accept))),
            }),
            &mut ops,
            &mut snapshot,
            &mut broadcast,
            &mut links,
        )
        .unwrap();
        let recent = hub.recent.lock().unwrap();
        let store = hub.store.lock().unwrap();
        let records = recent
            .messages(&proto::MessageQuery {
                limit: 20,
                ..Default::default()
            })
            .unwrap()
            .messages;
        assert_eq!(records.len(), 3);
        let phones = store.phones(&recent).unwrap();
        assert_eq!(phones.len(), 1);
        assert_eq!(phones[0].identity, "316010123450001");
        assert!(
            records
                .iter()
                .all(|record| record.phone_id == records[0].phone_id)
        );
        assert_eq!(
            records
                .iter()
                .filter(|r| r.direction == Direction::Uplink as i32)
                .count(),
            1
        );
        assert_eq!(records[0].raw_pdu, accept);
        drop(store);
        drop(recent);
        journal.finish();
    }
}
