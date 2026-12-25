//! The full duplex control loop of the cell, in software: a synthetic handset sends a
//! random-access burst, the production runtime receives it, allocates a dedicated channel,
//! transmits an Immediate Assignment and writes the uplink capture. A second handset keeps
//! requesting until the channel pool is empty, and reads the Immediate Assignment Reject the
//! cell answers with off the air.
//!
//! `tests/loopback.rs` records the downlink to a WAV and decodes it back, which is transmit only.
//! This file runs the cell on [`dimrs_bts::radio::loopback`], which returns the transmitted samples
//! and accepts uplink samples in the same process, so the whole chain runs: burst detection,
//! CRC-19, the control plane, the CCCH queue, the modulator and the capture recorder.
//!
//! ## What a handset sees, and what that makes the calibration
//!
//! A handset synchronizes to the transmitted *waveform*, which lags the slot grid by the
//! transmit pulse's group delay ([`DownlinkScheduler::pulse_delay_samples`]). Its burst arrives
//! equally late, so on a loopback radio, where both streams start together and there is no
//! device delay, the timing offset is exactly minus that delay.
//!
//! ## Pacing
//!
//! No hardware clock paces a loopback run, so [`drive`] does: it reads one transmitted block and
//! feeds one uplink block per turn, over two bounded channels, which keeps transmit from running
//! more than the radio's buffer depth ahead of what the receiver has consumed.
//!
//! The cell runs at the modulator's native 100 kS/s, so a burst goes into the receive stream
//! sample for sample with no resampling between the handset and the radio.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::thread::{self, JoinHandle};

use num_complex::Complex32;

use dimrs_bts::config::{BtsConfig, SLOT_PERIOD_MS, SLOTS_PER_SECOND_NUMERATOR};
use dimrs_bts::downlink::DownlinkScheduler;
use dimrs_bts::{RunOptions, RunSummary, run_with_radio};
use dimrs_coding::maps::{color_code_levels, write_real_symbols};
use dimrs_coding::rach::encode_rach;
use dimrs_coding::uplink_map::{
    RANDOM_ACCESS_CELLS, RANDOM_ACCESS_COLOR_CODE_CELLS, SUBSLOT_POSITIONS,
};
use dimrs_coding::{Bits, ColorCode, SlotNumber, Symbols};
use dimrs_l3::ccch::{ImmediateAssignment, ImmediateAssignmentReject, RequestReference};
use dimrs_l3::deactivation::Deactivation;
use dimrs_l3::rach::RACH_PDU_OCTETS;
use dimrs_l3::{CcchMessage, ChannelRequest, SetupReason};
use dimrs_phy::air::{RRC_SPAN_SYMBOLS, SAMPLES_PER_SYMBOL};
use dimrs_phy::prep::{CenterMode, PrepConfig, SymbolRateMode};
use dimrs_phy::{FrontEndConfig, UplinkBurstConfig, UplinkBurstFrontEnd, UplinkReference};
use dimrs_rx::layer2::Layer2EventKind;
use dimrs_rx::{
    BatchConfig, BatchOutput, BatchReceiver, FrameCounterSlots, IqFileRadio, SubSlotGrid,
    UplinkConfig, UplinkReceiver,
};
use sdr_hal::Radio;
use sdr_hal::memory::{IqBlock, MemoryRadioHandle};

const EXAMPLE: &str = include_str!("data/full.yaml");

/// The modulator's native rate, where no resampling sits between the handset and the radio.
const SAMPLE_RATE_HZ: u32 = dimrs_phy::SAMPLE_RATE_HZ;
const SAMPLES_PER_SLOT: usize =
    SAMPLE_RATE_HZ as usize * SLOT_PERIOD_MS as usize / SLOTS_PER_SECOND_NUMERATOR as usize;
/// Uplink receive window, ms.
const WINDOW_MS: u32 = 90;

const FIRST_SN: u32 = 1000;
const FRAME0: u8 = 79;

/// Group delay of the transmit pulse at the native rate (STD-32 §3.3 shaping, 8 symbols of RRC).
const TX_PULSE_DELAY_SAMPLES: i64 = (RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL) as i64;
/// The timing offset of a loopback radio.
const TIMING_OFFSET_SAMPLES: i64 = -TX_PULSE_DELAY_SAMPLES;
/// A device delay that was not measured. It leaves the burst 0.133 slots off the grid, outside the
/// 0.04-slot tolerance.
const UNMEASURED_DELAY_SAMPLES: usize = 200;

/// Slots into the run that the handset transmits in, and which sub-slot it picks. Slot 10 is
/// inside the first receive window, so the answer goes out early in the run.
const BURST_SLOT_INDEX: u64 = 10;
const BURST_SUB_SLOT: u8 = 1;

/// Amplitude the burst is planted at, and the noise it is planted in. Both are the levels
/// `dimrs_rx`'s own synthetic uplink test uses.
const BURST_AMPLITUDE: f32 = 0.3;
const NOISE_RMS: f32 = 1e-3;

/// Depth of each direction of the loopback radio, in blocks of one slot.
const RADIO_BUFFER_BLOCKS: usize = 8;

/// Slots transmitted by the end-to-end run. 240 slots is 3.6 s, 10 BCCH and 30 CCCH slots, which
/// is enough for the downlink read-back to recover the slot numbering and for the assignment to
/// reach a CCCH slot.
const END_TO_END_SLOTS: u64 = 240;
/// Slots transmitted by the calibration runs. The burst is in the second receive window, well
/// before the end of the run.
const CALIBRATION_SLOTS: u64 = 60;

struct Workspace {
    dir: PathBuf,
}

impl Workspace {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dimrs-bts-duplex-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("the temporary directory is writable");
        Self { dir }
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// The example cell at the native rate, capturing into `dir`.
///
/// The `radio` block's `kind` is not used: [`dimrs_bts::radio::loopback`] supplies the device and
/// reads only the rates out of this section.
fn config(dir: &Path) -> BtsConfig {
    let text = EXAMPLE
        .replace("sample_rate_hz: 1000000", "sample_rate_hz: 100000")
        .replace("rx_bandwidth_hz: 1000000", "rx_bandwidth_hz: 100000")
        .replace("  dir: captures/bts", &format!("  dir: {}", dir.display()));
    let config =
        BtsConfig::parse(&text, Path::new("full.yaml")).expect("the example cell is valid");
    assert_eq!(config.radio.sample_rate_hz, SAMPLE_RATE_HZ);
    assert_eq!(
        config.samples_per_slot().unwrap() as usize,
        SAMPLES_PER_SLOT
    );
    assert_eq!(config.uplink.window_ms, WINDOW_MS);
    config
}

struct Handset {
    front_end: UplinkBurstFrontEnd<SUBSLOT_POSITIONS>,
    color_code: ColorCode,
    phase_slots: f64,
}

impl Handset {
    fn new(config: &BtsConfig) -> Self {
        Self {
            front_end: UplinkBurstFrontEnd::new(
                UplinkReference::sub_slot(),
                UplinkBurstConfig::default(),
                SAMPLE_RATE_HZ,
            )
            .expect("the native rate is a valid input rate"),
            color_code: config
                .color_code()
                .expect("the example color code is valid"),
            phase_slots: dimrs_bts::protocol::SUB_SLOT_PHASE_SLOTS,
        }
    }

    /// Receive-stream sample index of the first sync symbol of sub-slot `sub_slot` of the slot
    /// transmitted `slot_index` slots into the run.
    ///
    /// The handset reads the slot boundary off the waveform, so it is one transmit pulse delay
    /// after sample `slot_index · SAMPLES_PER_SLOT`, and the sub-slot sits
    /// `SUB_SLOT_PHASE_SLOTS + sub_slot/2` slots after that.
    fn burst_sample_index(&self, slot_index: u64, sub_slot: u8) -> usize {
        let slots = slot_index as f64 + self.phase_slots + 0.5 * f64::from(sub_slot);
        (slots * SAMPLES_PER_SLOT as f64).round() as usize + TX_PULSE_DELAY_SAMPLES as usize
    }

    /// Baseband of a Channel Request burst at the native rate, with the first sync symbol
    /// [`Self::burst_lead_samples`] into the returned waveform.
    fn channel_request(&self, request: ChannelRequest, sn: SlotNumber) -> Vec<Complex32> {
        let octets = request.encode().expect("the Channel Request encodes");
        self.random_access(&octets, sn)
    }

    fn random_access(&self, octets: &[u8; RACH_PDU_OCTETS], sn: SlotNumber) -> Vec<Complex32> {
        let pdu = Bits::from_fn(|i| (octets[i / 8] >> (7 - i % 8)) & 1 == 1);
        let stu = encode_rach(&pdu, sn).map(f32::from);
        let mut symbols: Symbols<SUBSLOT_POSITIONS> = UplinkReference::sub_slot().symbols();
        write_real_symbols(&mut symbols, &RANDOM_ACCESS_CELLS, &stu);
        write_real_symbols(
            &mut symbols,
            &RANDOM_ACCESS_COLOR_CODE_CELLS,
            &color_code_levels(self.color_code).map(f32::from),
        );
        self.front_end.modulate(&symbols)
    }

    fn burst_lead_samples(&self) -> usize {
        RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL
    }
}

/// An uplink receive stream of `samples` samples of noise containing `bursts`, each planted with
/// its first sync symbol at its own receive-stream sample index.
fn uplink_stream(
    samples: usize,
    bursts: &[(usize, Vec<Complex32>)],
    lead: usize,
) -> Vec<Complex32> {
    let mut state = 0x1357_9bdfu32;
    let mut noise = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32 - 0.5
    };
    let mut stream: Vec<Complex32> = (0..samples)
        .map(|_| Complex32::new(NOISE_RMS * noise(), NOISE_RMS * noise()))
        .collect();
    for (sync_index, burst) in bursts {
        let start = sync_index - lead;
        for (i, &v) in burst.iter().enumerate() {
            if start + i >= stream.len() {
                break;
            }
            stream[start + i] += v * BURST_AMPLITUDE;
        }
    }
    stream
}

/// Drives the loopback radio for the length of a run: collects every transmitted sample and
/// feeds `uplink` back in, one block per transmitted block.
///
/// Both channels are bounded, so this is the pacing a hardware sample clock would supply.
fn drive(
    handle: MemoryRadioHandle,
    uplink: Vec<Complex32>,
    block_samples: usize,
) -> JoinHandle<Vec<Complex32>> {
    thread::spawn(move || {
        let mut transmitted = Vec::new();
        let mut next = 0usize;
        let feed = |next: &mut usize| {
            let samples = (0..block_samples)
                .map(|i| uplink.get(*next + i).copied().unwrap_or_default())
                .collect();
            *next += block_samples;
            handle
                .input
                .send(IqBlock {
                    samples,
                    time_ticks: None,
                    discontinuity: false,
                })
                .is_ok()
        };
        for _ in 0..RADIO_BUFFER_BLOCKS {
            if !feed(&mut next) {
                return transmitted;
            }
        }
        let mut deadline = std::time::Instant::now();
        let mut receive_alive = true;
        while let Ok(block) = handle.output.recv() {
            deadline += std::time::Duration::from_secs_f64(
                block.samples.len() as f64 / f64::from(SAMPLE_RATE_HZ),
            );
            thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
            transmitted.extend_from_slice(&block.samples);
            if receive_alive {
                receive_alive = feed(&mut next);
            }
        }
        transmitted
    })
}

fn run_duplex(
    config: &BtsConfig,
    slots: u64,
    uplink: Vec<Complex32>,
) -> (RunSummary, Vec<Complex32>) {
    let (radio, handle) =
        dimrs_bts::radio::loopback(config, RADIO_BUFFER_BLOCKS).expect("the loopback radio opens");
    let driver = drive(handle, uplink, SAMPLES_PER_SLOT);
    let summary = run_with_radio(
        config,
        RunOptions {
            slots: Some(slots),
            shutdown: std::sync::Arc::new(AtomicBool::new(false)),
            sn0: SlotNumber::new(FIRST_SN).unwrap(),
            frame0: FRAME0,
        },
        radio,
    )
    .expect("the loopback run completes");
    let transmitted = driver.join().expect("the driver thread does not panic");
    (summary, transmitted)
}

fn ccch_messages(samples: &[Complex32]) -> Vec<(u16, CcchMessage)> {
    let out = receive(samples);
    println!("downlink read-back {}", out.record.summary);
    let mut found = Vec::new();
    for event in &out.record.events {
        let Layer2EventKind::Ccch(ccch) = &event.kind else {
            continue;
        };
        if let Ok(message) = ccch.message.as_ref() {
            found.push((event.sn, *message));
        }
    }
    found
}

fn immediate_assignments(samples: &[Complex32]) -> Vec<(u16, ImmediateAssignment)> {
    ccch_messages(samples)
        .into_iter()
        .filter_map(|(sn, message)| match message {
            CcchMessage::ImmediateAssignment(ia) => Some((sn, ia)),
            _ => None,
        })
        .collect()
}

/// The downlink receiver with no band search and no symbol-rate measurement, because the
/// transmitter is centered at exactly 4000 Bd by construction.
fn receive(samples: &[Complex32]) -> BatchOutput {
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
    .run(samples, SAMPLE_RATE_HZ)
    .expect("the recording is long enough for every front-end stage")
}

fn only_capture(dir: &Path) -> (PathBuf, serde_json::Value) {
    let mut wav = None;
    for entry in std::fs::read_dir(dir).expect("the capture directory exists") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "wav") {
            assert!(wav.is_none(), "more than one capture in {}", dir.display());
            wav = Some(path);
        }
    }
    let wav = wav.expect("one capture was written");
    let sidecar = std::fs::read_to_string(wav.with_extension("json")).expect("the sidecar exists");
    (
        wav,
        serde_json::from_str(&sidecar).expect("the sidecar is JSON"),
    )
}

fn read_wav(path: &Path) -> Vec<Complex32> {
    let radio = IqFileRadio::from_path(path).expect("the capture is a stereo I/Q WAV");
    let (_tx, rx) = Box::new(radio).split().expect("a file radio splits");
    let mut rx = rx.expect("a file radio has a receive half");
    let mut samples = Vec::new();
    let mut block = vec![Complex32::new(0.0, 0.0); 1 << 16];
    loop {
        let read = rx
            .read(&mut block, sdr_hal::ReadTimeout::NonBlocking)
            .expect("the capture reads");
        if read.samples_read == 0 {
            return samples;
        }
        samples.extend_from_slice(&block[..read.samples_read]);
    }
}

/// The sub-slot grid of a capture file, from its sidecar and the cell's timing calibration. This
/// is what makes a capture self-describing: a reader needs nothing from the running cell.
fn grid_of_capture(config: &BtsConfig, first_sample_index: i64) -> SubSlotGrid {
    let samples_per_slot = i64::from(config.samples_per_slot().unwrap());
    let transmit_index = first_sample_index + TIMING_OFFSET_SAMPLES;
    let slots = transmit_index.div_euclid(samples_per_slot);
    let within_slot = transmit_index.rem_euclid(samples_per_slot);
    let period = i64::from(SlotNumber::COUNT);
    SubSlotGrid {
        slot_reference_s: -(within_slot as f64) / f64::from(config.radio.sample_rate_hz),
        slot_period_s: 0.015,
        sn0: SlotNumber::new(FIRST_SN)
            .unwrap()
            .wrapping_add(slots.rem_euclid(period) as u16),
        phase_slots: dimrs_bts::protocol::SUB_SLOT_PHASE_SLOTS,
        tolerance_slots: config.uplink.phase_tolerance_slots,
    }
}

/// Warnings the runtime emitted, so a test can assert on an operator-facing diagnostic rather
/// than on internal state.
struct Warnings;

static WARNINGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl log::Log for Warnings {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            WARNINGS.lock().unwrap().push(record.args().to_string());
        }
    }

    fn flush(&self) {}
}

fn capture_warnings() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        log::set_logger(&Warnings).expect("no other logger is installed");
        log::set_max_level(log::LevelFilter::Warn);
    });
}

/// Warnings holding `needle`. Tests use references unique to themselves, so parallel runs do not
/// read each other's lines.
fn warnings_containing(needle: &str) -> Vec<String> {
    WARNINGS
        .lock()
        .unwrap()
        .iter()
        .filter(|line| line.contains(needle))
        .cloned()
        .collect()
}

/// The whole duplex loop: a handset's random-access burst is received, decoded CRC-19 valid,
/// answered with a dedicated channel, and the Immediate Assignment is read back off the
/// transmitted samples.
///
/// Nothing is asserted from internal state. The assignment is demodulated out of the waveform,
/// which is what the handset would see, and the capture is read back off disk.
#[test]
fn a_synthetic_handset_gets_an_immediate_assignment_and_its_uplink_is_captured() {
    const RANDOM_REFERENCE: u32 = 0x5A_1234;
    const SETUP_REASON: SetupReason = SetupReason::Registration;

    capture_warnings();
    let workspace = Workspace::new("end-to-end");
    let config = config(&workspace.dir);
    assert_eq!(
        DownlinkScheduler::new(&config)
            .unwrap()
            .pulse_delay_samples() as i64,
        -TIMING_OFFSET_SAMPLES,
        "the loopback calibration is minus the transmit pulse delay"
    );

    let handset = Handset::new(&config);
    let burst_sn = SlotNumber::new(FIRST_SN + BURST_SLOT_INDEX as u32).unwrap();
    let sync_index = handset.burst_sample_index(BURST_SLOT_INDEX, BURST_SUB_SLOT);
    let burst = handset.channel_request(
        ChannelRequest {
            setup_reason: SETUP_REASON,
            random_reference: RANDOM_REFERENCE,
        },
        burst_sn,
    );
    let uplink = uplink_stream(
        END_TO_END_SLOTS as usize * SAMPLES_PER_SLOT,
        &[(sync_index, burst)],
        handset.burst_lead_samples(),
    );

    let (summary, transmitted) = run_duplex(&config, END_TO_END_SLOTS, uplink);
    println!("duplex run {summary}");

    assert_eq!(summary.downlink.slots, END_TO_END_SLOTS);
    assert_eq!(summary.uplink.bursts, 1, "{}", summary.uplink);
    assert_eq!(summary.uplink.crc_valid, 1, "{}", summary.uplink);
    assert_eq!(summary.uplink.channel_requests, 1, "{}", summary.uplink);
    assert_eq!(summary.uplink.unplaced_bursts, 0, "{}", summary.uplink);

    assert_eq!(summary.control.channel_requests, 1, "{}", summary.control);
    assert_eq!(summary.control.assignments, 1, "{}", summary.control);
    assert_eq!(
        summary.control.repeated_assignments, 0,
        "{}",
        summary.control
    );
    assert_eq!(summary.control.refused_for_no_channel, 0);

    assert!(
        transmitted.len() >= END_TO_END_SLOTS as usize * SAMPLES_PER_SLOT,
        "{} samples for {END_TO_END_SLOTS} slots of {SAMPLES_PER_SLOT}",
        transmitted.len()
    );
    let assignments = immediate_assignments(&transmitted);
    assert_eq!(assignments.len(), 1, "{assignments:?}");
    let (sn, assignment) = assignments[0];
    assert_eq!(assignment.random_reference, RANDOM_REFERENCE);
    assert_eq!(assignment.request_reference.slot_number, burst_sn.get());
    assert_eq!(assignment.request_reference.sub_slot, BURST_SUB_SLOT);
    assert_eq!(assignment.channel_descriptor.carrier, config.cell.carrier);
    assert_eq!(
        assignment.channel_descriptor.channel_type,
        dimrs_l3::ie::ChannelType::Dcch
    );
    let channel = assignment
        .channel_descriptor
        .channel
        .expect("the identifier names a channel");
    assert_eq!(channel.interleave, dimrs_bts::control::DEDICATED_INTERLEAVE);
    assert!(
        sn > burst_sn.get(),
        "the assignment went out after the burst it answers, sn={sn} burst_sn={}",
        burst_sn.get()
    );

    // The capture. One file, opened by the random-access trigger. The assignment trigger lands
    // inside the same recording, which is why it is counted as ignored rather than written.
    assert_eq!(summary.capture.files_written, 1, "{}", summary.capture);
    assert_eq!(summary.capture.triggers_ignored, 1, "{}", summary.capture);
    let (wav, sidecar) = only_capture(&workspace.dir);
    assert_eq!(sidecar["trigger"], "random_access");
    assert_eq!(
        sidecar["center_frequency_hz"],
        serde_json::json!(config.uplink_frequency_hz())
    );
    assert_eq!(sidecar["sample_rate_hz"], serde_json::json!(SAMPLE_RATE_HZ));
    assert_eq!(sidecar["slot_number"], serde_json::json!(burst_sn.get()));
    assert_eq!(sidecar["sample_format"], "f32");
    assert_eq!(
        sidecar["pre_trigger_samples"],
        serde_json::json!(
            (config.capture.pre_ms as usize * SAMPLE_RATE_HZ as usize / 1000).min(
                (sync_index / config.uplink_window_samples() + 1) * config.uplink_window_samples()
            )
        )
    );
    assert_eq!(sidecar["first_sample_index"], serde_json::json!(0));

    let recorded = read_wav(&wav);
    assert_eq!(
        recorded.len(),
        sidecar["samples"].as_u64().unwrap() as usize,
        "the sidecar counts the samples the WAV holds"
    );
    let grid = grid_of_capture(
        &config,
        sidecar["first_sample_index"].as_i64().expect("an index"),
    );
    let replay = UplinkReceiver::new(UplinkConfig::default())
        .run(&recorded, SAMPLE_RATE_HZ, &FrameCounterSlots { grid })
        .expect("the capture decodes");
    println!("capture replay {}", replay.summary);
    assert_eq!(replay.summary.bursts, 1, "{}", replay.summary);
    assert_eq!(replay.summary.crc_valid, 1, "{}", replay.summary);
    let replayed = replay.bursts[0]
        .channel_request()
        .expect("the capture holds the Channel Request");
    assert_eq!(replayed.random_reference, RANDOM_REFERENCE);
    assert_eq!(replayed.setup_reason, SETUP_REASON);
    assert_eq!(replay.bursts[0].slot_number, Some(burst_sn));
    assert_eq!(replay.bursts[0].position.unwrap().sub_slot, BURST_SUB_SLOT);
}

/// Slots the exhaustion run's bursts sit in, one more than the example cell's channel pool
/// holds. Consecutive bursts are two slots apart, and none of them lands near a 20-slot
/// receive-window boundary, where the sub-slot would straddle two windows.
const EXHAUSTION_BURST_SLOT_INDICES: [u64; 11] = [4, 6, 8, 10, 12, 14, 22, 24, 26, 28, 30];
/// First of the random references the exhaustion run's requests use. They have to differ from
/// each other, or the cell repeats one assignment instead of allocating, and from the other
/// tests' references, which share this process's warning log.
const EXHAUSTION_REFERENCE_BASE: u32 = 0x7B_0000;

/// A cell with an empty channel pool answers a Channel Request with an Immediate Assignment
/// Reject, read back off the transmitted samples.
///
/// Eleven requests reach a cell holding ten channels. The first ten get assignments and the
/// eleventh gets a Reject naming its own random reference and the slot and sub-slot its burst
/// sat in, which is what tells the handset to stop retransmitting rather than retry to its
/// attempt limit.
#[test]
fn an_exhausted_channel_pool_answers_a_channel_request_with_a_reject() {
    capture_warnings();
    let workspace = Workspace::new("exhaustion");
    let config = config(&workspace.dir);
    let pool_size = dimrs_bts::control::dedicated_channel_pool(&config.pcch_schedule()).len();
    assert_eq!(
        pool_size + 1,
        EXHAUSTION_BURST_SLOT_INDICES.len(),
        "the run sends one burst more than the pool can serve"
    );

    let handset = Handset::new(&config);
    let requests: Vec<(SlotNumber, u32)> = EXHAUSTION_BURST_SLOT_INDICES
        .iter()
        .enumerate()
        .map(|(n, slot_index)| {
            (
                SlotNumber::new(FIRST_SN + *slot_index as u32).unwrap(),
                EXHAUSTION_REFERENCE_BASE + n as u32,
            )
        })
        .collect();
    let bursts: Vec<(usize, Vec<Complex32>)> = EXHAUSTION_BURST_SLOT_INDICES
        .iter()
        .zip(&requests)
        .map(|(slot_index, &(burst_sn, random_reference))| {
            (
                handset.burst_sample_index(*slot_index, BURST_SUB_SLOT),
                handset.channel_request(
                    ChannelRequest {
                        setup_reason: SetupReason::Registration,
                        random_reference,
                    },
                    burst_sn,
                ),
            )
        })
        .collect();
    let uplink = uplink_stream(
        END_TO_END_SLOTS as usize * SAMPLES_PER_SLOT,
        &bursts,
        handset.burst_lead_samples(),
    );

    let (summary, transmitted) = run_duplex(&config, END_TO_END_SLOTS, uplink);
    println!("exhaustion run {summary}");

    let requested = EXHAUSTION_BURST_SLOT_INDICES.len() as u64;
    assert_eq!(summary.uplink.bursts, requested, "{}", summary.uplink);
    assert_eq!(summary.uplink.crc_valid, requested, "{}", summary.uplink);
    assert_eq!(
        summary.uplink.channel_requests, requested,
        "{}",
        summary.uplink
    );
    assert_eq!(summary.uplink.unplaced_bursts, 0, "{}", summary.uplink);

    assert_eq!(
        summary.control.channel_requests, requested,
        "{}",
        summary.control
    );
    assert_eq!(
        summary.control.assignments, pool_size as u64,
        "{}",
        summary.control
    );
    assert_eq!(
        summary.control.repeated_assignments, 0,
        "{}",
        summary.control
    );
    assert_eq!(
        summary.control.refused_for_no_channel, 1,
        "{}",
        summary.control
    );
    let (refused_sn, refused_reference) = *requests.last().unwrap();
    assert_eq!(
        warnings_containing(&format!(
            "refused with an Immediate Assignment Reject \
             request_reference=(sub_slot={BURST_SUB_SLOT} sn={})",
            refused_sn.get()
        ))
        .len(),
        1,
        "the refusal is reported once, naming the burst it answers"
    );

    // The assignments echo the first ten references and the Reject echoes the eleventh.
    let answers = ccch_messages(&transmitted);
    let assigned: Vec<u32> = answers
        .iter()
        .filter_map(|(_, message)| match message {
            CcchMessage::ImmediateAssignment(ia) => Some(ia.random_reference),
            _ => None,
        })
        .collect();
    let expected: Vec<u32> = requests[..pool_size].iter().map(|(_, r)| *r).collect();
    assert_eq!(assigned, expected);

    let rejects: Vec<(u16, ImmediateAssignmentReject)> = answers
        .iter()
        .filter_map(|(sn, message)| match message {
            CcchMessage::ImmediateAssignmentReject(reject) => Some((*sn, *reject)),
            _ => None,
        })
        .collect();
    assert_eq!(rejects.len(), 1, "{rejects:?}");
    let (sn, reject) = rejects[0];
    assert_eq!(
        reject,
        ImmediateAssignmentReject {
            random_reference: refused_reference,
            request_reference: RequestReference {
                sub_slot: BURST_SUB_SLOT,
                slot_number: refused_sn.get(),
            },
        }
    );
    assert!(
        sn > refused_sn.get(),
        "the Reject went out after the burst it refuses, sn={sn} burst_sn={}",
        refused_sn.get()
    );
}

/// The same handset burst is fed to the same cell on time and with an unmeasured device delay. The
/// late burst is undescramblable and unanswered, and the runtime warns.
#[test]
fn an_unmeasured_device_delay_leaves_the_burst_off_the_sub_slot_grid() {
    const RANDOM_REFERENCE: u32 = 0x0B_CDEF;

    capture_warnings();
    let workspace = Workspace::new("calibration");

    let mut outcomes = Vec::new();
    for (name, delay_samples) in [
        ("uncalibrated", UNMEASURED_DELAY_SAMPLES),
        ("calibrated", 0),
    ] {
        let dir = workspace.dir.join(name);
        let config = config(&dir);
        let handset = Handset::new(&config);
        let burst_sn = SlotNumber::new(FIRST_SN + BURST_SLOT_INDEX as u32).unwrap();
        let burst = handset.channel_request(
            ChannelRequest {
                setup_reason: SetupReason::LocationUpdate,
                random_reference: RANDOM_REFERENCE,
            },
            burst_sn,
        );
        let uplink = uplink_stream(
            CALIBRATION_SLOTS as usize * SAMPLES_PER_SLOT,
            &[(
                handset.burst_sample_index(BURST_SLOT_INDEX, BURST_SUB_SLOT) + delay_samples,
                burst,
            )],
            handset.burst_lead_samples(),
        );
        let (summary, _) = run_duplex(&config, CALIBRATION_SLOTS, uplink);
        println!("{name} delay={delay_samples} {summary}");
        assert_eq!(summary.uplink.bursts, 1, "{name}: {}", summary.uplink);
        assert_eq!(summary.uplink.crc_valid, 1, "{name}: {}", summary.uplink);
        outcomes.push((name, summary, dir));
    }

    let (_, uncalibrated, uncalibrated_dir) = &outcomes[0];
    assert_eq!(
        uncalibrated.uplink.unplaced_bursts, 1,
        "a 200-sample error is 0.133 slots, outside the 0.04-slot tolerance: {}",
        uncalibrated.uplink
    );
    assert_eq!(uncalibrated.uplink.channel_requests, 0);
    assert_eq!(uncalibrated.control.channel_requests, 0);
    assert_eq!(uncalibrated.control.assignments, 0);
    assert_eq!(uncalibrated.capture.files_written, 0);
    assert!(
        !uncalibrated_dir.exists(),
        "an unanswered burst writes no capture"
    );
    assert_eq!(
        warnings_containing("off the sub-slot grid").len(),
        1,
        "the off-grid burst is reported once"
    );
    assert_eq!(warnings_containing("Set radio.rx_to_tx_delay_ns").len(), 1);

    let (_, calibrated, _) = &outcomes[1];
    assert_eq!(
        calibrated.uplink.unplaced_bursts, 0,
        "{}",
        calibrated.uplink
    );
    assert_eq!(calibrated.uplink.channel_requests, 1);
    assert_eq!(calibrated.control.assignments, 1);
}

#[test]
fn dispatch_registration_and_imei_cross_uplink_samples_and_acceptance_decodes_from_downlink() {
    use dimrs_coding::dcch::{DCCH_OCTETS, DcchPdu, encode_dcch_ntu};
    use dimrs_l3::registration::{
        DispatchAccept, MM_PD, MobileIdentity, US_REGISTRATION_COMPLETE, US_REGISTRATION_REQUEST,
    };
    use dimrs_rx::layer2::DcchOutcome;
    use dimrs_rx::{BasicSlotConfig, BasicSlotReceiver};

    const IMEI_IDENTITY_TYPE: u8 = 2;

    let workspace = Workspace::new("dispatch-registration");
    let config = config(&workspace.dir);
    let handset = Handset::new(&config);
    let rach_sn = SlotNumber::new(FIRST_SN)
        .unwrap()
        .wrapping_add(BURST_SLOT_INDEX as u16);
    let rach = handset.channel_request(
        ChannelRequest {
            setup_reason: SetupReason::Registration,
            random_reference: 1,
        },
        rach_sn,
    );
    let mut bursts = vec![(
        handset.burst_sample_index(BURST_SLOT_INDEX, BURST_SUB_SLOT),
        rach,
    )];
    let basic = BasicSlotReceiver::new(BasicSlotConfig::default(), SAMPLE_RATE_HZ).unwrap();
    let identity = MobileIdentity::Imsi("316010123450001".into())
        .encode()
        .unwrap();
    let mut request = vec![MM_PD, US_REGISTRATION_REQUEST, 5, identity.len() as u8];
    request.extend(identity);
    request.extend([0x01, 0xF1, 0x52, 0x01, 0x06]);
    let imei = MobileIdentity::Imei("123456789012345".into())
        .encode()
        .unwrap();
    let mut identity_response = vec![
        MM_PD,
        dimrs_l3::registration::IDENTITY_RESPONSE,
        imei.len() as u8,
    ];
    identity_response.extend(imei);
    let assignment = dimrs_bts::control::ControlPlane::new(&config)
        .unwrap()
        .on_channel_request(
            ChannelRequest {
                setup_reason: SetupReason::Registration,
                random_reference: 1,
            },
            rach_sn,
            BURST_SUB_SLOT,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    let channel = assignment.channel.channel;
    for (slot, control, bytes) in [
        (57u16, 0xC2, request),
        (93, 0x81, vec![]),
        (129, 0x01, vec![MM_PD, US_REGISTRATION_COMPLETE]),
        (141, 0x12, identity_response),
    ] {
        let interleave = u32::from(channel.interleave);
        let remainder = (FIRST_SN + u32::from(slot)) % interleave;
        let delta = (u32::from(channel.offset) + interleave - remainder) % interleave;
        let slot = slot + delta as u16;
        let sn = SlotNumber::new(FIRST_SN).unwrap().wrapping_add(slot);
        assert!(channel.contains(sn));
        let mut octets = [0; DCCH_OCTETS];
        octets[0] = control;
        octets[1] = bytes.len() as u8;
        octets[2..2 + bytes.len()].copy_from_slice(&bytes);
        let mut pdu = DcchPdu::default();
        for (i, octet) in octets.into_iter().enumerate() {
            pdu.set_uint(3 + i * 8, 8, u64::from(octet));
        }
        let burst = basic.modulate(&encode_dcch_ntu(&pdu, sn), config.color_code().unwrap());
        let first_symbol = handset.burst_sample_index(u64::from(slot), 0);
        bursts.push((first_symbol, burst));
    }
    let uplink = uplink_stream(
        END_TO_END_SLOTS as usize * SAMPLES_PER_SLOT,
        &bursts,
        basic.modulate_lead_samples(),
    );
    let (summary, transmitted) = run_duplex(&config, END_TO_END_SLOTS, uplink);
    assert_eq!(summary.control.assignments, 1);
    assert_eq!(summary.uplink.basic_slot_dcch, 4);
    assert!(summary.downlink.dcch_slots > 0);
    let decoded = receive(&transmitted);
    let identity_requests = decoded
        .record
        .events
        .iter()
        .filter(|event| {
            let Layer2EventKind::Dcch(dcch) = &event.kind else {
                return false;
            };
            let DcchOutcome::Message { octets, .. } = &dcch.outcome else {
                return false;
            };
            octets.as_slice()
                == [
                    MM_PD,
                    dimrs_l3::registration::IDENTITY_REQUEST,
                    IMEI_IDENTITY_TYPE,
                ]
        })
        .count();
    assert_eq!(identity_requests, 1);
    let accepts = decoded
        .record
        .events
        .iter()
        .filter_map(|event| {
            let Layer2EventKind::Dcch(dcch) = &event.kind else {
                return None;
            };
            let DcchOutcome::Message { octets, .. } = &dcch.outcome else {
                return None;
            };
            DispatchAccept::parse(octets).ok()
        })
        .collect::<Vec<_>>();
    assert_eq!(accepts.len(), 1);
    assert_eq!(accepts[0].individual_id, Some(1));
    assert_eq!(accepts[0].groups, [1]);
}

#[test]
fn hardware_timestamped_access_keeps_the_same_slot_number_across_receive_startup_delays() {
    for startup_samples in [0, 5_000] {
        let workspace = Workspace::new(&format!("hardware-epoch-{startup_samples}"));
        let config = config(&workspace.dir);
        let handset = Handset::new(&config);
        let request = ChannelRequest {
            setup_reason: SetupReason::Registration,
            random_reference: 0x123456,
        };
        let request_sn = SlotNumber::new(FIRST_SN)
            .unwrap()
            .wrapping_add(BURST_SLOT_INDEX as u16);
        let burst = handset.channel_request(request, request_sn);
        let stream = uplink_stream(
            END_TO_END_SLOTS as usize * SAMPLES_PER_SLOT,
            &[(
                handset.burst_sample_index(BURST_SLOT_INDEX, BURST_SUB_SLOT),
                burst,
            )],
            handset.burst_lead_samples(),
        );
        let (mut radio, handle) = dimrs_bts::radio::loopback(&config, RADIO_BUFFER_BLOCKS).unwrap();
        radio.kind = "uhd";
        let tick_rate = radio.tick_rate;
        let driver = thread::spawn(move || {
            let mut epoch = None;
            let mut next = startup_samples;
            let mut deadline = std::time::Instant::now();
            while let Ok(block) = handle.output.recv() {
                let first =
                    *epoch.get_or_insert(block.time_ticks.expect("timed output has an epoch"));
                deadline += std::time::Duration::from_secs_f64(
                    block.samples.len() as f64 / f64::from(SAMPLE_RATE_HZ),
                );
                thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
                let time_ticks = first + next as u64 * tick_rate / u64::from(SAMPLE_RATE_HZ);
                let samples = (0..block.samples.len())
                    .map(|i| stream.get(next + i).copied().unwrap_or_default())
                    .collect();
                next += block.samples.len();
                let _ = handle.input.send(IqBlock {
                    samples,
                    time_ticks: Some(time_ticks),
                    discontinuity: false,
                });
            }
        });
        let summary = run_with_radio(
            &config,
            RunOptions {
                slots: Some(END_TO_END_SLOTS),
                shutdown: std::sync::Arc::new(AtomicBool::new(false)),
                sn0: SlotNumber::new(FIRST_SN).unwrap(),
                frame0: FRAME0,
            },
            radio,
        )
        .unwrap();
        driver.join().unwrap();
        assert_eq!(
            summary.uplink.crc_valid, 1,
            "startup_samples={startup_samples}"
        );
        assert_eq!(
            summary.uplink.channel_requests, 1,
            "startup_samples={startup_samples}"
        );
        assert_eq!(
            summary.control.assignments, 1,
            "startup_samples={startup_samples}"
        );
        assert_eq!(
            summary.uplink.unplaced_bursts, 0,
            "startup_samples={startup_samples}"
        );
    }
}

#[test]
fn every_deactivate_request_is_answered_with_an_echo() {
    const REQUEST_SLOTS: [u64; 2] = [BURST_SLOT_INDEX, BURST_SLOT_INDEX + 60];
    let workspace = Workspace::new("deactivation");
    let mut config = config(&workspace.dir);
    config.uplink.auto_calibrate = false;
    let handset = Handset::new(&config);
    let deactivation = Deactivation {
        individual_id: 0x12_3456,
    };
    let request = deactivation.encode_request().unwrap();
    let bursts = REQUEST_SLOTS.map(|slot| {
        let sn = SlotNumber::new(FIRST_SN).unwrap().wrapping_add(slot as u16);
        (
            handset.burst_sample_index(slot, BURST_SUB_SLOT),
            handset.random_access(&request, sn),
        )
    });
    let uplink = uplink_stream(
        END_TO_END_SLOTS as usize * SAMPLES_PER_SLOT,
        &bursts,
        handset.burst_lead_samples(),
    );

    let (_, transmitted) = run_duplex(&config, END_TO_END_SLOTS, uplink);

    let echoes = ccch_messages(&transmitted)
        .into_iter()
        .filter(|(_, message)| *message == CcchMessage::DeactivationEcho(deactivation))
        .count();
    assert_eq!(echoes, REQUEST_SLOTS.len());
}
