//! The end-to-end test of the base station: run the whole cell against the file radio, then play
//! the recording back through `dimrs-rx` and require the configured cell to come out the other
//! side.
//!
//! The run is the production one. [`dimrs_bts::run`] opens the radio through `sdr-hal`, builds the
//! slot clock, drives the downlink scheduler slot by slot and writes every sample the modulator
//! produced to a WAV. The test then reads that WAV back with `dimrs_rx::IqFileRadio` and decodes
//! it with [`BatchReceiver`].
//!
//! What it proves:
//!
//! - The receiver recovers the color code, the slot numbering and the PCCH placement from the
//!   transmission alone, with no configuration passed to it, and they are the configured ones.
//! - Every slot descriptor passes CRC-16, so the control channel transmits continuously.
//! - System Information 0 and 1 reassemble from the BCCH and decode back to the configured cell
//!   identity, location areas, access parameters and neighbor.
//! - The BCCH and CCCH slots are exactly where the configuration puts them, and every
//!   control-channel protocol unit passes CRC-21.
//! - An Immediate Assignment built by the control logic from a synthesized Channel Request goes
//!   out on the CCCH and decodes back with the handset's own Random Reference.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use num_complex::Complex32;

use dimrs_bts::capture::{Trigger, TriggerReason};
use dimrs_bts::clock::{SharedSlotClock, SlotClock};
use dimrs_bts::config::BtsConfig;
use dimrs_bts::control::{AccessOutcome, ControlPlane};
use dimrs_bts::downlink::{DownlinkScheduler, SlotKind};
use dimrs_bts::{RunOptions, run};
use dimrs_coding::SlotNumber;
use dimrs_l2::{PcchChannel, PcchSchedule, SdbType};
use dimrs_l3::{BroadcastMessage, CcchMessage, ChannelRequest, SetupReason};
use dimrs_phy::FrontEndConfig;
use dimrs_phy::prep::{CenterMode, PrepConfig, SymbolRateMode};
use dimrs_rx::layer2::{BroadcastChannel, Layer2EventKind};
use dimrs_rx::{BatchConfig, BatchOutput, BatchReceiver, IqFileRadio};
use sdr_hal::Radio;

const EXAMPLE: &str = include_str!("data/full.yaml");

/// Slots transmitted. 480 slots is 7.2 s, 20 BCCH slots and 60 CCCH slots at the configured
/// placement, which is enough for both System Information messages to come round twice.
const SLOTS: u64 = 480;
const FIRST_SN: u32 = 1000;
const FRAME0: u8 = 79;
const UNITS_PER_SLOT: usize = 3;
/// The configured placement puts a PCCH slot every 6 and a BCCH slot every 24.
const EXPECTED_PCCH_SLOTS: u64 = SLOTS / 6;
const EXPECTED_BCCH_SLOTS: u64 = SLOTS / 24;

struct Workspace {
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dimrs-bts-loopback-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("the temporary directory is writable");
        Self { dir }
    }

    fn wav(&self) -> PathBuf {
        self.dir.join("downlink.wav")
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn config(wav: &Path, dir: &Path) -> BtsConfig {
    let text = EXAMPLE
        .replace(
            "  kind: noop\n",
            &format!("  kind: file_output\n  path: {}\n", wav.display()),
        )
        .replace("  dir: captures/bts", &format!("  dir: {}", dir.display()));
    BtsConfig::parse(&text, Path::new("full.yaml")).expect("the example cell is valid")
}

fn read_wav(path: &Path) -> (Vec<Complex32>, u32) {
    let radio = IqFileRadio::from_path(path).expect("the recording is a stereo I/Q WAV");
    let rate_hz = radio.sample_rate_hz();
    let (_tx, rx) = Box::new(radio).split().expect("a file radio splits");
    let mut rx = rx.expect("a file radio has a receive half");
    let mut samples = Vec::new();
    let mut block = vec![Complex32::new(0.0, 0.0); 1 << 16];
    loop {
        let read = rx
            .read(&mut block, sdr_hal::ReadTimeout::NonBlocking)
            .expect("the recording reads");
        if read.samples_read == 0 {
            return (samples, rate_hz);
        }
        samples.extend_from_slice(&block[..read.samples_read]);
    }
}

/// The receiver with no band search and no symbol-rate measurement, because the transmitter is
/// centered at exactly 4000 Bd by construction.
fn receive(samples: &[Complex32], rate_hz: u32) -> BatchOutput {
    BatchReceiver::new(BatchConfig {
        front_end: FrontEndConfig {
            prep: PrepConfig {
                center: CenterMode::Fixed { offset_hz: 0.0 },
                symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
            },
            ..FrontEndConfig::default()
        },
        ..BatchConfig::default()
    })
    .run(samples, rate_hz)
    .expect("the recording is long enough for every front-end stage")
}

fn transmit_and_receive(workspace: &Workspace) -> (BtsConfig, BatchOutput) {
    let config = config(&workspace.wav(), &workspace.dir);
    let summary = run(
        &config,
        RunOptions::for_slots(SLOTS).starting_at(SlotNumber::new(FIRST_SN).unwrap(), FRAME0),
    )
    .expect("the file radio run completes");
    println!("transmitted {summary}");
    assert_eq!(summary.downlink.slots, SLOTS);
    assert_eq!(summary.downlink.bcch_slots, EXPECTED_BCCH_SLOTS);
    assert_eq!(
        summary.downlink.ccch_slots,
        EXPECTED_PCCH_SLOTS - EXPECTED_BCCH_SLOTS
    );
    assert_eq!(
        summary.downlink.unassigned_slots,
        SLOTS - EXPECTED_PCCH_SLOTS
    );
    // A file radio cannot receive, so nothing ran on the uplink side.
    assert_eq!(summary.uplink, Default::default());

    let (samples, rate_hz) = read_wav(&workspace.wav());
    assert_eq!(rate_hz, config.radio.sample_rate_hz);
    // One slot of trailing pulse tail beyond the slots transmitted.
    let samples_per_slot = config.samples_per_slot().unwrap() as usize;
    assert!(
        samples.len() >= SLOTS as usize * samples_per_slot,
        "{} samples for {SLOTS} slots of {samples_per_slot}",
        samples.len()
    );

    let out = receive(&samples, rate_hz);
    println!(
        "received {} evm={:.2}% papr={:?}dB",
        out.record.summary,
        out.data_evm * 100.0,
        summary.papr_db
    );
    (config, out)
}

#[test]
fn group_call_messages_cross_the_production_downlink_with_their_group_partial_ids() {
    let config = BtsConfig::parse(EXAMPLE, Path::new("full.yaml")).unwrap();
    let expected = [
        "0713123456000064000000",
        "0711000064000000000000",
        "0714003456000064215925",
        "0717000000000064800000",
    ]
    .map(|hex| {
        let bytes = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        CcchMessage::parse(&bytes).unwrap()
    });
    let mut scheduler = DownlinkScheduler::new(&config).unwrap();
    for message in &expected {
        assert!(scheduler.ccch_queue().push(dimrs_l2::CcchUnit::new(
            message.encode().unwrap().unwrap(),
            message.partial_id().unwrap(),
        )));
    }
    let mut samples = Vec::new();
    for slot in 0..SLOTS {
        let scheduled = scheduler
            .next_slot(SlotNumber::new(slot as u32).unwrap(), FRAME0)
            .unwrap();
        samples.extend_from_slice(scheduled.samples);
    }
    samples.extend_from_slice(scheduler.flush());
    let output = receive(&samples, config.radio.sample_rate_hz);
    let actual = output
        .record
        .events
        .iter()
        .filter_map(|event| {
            let Layer2EventKind::Ccch(unit) = &event.kind else {
                return None;
            };
            let message = unit.message.as_ref().ok()?;
            if matches!(
                message,
                CcchMessage::GroupCallIncomingRequest(_)
                    | CcchMessage::GroupCallAccept(_)
                    | CcchMessage::GroupCallGrant(_)
                    | CcchMessage::GroupCallComplete(_)
            ) {
                assert_eq!(unit.partial_id, message.partial_id());
                Some(*message)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

#[test]
fn both_handset_pages_decode_on_their_subchannels_after_slot_number_wrap() {
    const RATE_HZ: u32 = 800_000;
    const START_SN: u32 = 30_000;
    const QUEUE_AT_SLOT: u64 = 300;
    const HANDSETS: [(&str, u32, u8); 2] = [
        ("316010123450001", 0x7000_0001, 1),
        ("316010123450003", 0x7000_0002, 3),
    ];
    let mut config = BtsConfig::parse(EXAMPLE, Path::new("full.yaml")).unwrap();
    config.radio.sample_rate_hz = RATE_HZ;
    let mut scheduler = DownlinkScheduler::new(&config).unwrap();
    let mut samples = Vec::new();
    for slot in 0..SLOTS {
        if slot == QUEUE_AT_SLOT {
            for (imsi, tmsi, _) in HANDSETS {
                let page = dimrs_l3::ccch::PageRequest {
                    mobile_identity: dimrs_l3::ie::MobileIdentity::Tmsi(tmsi),
                };
                assert!(scheduler.ccch_queue().push_page_for_imsi(
                    dimrs_l2::CcchUnit::page_request(page.encode().unwrap()),
                    imsi,
                ));
            }
        }
        let sn = (START_SN + slot as u32) % u32::from(SlotNumber::COUNT);
        let scheduled = scheduler
            .next_slot(SlotNumber::new(sn).unwrap(), FRAME0)
            .unwrap();
        samples.extend_from_slice(scheduled.samples);
    }
    samples.extend_from_slice(scheduler.flush());
    let output = receive(&samples, RATE_HZ);
    assert_eq!(output.record.summary.sdb_crc_valid, SLOTS as usize);
    let schedule = output.record.pcch.unwrap();
    let mut pages = Vec::new();
    for event in &output.record.events {
        let Layer2EventKind::Ccch(unit) = &event.kind else {
            continue;
        };
        let Ok(CcchMessage::PageRequest(page)) = &unit.message else {
            continue;
        };
        let dimrs_l3::ie::MobileIdentity::Tmsi(tmsi) = page.mobile_identity else {
            panic!("expected TMSI paging");
        };
        let (_, _, subchannel) = HANDSETS.iter().find(|(_, id, _)| *id == tmsi).unwrap();
        assert_eq!(
            unit.partial_id,
            Some(dimrs_l2::ccch::PARTIAL_ID_PAGE_REQUEST)
        );
        assert_eq!(
            schedule.paging_subchannel(SlotNumber::new(u32::from(event.sn)).unwrap(), 9),
            Some(*subchannel),
        );
        pages.push(tmsi);
    }
    pages.sort_unstable();
    assert_eq!(pages, HANDSETS.map(|(_, tmsi, _)| tmsi));
}

#[test]
fn a_recorded_run_decodes_back_to_the_configured_cell() {
    let workspace = Workspace::new("cell");
    let (config, out) = transmit_and_receive(&workspace);
    let record = &out.record;

    assert_eq!(record.color_code, config.color_code().unwrap());
    assert_eq!(
        record
            .slot_numbering
            .expect("BCCH descriptors carry SN")
            .sn0,
        SlotNumber::new(FIRST_SN).unwrap()
    );
    assert_eq!(
        record.pcch,
        Some(PcchSchedule {
            pcch_interleave: dimrs_bts::protocol::PCCH_INTERLEAVE,
            bcch_interleave: dimrs_bts::protocol::BCCH_INTERLEAVE,
            offset: dimrs_bts::protocol::PCCH_OFFSET,
        })
    );

    assert_eq!(record.slots.len(), SLOTS as usize);
    assert_eq!(record.summary.sdb_crc_valid, SLOTS as usize);
    assert_eq!(
        record.summary.sdb_count(SdbType::Bcch),
        EXPECTED_BCCH_SLOTS as usize
    );
    assert_eq!(
        record.summary.sdb_count(SdbType::Ccch),
        (EXPECTED_PCCH_SLOTS - EXPECTED_BCCH_SLOTS) as usize
    );
    assert_eq!(
        record.summary.sdb_count(SdbType::Unassigned),
        (SLOTS - EXPECTED_PCCH_SLOTS) as usize
    );

    assert_eq!(record.summary.pcch_slots, EXPECTED_PCCH_SLOTS as usize);
    assert_eq!(
        record.summary.ptu_crc_valid,
        EXPECTED_PCCH_SLOTS as usize * UNITS_PER_SLOT
    );
    assert_eq!(
        record.summary.bcch_ptu_crc_valid,
        EXPECTED_BCCH_SLOTS as usize * UNITS_PER_SLOT
    );
    assert_eq!(
        record.summary.ccch_ptu_crc_valid,
        (EXPECTED_PCCH_SLOTS - EXPECTED_BCCH_SLOTS) as usize * UNITS_PER_SLOT
    );
}

#[test]
fn the_bcch_and_ccch_slots_are_where_the_configuration_puts_them() {
    let workspace = Workspace::new("schedule");
    let (config, out) = transmit_and_receive(&workspace);
    let schedule = config.pcch_schedule();
    let scheduler = DownlinkScheduler::new(&config).expect("the example cell is valid");

    let mut counted = (0usize, 0usize, 0usize);
    for slot in &out.record.slots {
        let sn = slot.sn.expect("slot numbering was recovered");
        let sdb_type = SdbType::of(&slot.sdb.expect("every descriptor passes CRC-16").bits);
        let (want_type, want_kind) = match schedule.channel(sn) {
            Some(PcchChannel::Bcch) => (SdbType::Bcch, SlotKind::Bcch),
            Some(PcchChannel::Ccch) => (SdbType::Ccch, SlotKind::Ccch),
            None => (SdbType::Unassigned, SlotKind::Unassigned),
        };
        assert_eq!(sdb_type, want_type, "SN {sn} carried the wrong channel");
        assert_eq!(
            scheduler.slot_kind(sn),
            want_kind,
            "the scheduler and the placement disagree about SN {sn}"
        );
        match want_kind {
            SlotKind::Bcch => counted.0 += 1,
            SlotKind::Ccch => counted.1 += 1,
            SlotKind::Unassigned => counted.2 += 1,
            SlotKind::Dcch => panic!("unassigned test cell emitted dedicated control"),
            SlotKind::Tcch | SlotKind::Tch => {
                panic!("unassigned test cell emitted traffic control")
            }
        }
    }
    assert_eq!(
        counted,
        (
            EXPECTED_BCCH_SLOTS as usize,
            (EXPECTED_PCCH_SLOTS - EXPECTED_BCCH_SLOTS) as usize,
            (SLOTS - EXPECTED_PCCH_SLOTS) as usize
        )
    );
}

#[test]
fn the_broadcast_decodes_to_the_configured_cell_identity_and_access_parameters() {
    let workspace = Workspace::new("broadcast");
    let (config, out) = transmit_and_receive(&workspace);
    let layer2 = &out.record.layer2;
    assert_eq!(layer2.segment_errors, 0);
    assert_eq!(layer2.broadcast_parse_errors, 0);
    assert!(
        layer2.system_information_0 >= 2 && layer2.system_information_1 >= 2,
        "{} SI0 and {} SI1 reassembled from {EXPECTED_BCCH_SLOTS} BCCH slots",
        layer2.system_information_0,
        layer2.system_information_1
    );

    let mut si0 = None;
    let mut si1 = None;
    for event in &out.record.events {
        let Layer2EventKind::Broadcast(broadcast) = &event.kind else {
            continue;
        };
        assert_eq!(broadcast.channel, BroadcastChannel::Bcch);
        match broadcast.message.as_ref().expect("the broadcast parses") {
            BroadcastMessage::SystemInformation0(m) => si0 = Some(m.clone()),
            BroadcastMessage::SystemInformation1(m) => si1 = Some(m.clone()),
            other => panic!("the BCCH carried {other:?}"),
        }
    }

    let si0 = si0.expect("System Information 0 came off the air");
    assert_eq!(
        si0.cell_identifier.network,
        config.system_information_0().unwrap().network
    );
    assert_eq!(
        si0.cell_identifier.local_lai,
        config.cell.location_area.interconnect
    );
    assert_eq!(si0.cell_identifier.cell_id, config.cell.cell_id);
    assert_eq!(
        si0.regional_networks,
        vec![config.cell.regional_network_code]
    );
    assert_eq!(si0.operator_ids, config.cell.operator_codes);

    let si1 = si1.expect("System Information 1 came off the air");
    assert!(
        si1.optional_ies
            .iter()
            .any(|ie| matches!(ie, dimrs_l3::optional_ie::OptionalIe::LocalTime(_)))
    );
    assert_eq!(
        si1.location_areas_interconnect,
        vec![config.cell.location_area.interconnect]
    );
    assert_eq!(
        si1.location_areas_dispatch,
        vec![config.cell.location_area.dispatch]
    );
    assert_eq!(si1.service_area_id, config.cell.service_area_id);
    assert_eq!(si1.cell_basic.color_code, config.cell.color_code);
    assert_eq!(si1.cell_basic.pcch_carrier, config.cell.carrier);
    assert_eq!(si1.cell_access.max_tx, dimrs_bts::protocol::ACCESS_MAX_TX);
    assert_eq!(
        si1.cell_access.fixed_wait_time_ms,
        dimrs_bts::protocol::ACCESS_FIXED_WAIT_MS
    );
    assert_eq!(
        si1.cell_access.initial_rtx_time_ms,
        dimrs_bts::protocol::ACCESS_INITIAL_RTX_MS
    );
    assert_eq!(
        si1.cell_access.max_rtx_time_ms,
        dimrs_bts::protocol::ACCESS_MAX_RTX_MS
    );
    assert_eq!(
        si1.cell_access.pa_nsub,
        dimrs_bts::protocol::PAGING_SUBCHANNELS
    );
    assert_eq!(si1.cell_access.t3206_h, dimrs_bts::protocol::T3206_HOURS);
    assert_eq!(si1.cell_access.t3212_h, dimrs_bts::protocol::T3212_HOURS);
    assert_eq!(si1.cell_access.t3130_s, dimrs_bts::protocol::T3130_SECONDS);
    assert_eq!(si1.cell_access.t3132_s, dimrs_bts::protocol::T3132_SECONDS);
    assert_eq!(si1.cell_access.act, dimrs_bts::protocol::ACCESS_ACT);
    assert_eq!(si1.cell_access.att, dimrs_bts::protocol::ACCESS_ATT);
    assert_eq!(si1.cell_access.re, dimrs_bts::protocol::ACCESS_RE);
}

/// The cell's answer to a Channel Request, through the modulator and back off the air: the
/// Immediate Assignment the control logic builds is the one a receiver reads out of the CCCH
/// slot, and it includes the handset's own Random Reference.
#[test]
fn a_channel_request_produces_an_immediate_assignment_echoing_the_random_reference() {
    const RANDOM_REFERENCE: u32 = 0x5A_1234;
    const BURST_SN: u32 = 18;
    const BURST_SUB_SLOT: u8 = 1;

    let workspace = Workspace::new("assignment");
    let config = config(&workspace.wav(), &workspace.dir);
    let mut control = ControlPlane::new(&config).expect("the example cell has a channel pool");
    let outcome = control
        .on_channel_request(
            ChannelRequest {
                setup_reason: SetupReason::Registration,
                random_reference: RANDOM_REFERENCE,
            },
            SlotNumber::new(BURST_SN).unwrap(),
            BURST_SUB_SLOT,
            0,
        )
        .expect("the assignment encodes");
    let AccessOutcome::Assigned { assignment, unit } = outcome else {
        panic!("expected an assignment, got {outcome:?}");
    };

    let mut recorder = dimrs_bts::capture::CaptureRecorder::new(
        &config.capture,
        config.uplink_frequency_hz(),
        config.radio.sample_rate_hz,
    );
    assert!(recorder.is_armed());
    assert!(
        recorder
            .trigger(&Trigger::new(TriggerReason::Assignment, 24).with_assignment(&assignment))
            .expect("the capture opens")
    );
    recorder
        .push(&vec![Complex32::new(0.0, 0.0); 1024])
        .expect("samples are written");
    recorder.finish().expect("the capture closes");
    assert_eq!(recorder.summary().files_written, 1);

    let mut scheduler = DownlinkScheduler::new(&config).expect("the example cell is valid");
    assert!(scheduler.ccch_queue().push(unit));
    let clock = SlotClock::new(
        config.radio.sample_rate_hz,
        config.samples_per_slot().unwrap(),
        SlotNumber::new(FIRST_SN).unwrap(),
        FRAME0,
    );
    let shared = SharedSlotClock::new(&clock);
    let mut samples = Vec::new();
    let mut sent_in_slot = None;
    for slot in 0..SLOTS {
        let sn = shared.slot_number_at(slot);
        let scheduled = scheduler
            .next_slot(sn, shared.frame_number())
            .expect("the slot builds");
        if scheduled.kind == SlotKind::Ccch && scheduled.units[0] == *unit.octets() {
            sent_in_slot = Some(sn);
        }
        samples.extend_from_slice(scheduled.samples);
    }
    samples.extend_from_slice(scheduler.flush());
    let sent_in_slot = sent_in_slot.expect("the unit reached a CCCH slot");

    let out = receive(&samples, config.radio.sample_rate_hz);
    println!("assignment loopback {}", out.record.summary);

    let mut assignments = Vec::new();
    for event in &out.record.events {
        let Layer2EventKind::Ccch(ccch) = &event.kind else {
            continue;
        };
        if let CcchMessage::ImmediateAssignment(ia) =
            ccch.message.as_ref().expect("the CCCH unit parses")
        {
            assignments.push((event.sn, *ia, ccch.partial_id));
        }
    }
    assert_eq!(assignments.len(), 1, "{assignments:?}");
    let (sn, immediate_assignment, partial_id) = assignments[0];
    assert_eq!(sn, sent_in_slot.get());
    assert_eq!(
        partial_id,
        Some(dimrs_l2::ccch::PARTIAL_ID_IMMEDIATE_ASSIGNMENT)
    );
    assert_eq!(immediate_assignment.random_reference, RANDOM_REFERENCE);
    assert_eq!(
        immediate_assignment.request_reference.slot_number,
        BURST_SN as u16
    );
    assert_eq!(
        immediate_assignment.request_reference.sub_slot,
        BURST_SUB_SLOT
    );
    assert_eq!(
        immediate_assignment.channel_descriptor.carrier,
        config.cell.carrier
    );
    assert_eq!(
        immediate_assignment.channel_descriptor.channel_identifier,
        assignment.channel.channel_identifier
    );
    assert_eq!(
        immediate_assignment.channel_descriptor.channel,
        Some(assignment.channel.channel)
    );
}

/// The receive thread runs against the noop radio, which paces a stream of silence at the
/// configured rate. It proves the wiring rather than a decode: the uplink worker takes windows
/// off the radio, the burst detector finds nothing in silence, and the thread stops and reports
/// its counts when the transmitter does.
#[test]
fn the_receive_thread_streams_the_uplink_against_the_noop_radio() {
    const PACED_SLOTS: u64 = 60;
    let workspace = Workspace::new("noop");
    let text = EXAMPLE
        .replace(
            "  dir: captures/bts",
            &format!("  dir: {}", workspace.dir.display()),
        )
        .replace("window_ms: 90", "window_ms: 150");
    let config = BtsConfig::parse(&text, Path::new("full.yaml")).expect("valid");
    let summary = run(
        &config,
        RunOptions::for_slots(PACED_SLOTS).starting_at(SlotNumber::new(FIRST_SN).unwrap(), FRAME0),
    )
    .expect("the noop radio run completes");
    println!("noop run {summary}");
    assert_eq!(summary.downlink.slots, PACED_SLOTS);
    // 60 slots is 900 ms, so at least a few 150 ms windows went through the receiver.
    assert!(summary.uplink.windows >= 2, "{}", summary.uplink);
    assert_eq!(summary.uplink.bursts, 0, "silence holds no bursts");
    assert_eq!(summary.control.channel_requests, 0);
    assert_eq!(summary.capture.files_written, 0);
}

#[test]
fn a_run_stops_when_the_shutdown_flag_is_set() {
    let workspace = Workspace::new("shutdown");
    let config = config(&workspace.wav(), &workspace.dir);
    let shutdown = Arc::new(AtomicBool::new(true));
    let summary = run(
        &config,
        RunOptions {
            slots: Some(SLOTS),
            shutdown,
            sn0: SlotNumber::new(FIRST_SN).unwrap(),
            frame0: FRAME0,
        },
    )
    .expect("the run completes");
    assert_eq!(summary.downlink.slots, 0);
}
