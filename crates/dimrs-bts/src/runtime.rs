//! Decoding and capture I/O must not delay radio reads or device buffers can overflow.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

mod tx_diagnostics;
use tx_diagnostics::{SendTiming, TxDiagnostics};

use log::{debug, info, warn};

use dimrs_coding::SlotNumber;
use dimrs_l2::Channel;
use dimrs_rx::uplink::BASIC_RACH_MATCH_TOLERANCE_S;
use sdr_hal::{RadioRx, RadioTx};

use crate::BtsError;
use crate::capture::{CaptureRecorder, CaptureSummary, Trigger, TriggerReason};
use crate::clock::{HardwareEpoch, SharedSlotClock, SlotClock};
use crate::config::BtsConfig;
use crate::control::{ControlPlane, ControlSummary};
use crate::downlink::{CcchQueue, DownlinkScheduler, DownlinkSummary};
use crate::operations::telemetry::{self, Telemetry, TxSlot};
use crate::operations::{Hub, proto};
use crate::radio::RadioHalves;
use crate::realtime;
use crate::uplink::{ControlWindow, TrafficLease, UplinkTotals, UplinkWorker};

const STATE_INTERVAL: Duration = Duration::from_secs(5);
const HEALTH_INTERVAL_SLOTS: u64 = 5_000u64.div_ceil(crate::config::SLOT_PERIOD_MS);
const TX_START_LEAD_MS: u64 = 500;
const MAX_TX_LEAD_MS: u64 = 30;
// One additional slot covers the block written after the TX lead check.
// STD-32 leaves base station radio link supervision to the operator. Ten seconds outlasts a deep
// fade and the longest broadcast DTX period.
const RADIO_LINK_TIMEOUT_SLOTS: u64 = 10_000 / crate::config::SLOT_PERIOD_MS;
const TRAFFIC_RELEASE_GUARD_SLOTS: u64 = MAX_TX_LEAD_MS.div_ceil(crate::config::SLOT_PERIOD_MS) + 1;
const MILLISECONDS_PER_SECOND: u64 = 1000;

#[derive(Clone, Debug)]
pub struct RunOptions {
    /// Stop after this many slots. `None` runs until `shutdown` is set.
    pub slots: Option<u64>,
    pub shutdown: Arc<AtomicBool>,
    pub sn0: SlotNumber,
    pub frame0: u8,
}

impl RunOptions {
    pub fn until(shutdown: Arc<AtomicBool>) -> Self {
        Self {
            slots: None,
            shutdown,
            sn0: SlotNumber::new(0).expect("slot 0 is in range"),
            frame0: 0,
        }
    }

    pub fn for_slots(slots: u64) -> Self {
        Self {
            slots: Some(slots),
            ..Self::until(Arc::new(AtomicBool::new(false)))
        }
    }

    pub fn starting_at(mut self, sn0: SlotNumber, frame0: u8) -> Self {
        self.sn0 = sn0;
        self.frame0 = frame0;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RunSummary {
    pub downlink: DownlinkSummary,
    pub uplink: UplinkTotals,
    pub control: ControlSummary,
    pub capture: CaptureSummary,
    /// Peak-to-average ratio of the transmitted waveform, dB.
    pub papr_db: Option<f32>,
}

impl std::fmt::Display for RunSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} | {} | {} | {}",
            self.downlink, self.uplink, self.control, self.capture
        )?;
        if let Some(papr_db) = self.papr_db {
            write!(f, " | papr={papr_db:.2}dB")?;
        }
        Ok(())
    }
}

fn transmit_epoch(radio: &RadioHalves) -> Result<Option<HardwareEpoch>, BtsError> {
    // Without a device clock, or on the simulated clocks, both streams count from their start.
    let has_device_clock = match radio.kind {
        "uhd" | "network" => true,
        "soapy" | "lime" | "blade_rf" => radio
            .tx
            .capabilities()
            .supports(sdr_hal::TxCapability::TimedSamples),
        _ => false,
    };
    if has_device_clock && radio.rx.is_some() {
        let tick_rate = radio.tx.tick_rate();
        if tick_rate == 0
            || radio
                .rx
                .as_ref()
                .is_some_and(|rx| rx.tick_rate() != tick_rate)
            || !radio
                .tx
                .capabilities()
                .supports(sdr_hal::TxCapability::TimedSamples)
        {
            return Err(BtsError::radio(
                "Duplex radio timing requires matching nonzero clock rates and timed TX".into(),
            ));
        }
        let now = radio.tx.get_hardware_time().map_err(BtsError::radio)?;
        let lead = tick_rate
            .checked_mul(TX_START_LEAD_MS)
            .ok_or_else(|| BtsError::radio("TX startup time exceeds clock range".into()))?
            / MILLISECONDS_PER_SECOND;
        let tx_ticks = now
            .checked_add(lead)
            .ok_or_else(|| BtsError::radio("TX startup time exceeds clock range".into()))?;
        info!(
            "Radio timing anchor: kind={} tx_epoch_ticks={tx_ticks} tick_rate={tick_rate} lead_ms={TX_START_LEAD_MS}",
            radio.kind
        );
        Ok(Some(HardwareEpoch {
            tx_ticks,
            tick_rate,
        }))
    } else {
        Ok(None)
    }
}

fn open_radio(config: &BtsConfig) -> Result<RadioHalves, BtsError> {
    let _scheduling = realtime::apply(config.realtime, realtime::Role::Driver);
    crate::radio::open(config)
}

fn start_sip(config: &BtsConfig) -> Result<Option<crate::sip::Gateway>, BtsError> {
    Ok(config
        .sip
        .enabled
        .then(|| crate::sip::Gateway::start(config.sip.clone(), config.voice_codec))
        .transpose()?)
}

pub fn run(config: &BtsConfig, options: RunOptions) -> Result<RunSummary, BtsError> {
    let sip = start_sip(config)?;
    let radio = open_radio(config)?;
    run_with_radio_inner(config, options, radio, sip, None)
}

/// Runs the cell on an open radio: starts the receive thread if the radio can receive, then runs
/// the transmit loop in the calling thread until the run ends.
pub fn run_with_radio(
    config: &BtsConfig,
    options: RunOptions,
    radio: RadioHalves,
) -> Result<RunSummary, BtsError> {
    let sip = start_sip(config)?;
    run_with_radio_inner(config, options, radio, sip, None)
}

pub fn run_managed(
    config: &BtsConfig,
    options: RunOptions,
    hub: Hub,
) -> Result<RunSummary, BtsError> {
    let sip = start_sip(config)?;
    let radio = open_radio(config)?;
    run_with_radio_inner(config, options, radio, sip, Some(hub))
}

fn run_with_radio_inner(
    config: &BtsConfig,
    options: RunOptions,
    mut radio: RadioHalves,
    sip: Option<crate::sip::Gateway>,
    operations: Option<Hub>,
) -> Result<RunSummary, BtsError> {
    let mut scheduler = DownlinkScheduler::new(config)?;
    let _local_clock = crate::wall_clock::LocalClock::start(scheduler.local_time_source())?;
    if let Some(hub) = &operations {
        hub.push(Telemetry::Event(proto::Event {
            run_id: (*hub.run_id).clone(),
            unix_ms: crate::operations::unix_ms(),
            level: proto::EventLevel::Info as i32,
            component: "tx".into(),
            message: format!(
                "Fixed digital TX gain: {:.3} dB",
                scheduler.digital_gain_db()
            ),
            ..Default::default()
        }));
    }
    let samples_per_slot = config.samples_per_slot()?;
    let mut clock = SlotClock::new(
        config.radio.sample_rate_hz,
        samples_per_slot,
        options.sn0,
        options.frame0,
    );
    let epoch = transmit_epoch(&radio)?;
    let shared = SharedSlotClock::with_epoch(&clock, epoch);
    let timing_offset_samples = radio.timing_offset_samples(scheduler.pulse_delay_samples());
    let (si0_segments, si1_segments) = scheduler.broadcast_segments();

    info!(
        "cell up: mcc={} ndc={} cell_id={} lai={} color_code={} carrier={} \
         tx_hz={} rx_hz={} rate={} sn0={} fn0={}",
        config.cell.mcc,
        config.cell.ndc,
        config.cell.cell_id,
        config.cell.location_area.interconnect,
        config.cell.color_code,
        config.cell.carrier,
        radio.downlink_frequency_hz,
        radio.uplink_frequency_hz,
        config.radio.sample_rate_hz,
        options.sn0,
        options.frame0
    );
    info!(
        "control channel: pcch_interleave={} offset={} bcch_interleave={} pa_nsub={} \
         si0_segments={si0_segments} si1_segments={si1_segments}",
        crate::protocol::PCCH_INTERLEAVE,
        crate::protocol::PCCH_OFFSET,
        crate::protocol::BCCH_INTERLEAVE,
        crate::protocol::PAGING_SUBCHANNELS
    );
    info!(
        "uplink timing: timing_offset_samples={} sub_slot_phase_slots={} \
         phase_tolerance_samples={} tx_pulse_delay_samples={} rx_to_tx_delay_ns={:?}",
        timing_offset_samples,
        crate::protocol::SUB_SLOT_PHASE_SLOTS,
        (config.uplink.phase_tolerance_slots * f64::from(samples_per_slot)).round(),
        scheduler.pulse_delay_samples(),
        radio.tx.rx_to_tx_delay_ns()
    );

    let receive = match radio.rx.take() {
        Some(rx) => {
            let config = config.clone();
            let clock = Arc::clone(&shared);
            let queue = scheduler.ccch_queue();
            let dedicated = scheduler.dedicated_queue();
            let queues = TransmitQueues {
                ccch: queue,
                dedicated,
                dispatch: scheduler.dispatch_queue(),
                speech: scheduler.speech_queue(),
            };
            let shutdown = Arc::clone(&options.shutdown);
            let operations = operations.clone();
            Some(
                thread::Builder::new()
                    .name("dimrs-bts-rx".to_string())
                    .spawn(move || {
                        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            receive_loop(
                                &config,
                                rx,
                                clock,
                                timing_offset_samples,
                                queues,
                                &shutdown,
                                Services { sip, operations },
                            )
                        }))
                        .unwrap_or_else(|_| {
                            Err(BtsError::radio("the receive thread panicked".into()))
                        });
                        if result.is_err() {
                            shutdown.store(true, Ordering::Relaxed);
                        }
                        result
                    })
                    .map_err(|source| BtsError::ThreadSpawn {
                        name: "dimrs-bts-rx",
                        source,
                    })?,
            )
        }
        None => {
            info!(
                "radio kind {} cannot receive, so the uplink receiver is not started",
                radio.kind
            );
            None
        }
    };

    // Linux threads inherit priority, so start the receive thread before raising this one.
    let scheduling = realtime::apply(config.realtime, realtime::Role::Tx);
    let transmit = transmit_loop(
        &mut scheduler,
        radio.tx.as_mut(),
        &mut clock,
        &shared,
        &options,
        operations.as_ref(),
    );
    drop(scheduling);
    // Stop the receive thread whatever the transmit loop did, so a transmit error does not leave
    // it streaming.
    options.shutdown.store(true, Ordering::Relaxed);
    let received = receive.map(|handle| handle.join());
    let transmit = transmit?;

    let mut summary = RunSummary {
        downlink: transmit,
        papr_db: scheduler.papr_db(),
        ..RunSummary::default()
    };
    match received {
        None => {}
        Some(Ok(Ok(receive))) => {
            summary.uplink = receive.uplink;
            summary.control = receive.control;
            summary.capture = receive.capture;
        }
        Some(Ok(Err(error))) => return Err(error),
        Some(Err(_)) => return Err(BtsError::radio("the receive thread panicked".into())),
    }
    info!("cell down: {summary}");
    Ok(summary)
}

fn transmit_loop(
    scheduler: &mut DownlinkScheduler,
    tx: &mut dyn RadioTx,
    clock: &mut SlotClock,
    shared: &SharedSlotClock,
    options: &RunOptions,
    operations: Option<&Hub>,
) -> Result<DownlinkSummary, BtsError> {
    tx.prepare_transmit(scheduler.samples_per_slot())
        .map_err(BtsError::radio)?;
    tx.enable_transmit(true).map_err(BtsError::radio)?;
    if let Some(hub) = operations {
        hub.set_lifecycle(proto::Lifecycle::Running);
    }
    info!("transmit started");

    let result = transmit_slots(scheduler, tx, clock, shared, options, operations);
    let tail = scheduler.flush();
    let tail_result = if let Ok(sent_samples) = &result
        && *sent_samples > 0
    {
        dimrs_tx::check_sample_range(tail)
            .map_err(BtsError::from)
            .and_then(|()| send_samples(tx, shared, *sent_samples, tail).map(|_| ()))
    } else {
        Ok(())
    };
    if let Err(error) = &tail_result {
        warn!("the trailing transmit pulse was not sent: {error}");
    }
    let stopped = tx.stop().map_err(BtsError::radio);
    if let Err(error) = &stopped {
        warn!("disabling transmit failed: {error}");
    } else {
        info!("transmit stopped after {} slots", clock.slots_elapsed());
    }
    result
        .and(tail_result)
        .and(stopped)
        .map(|()| scheduler.summary())
}

fn transmit_slots(
    scheduler: &mut DownlinkScheduler,
    tx: &mut dyn RadioTx,
    clock: &mut SlotClock,
    shared: &SharedSlotClock,
    options: &RunOptions,
    operations: Option<&Hub>,
) -> Result<u64, BtsError> {
    let mut sent_samples = 0u64;
    let mut diagnostics = TxDiagnostics::default();
    while !options.shutdown.load(Ordering::Relaxed) {
        if options
            .slots
            .is_some_and(|limit| clock.slots_elapsed() >= limit)
        {
            return Ok(sent_samples);
        }
        let synthesis_start = Instant::now();
        let scheduled = scheduler.next_slot(clock.slot_number(), clock.frame_number())?;
        let synthesis_elapsed = synthesis_start.elapsed();
        if sent_samples == 0
            && let Some(epoch) = shared.hardware_epoch()
            && tx.get_hardware_time().map_err(BtsError::radio)? >= epoch.tx_ticks
        {
            return Err(BtsError::radio(
                "UHD scheduled TX startup deadline was missed".into(),
            ));
        }
        let timing = send_samples(tx, shared, sent_samples, scheduled.samples)?;
        diagnostics.observe(synthesis_elapsed, timing);
        sent_samples += scheduled.samples.len() as u64;
        if let Some(hub) = operations {
            if clock.slots_elapsed().is_multiple_of(HEALTH_INTERVAL_SLOTS)
                && scheduled.samples.len() >= telemetry::SPECTRUM_SAMPLES
            {
                let mut samples = [num_complex::Complex32::default(); telemetry::SPECTRUM_SAMPLES];
                samples.copy_from_slice(&scheduled.samples[..telemetry::SPECTRUM_SAMPLES]);
                let _ = hub.spectra.push(telemetry::SpectrumBlock {
                    samples,
                    sample_rate_hz: clock.sample_rate_hz(),
                    unix_ms: crate::operations::unix_ms(),
                });
            }
            hub.push(Telemetry::Tx(TxSlot {
                run_id: hub.run_id.clone(),
                slot: u32::from(scheduled.sn.get()),
                kind: scheduled.kind,
                units: scheduled.units,
                dedicated: scheduled.dedicated,
                transfer: scheduled.transfer,
            }));
        }
        clock.advance();
        shared.publish(clock.slots_elapsed());
        if let Some(hub) = operations {
            hub.counters
                .slots
                .store(clock.slots_elapsed(), Ordering::Relaxed);
            hub.counters
                .slot_number
                .store(u32::from(clock.slot_number().get()), Ordering::Relaxed);
            let power = scheduler.power();
            hub.counters.component_bits.store(
                power.peak_component().unwrap_or_default().to_bits(),
                Ordering::Relaxed,
            );
            hub.counters.peak_bits.store(
                power.peak_amplitude().unwrap_or_default().to_bits(),
                Ordering::Relaxed,
            );
            hub.counters
                .rms_bits
                .store(power.rms().unwrap_or_default().to_bits(), Ordering::Relaxed);
            let (dispatch_queued, dispatch_scheduled) = scheduler.dispatch_speech_counts();
            hub.counters
                .dispatch_speech_queued
                .store(dispatch_queued, Ordering::Relaxed);
            hub.counters
                .dispatch_speech_scheduled
                .store(dispatch_scheduled, Ordering::Relaxed);
            let (queued, forwarded) = scheduler.speech_counts();
            hub.counters.speech_queued.store(queued, Ordering::Relaxed);
            hub.counters
                .speech_scheduled
                .store(forwarded, Ordering::Relaxed);
            hub.counters.papr_bits.store(
                power.papr_db().unwrap_or_default().to_bits(),
                Ordering::Relaxed,
            );
        }
        if clock.slots_elapsed().is_multiple_of(HEALTH_INTERVAL_SLOTS) {
            info!(
                "TX state: {} ccch_queued={} min_estimated_lead_ms={:?} max_synthesis_us={} max_write_us={} max_sleep_overshoot_us={}",
                scheduler.summary(),
                scheduler.ccch_queue().len(),
                diagnostics.minimum_lead_ms,
                diagnostics.synthesis.as_micros(),
                diagnostics.write.as_micros(),
                diagnostics.sleep_overshoot.as_micros()
            );
            if let Some(lead_ms) = diagnostics.minimum_lead_ms.filter(|lead_ms| *lead_ms < 0.0) {
                warn!("transmit fell {:.1} ms behind the radio", -lead_ms);
            }
            report_health(tx, clock.slots_elapsed(), operations, &mut diagnostics);
            diagnostics.reset_timings();
        }
    }
    Ok(sent_samples)
}

fn send_samples(
    tx: &mut dyn RadioTx,
    shared: &SharedSlotClock,
    sample_index: u64,
    samples: &[num_complex::Complex32],
) -> Result<SendTiming, BtsError> {
    let mut timing = SendTiming::default();
    if let Some(epoch) = shared.hardware_epoch() {
        let ticks = epoch
            .ticks_at_sample(sample_index, shared.sample_rate_hz())
            .ok_or_else(|| {
                BtsError::radio("TX sample timestamp exceeds hardware clock range".into())
            })?;
        let query_start = Instant::now();
        let now = tx.get_hardware_time().map_err(BtsError::radio)?;
        timing.clock_query = query_start.elapsed();
        let after_query = Instant::now();
        let wait = transmit_lookahead_wait(ticks, now, epoch.tick_rate)?;
        if !wait.is_zero() {
            thread::sleep(wait);
        }
        let pacing_elapsed = after_query.elapsed();
        timing.sleep_overshoot = pacing_elapsed.saturating_sub(wait);
        timing.estimated_lead_ms = Some(
            (ticks as f64 - now as f64) * MILLISECONDS_PER_SECOND as f64 / epoch.tick_rate as f64
                - pacing_elapsed.as_secs_f64() * MILLISECONDS_PER_SECOND as f64,
        );
        let write_start = Instant::now();
        tx.transmit_at(samples, Some(ticks))
            .map_err(BtsError::radio)?;
        timing.write = write_start.elapsed();
    } else {
        let write_start = Instant::now();
        tx.transmit(samples).map_err(BtsError::radio)?;
        timing.write = write_start.elapsed();
    }
    Ok(timing)
}

fn transmit_lookahead_wait(
    target_ticks: u64,
    now_ticks: u64,
    tick_rate: u64,
) -> Result<Duration, BtsError> {
    if tick_rate == 0 {
        return Err(BtsError::radio("TX device clock rate is zero".into()));
    }
    // Socket acceptance does not bound queued RF time. Keep responses within the handset timers.
    let lead_ticks =
        u128::from(tick_rate) * u128::from(MAX_TX_LEAD_MS) / u128::from(MILLISECONDS_PER_SECOND);
    let wait_ticks = u128::from(target_ticks.saturating_sub(now_ticks)).saturating_sub(lead_ticks);
    let wait_ns = wait_ticks * 1_000_000_000 / u128::from(tick_rate);
    let wait_ns = u64::try_from(wait_ns)
        .map_err(|_| BtsError::radio("TX lookahead exceeds duration range".into()))?;
    Ok(Duration::from_nanos(wait_ns))
}

fn report_health(
    tx: &mut dyn RadioTx,
    slots_elapsed: u64,
    operations: Option<&Hub>,
    diagnostics: &mut TxDiagnostics,
) {
    let health = match tx.tx_health() {
        Ok(health) => health,
        Err(error) => {
            debug!("transmit health unavailable: {error}");
            return;
        }
    };
    if let Some(hub) = operations {
        hub.counters.has_health.store(true, Ordering::Relaxed);
        hub.counters
            .underflows
            .store(health.underflows, Ordering::Relaxed);
        hub.counters
            .late_packets
            .store(health.late_packets, Ordering::Relaxed);
        hub.counters
            .dropped_packets
            .store(health.dropped_packets, Ordering::Relaxed);
        hub.counters
            .sequence_errors
            .store(health.sequence_errors, Ordering::Relaxed);
    }
    let delta = diagnostics.fault_delta(health);
    if delta.underflows > 0
        || delta.late_packets > 0
        || delta.dropped_packets > 0
        || delta.sequence_errors > 0
    {
        warn!(
            "transmit is not keeping up at slot {slots_elapsed}: underflows={} late={} \
             dropped={} sequence_errors={} new_underflows={} new_late={} new_dropped={} new_sequence_errors={} \
             max_synthesis_us={} max_clock_query_us={} max_write_us={} max_sleep_overshoot_us={} min_estimated_lead_ms={:?}",
            health.underflows,
            health.late_packets,
            health.dropped_packets,
            health.sequence_errors,
            delta.underflows,
            delta.late_packets,
            delta.dropped_packets,
            delta.sequence_errors,
            diagnostics.synthesis.as_micros(),
            diagnostics.clock_query.as_micros(),
            diagnostics.write.as_micros(),
            diagnostics.sleep_overshoot.as_micros(),
            diagnostics.minimum_lead_ms
        );
    } else {
        info!(
            "TX radio health: slot={slots_elapsed} underflows={} late={} dropped={} sequence_errors={}",
            health.underflows, health.late_packets, health.dropped_packets, health.sequence_errors
        );
    }
}

struct ReceiveSummary {
    uplink: UplinkTotals,
    control: ControlSummary,
    capture: CaptureSummary,
}

struct TrafficOwnership {
    assignment: crate::control::Assignment,
    lease: TrafficLease,
}

struct DispatchOwnership {
    reservation: crate::control::DispatchReservation,
    lease: TrafficLease,
    rx: crate::dispatch::rx::DispatchRx,
}

impl DispatchOwnership {
    fn new(reservation: crate::control::DispatchReservation) -> Self {
        Self {
            lease: TrafficLease {
                channel: reservation.channel.channel,
                first_slot: reservation.assigned_at_slot,
                tcch_from_slot: Some(
                    reservation
                        .expires_at_slot
                        .saturating_sub(crate::dispatch::controller::HANG_TIME_SLOTS),
                ),
                end_slot: reservation.expires_at_slot,
            },
            rx: crate::dispatch::rx::DispatchRx::new(
                std::num::NonZeroU16::new(u16::from(reservation.channel.channel.interleave))
                    .expect("dispatch channel interleave is nonzero"),
            ),
            reservation,
        }
    }
}

fn update_dispatch_ownership(
    owners: &mut Vec<DispatchOwnership>,
    active: &[crate::control::DispatchReservation],
    now: u64,
    earliest: i64,
) {
    for &reservation in active {
        if !owners.iter().any(|owner| owner.reservation == reservation) {
            owners.push(DispatchOwnership::new(reservation));
        }
    }
    for owner in owners.iter_mut() {
        if !active.contains(&owner.reservation) {
            owner.lease.end_slot = owner
                .lease
                .end_slot
                .min(now.saturating_add(TRAFFIC_RELEASE_GUARD_SLOTS));
        }
    }
    owners.retain(|owner| i128::from(owner.lease.end_slot) > i128::from(earliest));
}

struct Receiver {
    speech: crate::traffic::SpeechQueue,
    control: ControlPlane,
    recorder: CaptureRecorder,
    window: ControlWindow,
    operations: Option<Hub>,
    registration: crate::registration::RegistrationController,
    dispatch: crate::dispatch::controller::DispatchController,
    traffic: std::collections::HashMap<u8, crate::traffic::TrafficRx>,
    traffic_ownership: Vec<TrafficOwnership>,
    dispatch_ownership: Vec<DispatchOwnership>,
}

impl Receiver {
    fn update_traffic_ownership(&mut self, now: u64) {
        for ownership in &mut self.traffic_ownership {
            if !self.control.assignments().contains(&ownership.assignment) {
                ownership.lease.end_slot = ownership
                    .lease
                    .end_slot
                    .min(now.saturating_add(TRAFFIC_RELEASE_GUARD_SLOTS));
            }
        }
        let earliest = self.window.traffic_history_start_slot();
        update_dispatch_ownership(
            &mut self.dispatch_ownership,
            self.control.dispatch_reservations(),
            now,
            earliest,
        );
        for owner in &mut self.dispatch_ownership {
            if let Some(until) = self.dispatch.traffic_until_slot(owner.reservation) {
                owner.lease.tcch_from_slot = Some(until);
            }
        }
        self.traffic_ownership
            .retain(|ownership| i128::from(ownership.lease.end_slot) > i128::from(earliest));
    }

    fn summary(&self) -> ReceiveSummary {
        ReceiveSummary {
            uplink: self.window.totals(),
            control: self.control.summary(),
            capture: self.recorder.summary(),
        }
    }
}

struct TransmitQueues {
    speech: crate::traffic::SpeechQueue,
    ccch: CcchQueue,
    dedicated: crate::dedicated::DedicatedQueue,
    dispatch: crate::dispatch::DispatchQueue,
}

struct Services {
    sip: Option<crate::sip::Gateway>,
    operations: Option<Hub>,
}

fn receive_loop(
    config: &BtsConfig,
    rx: Box<dyn RadioRx>,
    clock: Arc<SharedSlotClock>,
    timing_offset_samples: i64,
    queues: TransmitQueues,
    shutdown: &AtomicBool,
    Services { sip, operations }: Services,
) -> Result<ReceiveSummary, BtsError> {
    let TransmitQueues {
        speech,
        ccch: queue,
        dedicated,
        dispatch,
    } = queues;
    let mut worker = UplinkWorker::new(config, Arc::clone(&clock), timing_offset_samples)?;
    let mut receiver = Receiver {
        speech,
        control: ControlPlane::new(config)?,
        traffic: std::collections::HashMap::new(),
        traffic_ownership: Vec::new(),
        dispatch_ownership: Vec::new(),
        recorder: CaptureRecorder::new(
            &config.capture,
            config.uplink_frequency_hz(),
            config.radio.sample_rate_hz,
        ),
        window: worker.control_window(Vec::new(), false),
        operations: operations.clone(),
        dispatch: crate::dispatch::controller::DispatchController::new(
            config,
            dispatch,
            operations
                .as_ref()
                .map_or_else(|| "unmanaged".into(), |hub| (*hub.run_id).clone()),
        )
        .with_hub(operations.as_ref().map(|hub| hub.hub_ptt.clone()))
        .with_listener(operations.as_ref().map(|hub| hub.dispatch_listen.clone()))
        .with_microphone(
            operations
                .as_ref()
                .map_or_else(Default::default, |hub| hub.dispatch_audio.clone()),
        )
        .with_sip(sip.clone(), config.sip.talker_id),
        registration: crate::registration::RegistrationController::new(
            config,
            dedicated,
            operations.clone(),
        )?
        .with_sip(sip.clone()),
    };
    receiver.recorder.observe(operations.clone());
    receiver.recorder.timing(crate::capture::CaptureTiming {
        timing_offset_samples,
        sub_slot_phase_slots: crate::protocol::SUB_SLOT_PHASE_SLOTS,
        phase_tolerance_slots: config.uplink.phase_tolerance_slots,
        slot_zero: clock.slot_number_at(0).get(),
    });
    let (mut queued, mut writer) =
        crate::rx_queue::RxQueue::new(rx.as_ref(), config.uplink_window_samples());
    if clock.hardware_epoch().is_some() {
        writer.use_hardware_timestamps();
    }
    if let Some(hub) = &operations {
        writer.observe(hub.counters.clone());
        queued.observe(hub.counters.clone());
    }
    info!(
        "uplink decoder started: window={} samples capture_armed={}",
        worker.window_samples(),
        receiver.recorder.is_armed()
    );
    let capture_samples = receiver.recorder.is_armed();
    const CONTROL_QUEUE_MS: usize = 720;
    const MIN_CONTROL_QUEUE_WINDOWS: usize = 2;
    let control_queue_windows = CONTROL_QUEUE_MS
        .div_ceil(config.uplink.window_ms as usize)
        .max(MIN_CONTROL_QUEUE_WINDOWS);
    let assignments = Arc::new(crossbeam_queue::ArrayQueue::new(1));
    let (windows_tx, windows_rx) = crossbeam_channel::bounded(control_queue_windows);
    let (mut receiver, result) = thread::scope(|scope| -> Result<_, BtsError> {
        let reader = thread::Builder::new()
            .name("iden-radio-rx".to_string())
            .spawn_scoped(scope, move || {
                let _scheduling = realtime::apply(config.realtime, realtime::Role::Rx);
                crate::rx_queue::drain(rx, writer, shutdown)
            })
            .map_err(|source| BtsError::ThreadSpawn {
                name: "iden-radio-rx",
                source,
            })?;
        let control_assignments = Arc::clone(&assignments);
        let control_clock = Arc::clone(&clock);
        let control_queue = queue.clone();
        let control_worker = thread::Builder::new()
            .name("iden-control".to_string())
            .spawn_scoped(scope, move || {
                let result = receive_windows(
                    config,
                    windows_rx,
                    &control_clock,
                    &control_queue,
                    &mut receiver,
                    &control_assignments,
                    shutdown,
                );
                if result.is_err() {
                    shutdown.store(true, Ordering::Relaxed);
                }
                (receiver, result)
            })
            .map_err(|source| {
                shutdown.store(true, Ordering::Relaxed);
                BtsError::ThreadSpawn {
                    name: "iden-control",
                    source,
                }
            })?;
        let decoded = decode_windows(
            &mut queued,
            &mut worker,
            &windows_tx,
            &assignments,
            capture_samples,
            shutdown,
        );
        drop(windows_tx);
        if decoded.is_err() {
            shutdown.store(true, Ordering::Relaxed);
        }
        let (receiver, controlled) = control_worker
            .join()
            .map_err(|_| BtsError::radio("radio control worker panicked".into()))?;
        let read = reader
            .join()
            .map_err(|_| BtsError::radio("radio reader panicked".into()))?;
        Ok((receiver, decoded.and(controlled).and(read)))
    })?;
    if result.is_err() {
        shutdown.store(true, Ordering::Relaxed);
    }
    if receiver.operations.is_some() {
        receiver.dispatch.stop(
            receiver.registration.ledger_mut(),
            &mut receiver.control,
            &queue,
        )?;
    }
    receiver.registration.discontinue("Cell stopped")?;
    receiver.recorder.finish()?;
    receiver
        .registration
        .discontinue("Cell stopped before registration completed")?;
    info!(
        "uplink receiver stopped: {} | {} | {}",
        receiver.window.totals(),
        receiver.control.summary(),
        receiver.recorder.summary()
    );
    result?;
    Ok(receiver.summary())
}

fn receive_dispatch_channels(
    config: &BtsConfig,
    clock: &SharedSlotClock,
    receiver: &mut Receiver,
) -> Result<(), BtsError> {
    let mut channels: Vec<_> = receiver
        .dispatch_ownership
        .iter()
        .map(|owner| owner.lease.channel)
        .collect();
    channels.sort_unstable_by_key(|channel| (channel.interleave, channel.offset));
    channels.dedup();
    for (channel, bursts) in receiver.window.read_channels(&channels) {
        for burst in bursts {
            if !burst.color_code_is(config.color_code()?) {
                continue;
            }
            let Some(elapsed) = receiver.window.elapsed_basic_slot(burst.time_s) else {
                continue;
            };
            let sn = receiver.window.basic_slot_number(burst.time_s);
            let Some(owner) = receiver.dispatch_ownership.iter_mut().rev().find(|owner| {
                owner.lease.channel == channel && owner.lease.owns_traffic(elapsed, sn)
            }) else {
                continue;
            };
            if let Some(ntu) = owner.rx.speech(&burst, sn) {
                receiver
                    .dispatch
                    .on_speech(owner.reservation, elapsed, clock.slots_elapsed(), ntu);
            }
            let message = match owner.rx.push(&burst, sn) {
                Ok(Some(message)) => message,
                Ok(None) => continue,
                Err(error) => {
                    debug!(
                        "uplink dispatch ACCH decode: channel={} sn={sn} error={error}",
                        owner.reservation.channel.channel_identifier
                    );
                    continue;
                }
            };
            if let Some(hub) = &receiver.operations {
                if crate::dispatch::rx::is_end_of_transmission(&message) {
                    receiver.dispatch.on_end_transmission(
                        receiver.registration.ledger_mut(),
                        owner.reservation,
                        clock.slots_elapsed(),
                    )?;
                }
                let mut record = telemetry::message(
                    &hub.run_id,
                    "ACCH",
                    u32::from(sn.get()),
                    message.octets,
                    proto::Direction::Uplink,
                    proto::Integrity::CrcValid,
                );
                record.session_id = owner.reservation.journal_session(&hub.run_id);
                record.sapi = Some(u32::from(message.sapi));
                record.sample_index = Some(
                    (receiver.window.window_start_sample() as i128
                        + (burst.time_s * f64::from(config.radio.sample_rate_hz)).round() as i128)
                        .max(0) as u64,
                );
                hub.push(Telemetry::Message(record));
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct DecoderAssignments {
    channels: Vec<Channel>,
    leases: Vec<TrafficLease>,
}

#[derive(Default)]
struct ReceiveLevel {
    peak: f32,
    clipped_samples: usize,
}

impl ReceiveLevel {
    const CLIP_LEVEL: f32 = 0.98;
    const MIN_CLIPPED_SAMPLES: usize = 16;

    fn observe(&mut self, samples: &[num_complex::Complex32]) {
        for sample in samples {
            let level = sample.re.abs().max(sample.im.abs());
            self.peak = self.peak.max(level);
            self.clipped_samples += usize::from(level >= Self::CLIP_LEVEL);
        }
    }

    fn overloaded(&self) -> bool {
        self.clipped_samples >= Self::MIN_CLIPPED_SAMPLES
    }

    fn report(self) {
        let peak_dbfs = 20.0 * self.peak.log10();
        if self.overloaded() {
            warn!(
                "the receiver is overloaded, so calls can fade or drop: peak_dbfs={peak_dbfs:.1} \
                 clipped_samples={}. Decrease radio.rx_gain_db or move the phone away",
                self.clipped_samples
            );
        } else {
            info!("RX level: peak_dbfs={peak_dbfs:.1}");
        }
    }
}

struct DecodedWindow {
    window: ControlWindow,
    output: Option<dimrs_rx::UplinkOutput>,
    decode_us: u128,
}

fn decode_windows(
    rx: &mut crate::rx_queue::RxQueue,
    worker: &mut UplinkWorker,
    windows: &crossbeam_channel::Sender<DecodedWindow>,
    updates: &crossbeam_queue::ArrayQueue<DecoderAssignments>,
    capture_samples: bool,
    shutdown: &AtomicBool,
) -> Result<(), BtsError> {
    let mut assignments = DecoderAssignments::default();
    let mut dropped_windows = 0u64;
    let mut level = ReceiveLevel::default();
    let mut last_level = Instant::now();
    while !rx.ended() && !shutdown.load(Ordering::Relaxed) {
        let full = worker.fill_window_with_poll(rx, || Ok(()))?;
        if !full && (!rx.ended() || worker.window().is_empty()) {
            continue;
        }
        level.observe(worker.window());
        if last_level.elapsed() >= STATE_INTERVAL {
            std::mem::take(&mut level).report();
            last_level = Instant::now();
        }
        while let Some(update) = updates.pop() {
            assignments = update;
        }
        let started = Instant::now();
        let output = full
            .then(|| worker.decode_traffic_leases(&assignments.leases))
            .transpose()?;
        let channels = if let Some(output) = &output {
            worker.read_channels(&assignments.channels, output.basic_slot_scan.as_ref())?
        } else {
            Vec::new()
        };
        let mut batch = DecodedWindow {
            window: worker.control_window(channels, capture_samples),
            output,
            decode_us: started.elapsed().as_micros(),
        };
        if dropped_windows != 0 {
            batch.window.mark_discontinuity();
        }
        match submit_control_window(windows, batch, shutdown)? {
            Submitted::Accepted => {
                if dropped_windows != 0 {
                    warn!("radio control worker caught up after {dropped_windows} dropped windows");
                    dropped_windows = 0;
                }
            }
            Submitted::Dropped => {
                if dropped_windows == 0 {
                    warn!("radio control worker is behind, dropping decoded windows");
                }
                dropped_windows += 1;
            }
        }
        if full {
            worker.advance();
        }
    }
    Ok(())
}

enum Submitted {
    Accepted,
    Dropped,
}

fn submit_control_window(
    windows: &crossbeam_channel::Sender<DecodedWindow>,
    batch: DecodedWindow,
    shutdown: &AtomicBool,
) -> Result<Submitted, BtsError> {
    match windows.try_send(batch) {
        Ok(()) => Ok(Submitted::Accepted),
        Err(crossbeam_channel::TrySendError::Full(_)) => Ok(Submitted::Dropped),
        Err(_) if shutdown.load(Ordering::Relaxed) => Ok(Submitted::Accepted),
        Err(error) => Err(BtsError::radio(
            format!("radio control worker cannot accept decoded window: {error}").into(),
        )),
    }
}

// A storage failure skips one control step. The radio keeps running and the next poll
// retries from durable state.
fn contain_store<T>(result: Result<T, BtsError>, step: &str) -> Result<Option<T>, BtsError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(BtsError::Operations(error)) => {
            warn!("{step} skipped after a storage error: {error}");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn receive_windows(
    config: &BtsConfig,
    windows: crossbeam_channel::Receiver<DecodedWindow>,
    clock: &SharedSlotClock,
    queue: &CcchQueue,
    receiver: &mut Receiver,
    updates: &crossbeam_queue::ArrayQueue<DecoderAssignments>,
    shutdown: &AtomicBool,
) -> Result<(), BtsError> {
    const CONTROL_POLL_INTERVAL: Duration = Duration::from_millis(5);
    let mut last_state = Instant::now();
    let mut previous = UplinkTotals::default();
    let mut max_decode_us = 0;
    let mut max_processing_us = 0;
    while !shutdown.load(Ordering::Relaxed) {
        let now = clock.slots_elapsed();
        contain_store(
            receiver.registration.poll_call_audio(&receiver.speech, now),
            "call audio poll",
        )?;
        if let Some(hub) = &receiver.operations {
            receiver.dispatch.poll_microphone(&hub.dispatch_audio, now);
        }
        let batch = match windows.recv_timeout(CONTROL_POLL_INTERVAL) {
            Ok(batch) => batch,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        };
        let previous_end = receiver.window.end_sample();
        receiver.window = batch.window;
        let full = batch.output.is_some();
        if last_state.elapsed() >= STATE_INTERVAL {
            let totals = receiver.window.totals();
            let metrics = receiver.operations.as_ref().map(|hub| &hub.counters);
            let heard = metrics
                .map(|c| c.last_uplink_unix_ms.load(Ordering::Relaxed))
                .filter(|value| *value != 0);
            info!(
                "RX state: tx_slot={} window_sn0={} control_pending_windows={} assigned_channels={:?} transfers={} dispatch_leases={:?} power_regions_delta={} bursts_delta={} crc19_valid_delta={} unplaced_delta={} basic_slots_delta={} rx_drops={:?} rx_overflows={:?} last_uplink_age_ms={:?} totals=({totals})",
                clock.slot_number(),
                receiver.window.slot_source().grid.sn0,
                windows.len(),
                receiver
                    .control
                    .assignments()
                    .iter()
                    .map(|a| a.channel.channel_identifier)
                    .collect::<Vec<_>>(),
                receiver.control.transfers().len(),
                receiver
                    .control
                    .dispatch_reservations()
                    .iter()
                    .map(|r| (
                        r.channel.channel_identifier,
                        r.expires_at_slot.saturating_sub(clock.slots_elapsed())
                    ))
                    .collect::<Vec<_>>(),
                totals.power_regions.saturating_sub(previous.power_regions),
                totals.bursts.saturating_sub(previous.bursts),
                totals.crc_valid.saturating_sub(previous.crc_valid),
                totals
                    .unplaced_bursts
                    .saturating_sub(previous.unplaced_bursts),
                totals.basic_slots.saturating_sub(previous.basic_slots),
                metrics.map(|c| c.rx_drops.load(Ordering::Relaxed)),
                metrics.map(|c| c.rx_overflows.load(Ordering::Relaxed)),
                heard.and_then(|value| u64::try_from(crate::operations::unix_ms())
                    .ok()
                    .map(|now| now.saturating_sub(value)))
            );
            info!(
                "RX processing: window_ms={} max_decode_us={} max_processing_us={}",
                config.uplink.window_ms, max_decode_us, max_processing_us
            );
            max_decode_us = 0;
            max_processing_us = 0;
            previous = totals;
            last_state = Instant::now();
        }
        if let Some(first_sample) = receiver.window.take_discontinuity() {
            receiver.recorder.discontinuity(first_sample)?;
            let blind_slots = blind_slots(
                previous_end,
                receiver.window.window_start_sample(),
                clock.samples_per_slot(),
            );
            warn!("RX interrupted for {blind_slots} slots. Calls and registrations continue");
            for traffic in receiver.traffic.values_mut() {
                traffic.interrupted(blind_slots);
            }
            receiver.registration.extend_deadlines(blind_slots);
            for owner in &mut receiver.dispatch_ownership {
                owner.rx.reset();
            }
            if let Some(hub) = &receiver.operations {
                hub.push(Telemetry::Gap);
            }
        }
        if !full {
            if !receiver.window.window().is_empty() {
                receiver.recorder.push(receiver.window.window())?;
            }
            continue;
        }
        // A continuous capture keeps a rolling file open, so it is opened before the window is
        // pushed rather than from the pre-trigger ring.
        if receiver.recorder.records_continuously() && !receiver.recorder.is_recording() {
            receiver.recorder.trigger(&Trigger::new(
                TriggerReason::Always,
                clock.slot_number().get(),
            ))?;
        }
        let processing_started = Instant::now();
        receiver.recorder.push(receiver.window.window())?;
        receiver.update_traffic_ownership(clock.slots_elapsed());
        let output = batch.output.expect("full window has decoded output");
        max_decode_us = max_decode_us.max(batch.decode_us);
        receiver.control.expire(clock.slots_elapsed());
        receiver.registration.ledger_mut().sync();
        if receiver.operations.is_some() {
            let dispatch_started = Instant::now();
            contain_store(
                receiver.dispatch.poll(
                    receiver.registration.ledger_mut(),
                    &mut receiver.control,
                    queue,
                    clock.slots_elapsed(),
                ),
                "dispatch poll",
            )?;
            let dispatch_us = dispatch_started.elapsed().as_micros();
            const SLOW_DISPATCH_POLL_US: u128 = 100_000;
            if dispatch_us >= SLOW_DISPATCH_POLL_US {
                warn!("RX dispatch stall: dispatch_poll_us={dispatch_us}");
            }
        }
        if let Some(hub) = &receiver.operations {
            receiver
                .dispatch
                .poll_microphone(&hub.dispatch_audio, clock.slots_elapsed());
        }
        receiver
            .traffic
            .retain(|_, traffic| receiver.control.assignments().contains(&traffic.assignment));
        for assignment in contain_store(
            receiver
                .registration
                .poll(clock.slots_elapsed(), receiver.control.assignments()),
            "registration poll",
        )?
        .unwrap_or_default()
        {
            receiver.control.release(assignment);
        }
        receiver.update_traffic_ownership(clock.slots_elapsed());
        contain_store(
            receiver.registration.poll_sms(
                queue,
                receiver.control.assignments(),
                clock.slots_elapsed(),
            ),
            "SMS and call poll",
        )?;
        contain_store(
            receiver
                .registration
                .poll_call_audio(&receiver.speech, clock.slots_elapsed()),
            "call audio poll",
        )?;
        contain_store(
            receive_dispatch_channels(config, clock, receiver),
            "dispatch channel reception",
        )?;
        // Read the assigned channels before answering this window's random access, so a mobile
        // is read on the channel it already holds rather than on one granted a moment ago.
        let channels: Vec<Channel> = receiver
            .control
            .assignments()
            .iter()
            .map(|a| a.channel.channel)
            .collect();
        if !channels.is_empty() {
            let decoded = receiver.window.read_channels(&channels);
            for (channel, bursts) in decoded {
                let Some(assignment) = receiver
                    .control
                    .assignments()
                    .iter()
                    .find(|a| a.channel.channel == channel)
                else {
                    continue;
                };
                for burst in bursts {
                    if assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser {
                        if !burst.color_code_is(config.color_code()?) {
                            continue;
                        }
                        let sn = receiver.window.basic_slot_number(burst.time_s);
                        let traffic = receiver
                            .traffic
                            .entry(assignment.channel.channel_identifier)
                            .or_insert_with(|| crate::traffic::TrafficRx::new(*assignment));
                        traffic.hear(&burst, clock.slots_elapsed());
                        let first_speech = !traffic.has_speech();
                        let peer = receiver.registration.speech_peer(*assignment);
                        if (peer.is_some() || receiver.registration.has_sip_audio(*assignment))
                            && let Some(unit) = traffic.speech(&burst, sn)
                        {
                            if let Some(destination) = peer {
                                receiver.speech.push_unit(
                                    destination,
                                    clock.slots_elapsed(),
                                    &unit,
                                );
                            }
                            receiver.registration.receive_sip_audio(*assignment, unit);
                            if first_speech {
                                receiver.recorder.trigger(
                                    &Trigger::new(TriggerReason::Speech, sn.get())
                                        .with_assignment(assignment),
                                )?;
                            }
                        }
                        match traffic.push(&burst, sn) {
                            Ok(Some(frame)) => {
                                receiver.registration.receive(
                                    *assignment,
                                    frame,
                                    clock.slots_elapsed(),
                                )?;
                                if let Some(hub) = &receiver.operations {
                                    hub.push(Telemetry::Basic {
                                        channel: "ACCH",
                                        session: hub.session(assignment),
                                        slot: u32::from(sn.get()),
                                        sample_index: (receiver.window.window_start_sample()
                                            as i128
                                            + (burst.time_s
                                                * f64::from(config.radio.sample_rate_hz))
                                            .round()
                                                as i128)
                                            .max(0)
                                            as u64,
                                        frame,
                                    });
                                }
                            }
                            Ok(None) => {}
                            Err(error) => {
                                debug!(
                                    "uplink ACCH decode: channel={} sn={sn} error={error}",
                                    assignment.channel.channel_identifier
                                );
                                receiver.recorder.trigger(
                                    &Trigger::new(TriggerReason::DecodeFailure, sn.get())
                                        .with_assignment(assignment),
                                )?;
                            }
                        }
                        continue;
                    }
                    if !burst.crc_valid && burst.color_code_is(config.color_code()?) {
                        receiver.recorder.trigger(
                            &Trigger::new(
                                TriggerReason::DecodeFailure,
                                receiver.window.basic_slot_number(burst.time_s).get(),
                            )
                            .with_assignment(assignment),
                        )?;
                    }
                    if burst.crc_valid
                        && burst.color_code_is(config.color_code()?)
                        && let Some(frame) = burst.frame
                    {
                        contain_store(
                            receiver.registration.receive(
                                *assignment,
                                frame,
                                clock.slots_elapsed(),
                            ),
                            "dedicated channel frame",
                        )?;
                        if let Some(hub) = &receiver.operations {
                            hub.push(Telemetry::Basic {
                                channel: "DCCH",
                                session: hub.session(assignment),
                                slot: u32::from(
                                    receiver.window.basic_slot_number(burst.time_s).get(),
                                ),
                                sample_index: (receiver.window.window_start_sample() as i128
                                    + (burst.time_s * f64::from(config.radio.sample_rate_hz))
                                        .round() as i128)
                                    .max(0) as u64,
                                frame,
                            });
                        }
                    }
                }
            }
        }
        supervise_call_channels(receiver, clock.slots_elapsed())?;
        for transfer in receiver.registration.take_cancelled_transfers() {
            receiver.control.cancel_transfer(transfer);
        }
        for source in receiver.registration.pending_transfer_requests() {
            if let Some(transfer) = receiver
                .control
                .reserve_call_transfer(source, clock.slots_elapsed())
            {
                if contain_store(
                    receiver
                        .registration
                        .prepare_transfer(transfer, clock.slots_elapsed()),
                    "channel transfer",
                )?
                .unwrap_or(false)
                {
                    receiver.recorder.trigger(
                        &Trigger::new(TriggerReason::ChannelTransfer, clock.slot_number().get())
                            .with_assignment(&transfer.target),
                    )?;
                } else {
                    receiver.control.cancel_transfer(transfer);
                }
            } else {
                debug!(
                    "call waiting for traffic channel capacity: random_reference={:#08X}",
                    source.random_reference
                );
            }
        }
        for burst in &output.bursts {
            let is_basic = output.basic_slot_scan.as_ref().is_some_and(|scan| {
                scan.bursts.iter().any(|basic| {
                    basic.crc_valid
                        && basic.color_code_is(config.color_code().expect("validated color code"))
                        && (basic.time_s - burst.time_s).abs() < BASIC_RACH_MATCH_TOLERANCE_S
                })
            });
            if is_basic {
                debug!(
                    "uplink burst classified as CRC-29 valid dedicated control at t={:.6}s",
                    burst.time_s
                );
                continue;
            }
            contain_store(
                answer_burst(config, burst, clock, queue, receiver),
                "random access burst",
            )?;
        }
        if let Some(hub) = &receiver.operations {
            let last = output.bursts.iter().rev().find(|b| b.crc_valid);
            hub.push(Telemetry::Receiver {
                uplink: receiver.window.totals(),
                control: receiver.control.summary(),
                assignments: receiver.control.assignments().to_vec(),
                cfo_hz: last.map(|b| b.carrier_offset_hz),
                evm: last.map(|b| b.data_evm),
            });
        }
        max_processing_us = max_processing_us.max(processing_started.elapsed().as_micros());
        receiver.update_traffic_ownership(clock.slots_elapsed());
        let mut channels = receiver
            .control
            .assignments()
            .iter()
            .map(|assignment| assignment.channel.channel)
            .chain(
                receiver
                    .dispatch_ownership
                    .iter()
                    .map(|owner| owner.lease.channel),
            )
            .collect::<Vec<_>>();
        channels.sort_unstable_by_key(|channel| (channel.interleave, channel.offset));
        channels.dedup();
        let leases = receiver
            .traffic_ownership
            .iter()
            .map(|owner| owner.lease)
            .chain(receiver.dispatch_ownership.iter().map(|owner| owner.lease))
            .collect();
        updates.force_push(DecoderAssignments { channels, leases });
    }
    Ok(())
}

fn answer_burst(
    config: &BtsConfig,
    burst: &dimrs_rx::UplinkBurst,
    clock: &SharedSlotClock,
    queue: &CcchQueue,
    receiver: &mut Receiver,
) -> Result<(), BtsError> {
    if !burst.crc_valid {
        receiver.recorder.trigger(&Trigger::new(
            TriggerReason::DecodeFailure,
            burst
                .position
                .map_or(clock.slot_number().get(), |p| p.slot_number.get()),
        ))?;
    }

    if burst.crc_valid && !burst.color_code_is(config.color_code()?) {
        info!(
            "RACH rejected: reason=color_code time_s={:.6} received={:?} expected={}",
            burst.time_s,
            burst.color_code,
            config.color_code()?
        );
        return Ok(());
    }

    // A burst with no position has no slot number, so the receiver never descrambled it and it
    // holds no message. The off-grid report has to come before the message check or a
    // mis-calibrated grid looks like an empty uplink.
    let mut journaled = None;
    if let Some(hub) = &receiver.operations {
        if burst.crc_valid {
            if let Some(raw) = &burst.octets {
                let mut message = telemetry::message(
                    &hub.run_id,
                    "RACH",
                    u32::from(burst.slot_number.map(|s| s.get()).unwrap_or_default()),
                    raw.to_vec(),
                    proto::Direction::Uplink,
                    proto::Integrity::CrcValid,
                );
                message.sample_index = Some(
                    receiver.window.window_start_sample()
                        + (burst.time_s * f64::from(config.radio.sample_rate_hz)).max(0.0) as u64,
                );
                journaled = Some(message);
            }
        } else {
            hub.event(
                proto::EventLevel::Info,
                "rach",
                format!(
                    "Burst CRC-19 failed at {:.6}s, CFO {:.1}Hz, EVM {:.2}%",
                    burst.time_s,
                    burst.carrier_offset_hz,
                    burst.data_evm * 100.0
                ),
            );
        }
    }
    let answered = respond_to_burst(config, burst, clock, queue, receiver);
    if let (Some(hub), Some(mut message)) = (&receiver.operations, journaled) {
        if let Ok(Some(assignment)) = &answered {
            message.session_id = hub.session(assignment);
        }
        hub.push(Telemetry::Message(message));
    }
    answered.map(|_| ())
}

/// Returns the assignment a Channel Request or Assignment Access refers to, so the burst is
/// journaled in that channel's session.
fn respond_to_burst(
    config: &BtsConfig,
    burst: &dimrs_rx::UplinkBurst,
    clock: &SharedSlotClock,
    queue: &CcchQueue,
    receiver: &mut Receiver,
) -> Result<Option<crate::control::Assignment>, BtsError> {
    let Some(position) = burst.position else {
        if burst.crc_valid {
            warn!(
                "a CRC-19 valid random-access burst at t={:.6}s sits off the sub-slot grid, so \
                 it has no slot number to descramble with and goes unanswered. Set \
                 radio.rx_to_tx_delay_ns or uplink.auto_calibrate",
                burst.time_s
            );
        }
        return Ok(None);
    };
    if burst.crc_valid
        && matches!(
            burst.message,
            Some(
                dimrs_l3::RachMessage::GroupCallRequest { .. }
                    | dimrs_l3::RachMessage::GroupCallIncomingResponse { .. }
                    | dimrs_l3::RachMessage::GroupCallFloorRequest { .. }
            )
        )
    {
        if burst.color_code_is(config.color_code()?) {
            receiver.recorder.trigger(&Trigger::new(
                TriggerReason::DispatchAccess,
                position.slot_number.get(),
            ))?;
        }
        info!(
            "PTT access: sn={} sub_slot={} message={:?}",
            position.slot_number, position.sub_slot, burst.message
        );
    }
    if burst.crc_valid
        && burst.color_code_is(config.color_code()?)
        && let Some(dimrs_l3::RachMessage::GroupCallFloorRequest {
            individual_id,
            modifier,
        }) = burst.message
    {
        if let Some(elapsed) = receiver.window.elapsed_basic_slot(burst.time_s)
            && let Some(owner) = receiver
                .dispatch_ownership
                .iter()
                .rev()
                .find(|owner| owner.lease.owns_tcch(elapsed, position.slot_number))
            && receiver.operations.is_some()
        {
            receiver.dispatch.on_floor_request(
                receiver.registration.ledger_mut(),
                &mut receiver.control,
                queue,
                crate::dispatch::controller::FloorRequest {
                    reservation: owner.reservation,
                    individual_id,
                    modifier,
                    received_slot: elapsed,
                    now: clock.slots_elapsed(),
                },
            )?;
        }
        return Ok(None);
    }
    if burst.crc_valid
        && let Some(
            message @ (dimrs_l3::RachMessage::GroupCallIncomingResponse { .. }
            | dimrs_l3::RachMessage::GroupCallRequest { .. }),
        ) = burst.message
    {
        if receiver.operations.is_some() {
            receiver.dispatch.on_response(
                receiver.registration.ledger_mut(),
                &mut receiver.control,
                queue,
                message,
                clock.slots_elapsed(),
            )?;
        }
        return Ok(None);
    }
    if burst.crc_valid
        && let Some(dimrs_l3::RachMessage::RegistrationRenewal(request)) = burst.message
    {
        use dimrs_l3::renewal::RenewalResponse;
        let accepted = receiver.registration.renew_dispatch(request)?;
        // STD-32 Table 4.4.5.1-3: N3156 = 1 echo, N3153 = 2 Accept or Reject repeats.
        const ECHO_REPETITIONS: usize = 1;
        const RENEWAL_RESPONSE_REPETITIONS: usize = 2;
        let result = if accepted {
            RenewalResponse::Accept
        } else {
            RenewalResponse::Reject
        };
        for response in [RenewalResponse::Echo, result] {
            let unit = dimrs_l2::CcchUnit::new(
                request.encode(response)?,
                dimrs_l2::ccch::partial_id(request.individual_id),
            );
            let repetitions = if response == RenewalResponse::Echo {
                ECHO_REPETITIONS
            } else {
                RENEWAL_RESPONSE_REPETITIONS
            };
            let sent = (0..repetitions).take_while(|_| queue.push(unit)).count();
            if sent < repetitions {
                warn!(
                    "Registration renewal response cut short by a full CCCH: individual_id={:#08X} sent={sent}/{repetitions}",
                    request.individual_id
                );
            }
        }
        info!(
            "Dispatch registration renewal: individual_id={:#08X} old_lai={} accepted={accepted}",
            request.individual_id, request.local_lai
        );
        return Ok(None);
    }
    if burst.crc_valid
        && let Some(dimrs_l3::RachMessage::DeregistrationRequest { individual_id }) = burst.message
    {
        receiver.registration.detach(
            &dimrs_l3::registration::MobileIdentity::Individual(individual_id),
            proto::RegistrationService::Dispatch,
        )?;
        // STD-32 §4.4.3.6: N3156 = 1 echo answers every request. The phone repeats the request
        // until it receives one.
        let echo = dimrs_l3::deactivation::Deactivation { individual_id }.encode_echo()?;
        if !queue.push(dimrs_l2::CcchUnit::new(
            echo,
            dimrs_l2::ccch::partial_id(individual_id),
        )) {
            warn!(
                "De-activate Request Echo dropped by a full CCCH: individual_id={individual_id:#08X}"
            );
        }
        return Ok(None);
    }
    if burst.crc_valid
        && burst.color_code_is(config.color_code()?)
        && let Some(dimrs_l3::RachMessage::AssignmentAccess { random_reference }) = burst.message
    {
        let target = receiver.control.transfers().iter().find(|transfer| {
            transfer.target.random_reference == random_reference
                && transfer
                    .target
                    .channel
                    .channel
                    .contains(position.slot_number)
        });
        if let Some(transfer) = target.copied() {
            let now = clock.slots_elapsed();
            if crate::VoiceCodec::from_interleave(transfer.target.channel.channel.interleave)
                .is_some()
                && transfer.target.expires_at_slot > now
                && transfer.source.expires_at_slot > now
                && receiver.registration.activate_transfer(transfer, now)?
            {
                receiver
                    .control
                    .activate_transfer(transfer, now)
                    .expect("selected traffic transfer has not expired");
                receiver.traffic_ownership.push(TrafficOwnership {
                    assignment: transfer.target,
                    lease: TrafficLease {
                        channel: transfer.target.channel.channel,
                        tcch_from_slot: None,
                        first_slot: now,
                        end_slot: transfer.target.expires_at_slot,
                    },
                });
                receiver.traffic.insert(
                    transfer.target.channel.channel_identifier,
                    crate::traffic::TrafficRx::new(transfer.target),
                );
                info!(
                    "Traffic signaling activated: random_reference={random_reference:#08X} channel={} sn={}",
                    transfer.target.channel.channel_identifier, position.slot_number
                );
                return Ok(Some(transfer.target));
            }
            info!(
                "Assignment Access: random_reference={random_reference:#08X} channel={} sn={}",
                transfer.target.channel.channel_identifier, position.slot_number
            );
            receiver.recorder.trigger(
                &Trigger::new(TriggerReason::Assignment, position.slot_number.get())
                    .with_assignment(&transfer.target),
            )?;
            return Ok(Some(transfer.target));
        } else {
            warn!(
                "Assignment Access has no matching prepared traffic channel: random_reference={random_reference:#08X} sn={}",
                position.slot_number
            );
        }
        return Ok(None);
    }
    let Some(request) = burst.channel_request() else {
        return Ok(None);
    };
    let color_code = config.color_code()?;
    if !burst.color_code_is(color_code) {
        debug!(
            "ignoring a Channel Request with color code {}/{} on a cell using {color_code}",
            burst.color_code[0], burst.color_code[1]
        );
        return Ok(None);
    }
    info!(
        "Channel Request sn={} sub_slot={} reason={} random_reference={:#08X}",
        position.slot_number, position.sub_slot, request.setup_reason, request.random_reference
    );
    receiver.recorder.trigger(&Trigger::new(
        TriggerReason::RandomAccess,
        position.slot_number.get(),
    ))?;

    let outcome = receiver.control.on_channel_request(
        request,
        position.slot_number,
        position.sub_slot,
        clock.slots_elapsed(),
    )?;
    // A repeated Immediate Assignment only helps a mobile still waiting for its DCCH. Repeating
    // one for an established or traffic channel would send a second mobile with the same random
    // reference onto a channel already in use.
    if let crate::control::AccessOutcome::Repeated { assignment, .. } = outcome
        && !(assignment.channel_type == dimrs_l3::ie::ChannelType::Dcch
            && receiver.registration.in_request(assignment))
    {
        info!(
            "Channel Request ignored: random_reference={:#08X} matches channel={:#04X} already in use",
            request.random_reference, assignment.channel.channel_identifier
        );
        return Ok(None);
    }
    if !queue.push(outcome.unit()) {
        warn!(
            "the CCCH queue is full, so the {} for random_reference={:#08X} never reaches the air",
            outcome.message_name(),
            request.random_reference
        );
    }
    if let crate::control::AccessOutcome::Assigned { assignment, .. } = outcome {
        receiver.registration.assigned(assignment)?;
    }
    if let Some(assignment) = outcome.assignment() {
        receiver.recorder.trigger(
            &Trigger::new(TriggerReason::Assignment, clock.slot_number().get())
                .with_assignment(&assignment),
        )?;
    }
    Ok(outcome.assignment())
}

fn blind_slots(previous_end: u64, start: u64, samples_per_slot: u32) -> u64 {
    if previous_end == 0 {
        return 0;
    }
    start
        .saturating_sub(previous_end)
        .div_ceil(u64::from(samples_per_slot))
}

fn supervise_call_channels(receiver: &mut Receiver, now: u64) -> Result<(), BtsError> {
    let lost = receiver
        .control
        .assignments()
        .iter()
        .filter(|a| a.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser)
        .filter(|a| {
            let traffic = receiver
                .traffic
                .entry(a.channel.channel_identifier)
                .or_insert_with(|| crate::traffic::TrafficRx::new(**a));
            if traffic.assignment != **a {
                *traffic = crate::traffic::TrafficRx::new(**a);
            }
            traffic.link_lost(now, RADIO_LINK_TIMEOUT_SLOTS)
        })
        .copied()
        .collect::<Vec<_>>();
    for assignment in lost {
        if receiver.registration.releasing(assignment) {
            continue;
        }
        warn!(
            "Radio link lost: no burst heard for {} s, releasing traffic channel={:#04X} random_reference={:#08X}",
            RADIO_LINK_TIMEOUT_SLOTS * crate::config::SLOT_PERIOD_MS / 1000,
            assignment.channel.channel_identifier,
            assignment.random_reference
        );
        let releasing = contain_store(
            receiver.registration.radio_link_lost(assignment, now),
            "radio link release",
        )?;
        if releasing != Some(true) {
            receiver.control.release(assignment);
        }
    }
    Ok(())
}

#[cfg(test)]
mod operations_tests {
    use super::*;
    use crate::operations::proto::operations_client::OperationsClient;
    use crate::operations::{Hub, Server, proto};
    use std::path::Path;

    #[test]
    fn managed_file_radio_journals_broadcast_without_null_fill() {
        let directory =
            std::env::temp_dir().join(format!("iden-managed-{}", crate::operations::unix_ms()));
        std::fs::create_dir_all(&directory).unwrap();
        let mut config = BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        config.radio.device = sdr_hal::config::DeviceConfig::file_output(
            directory.join("downlink.wav").display().to_string(),
        );
        let (hub, _, journal) = Hub::new(
            &directory.join("state.sqlite"),
            &config,
            include_str!("../tests/data/bts.example.yaml").into(),
            "tests/data/bts.example.yaml".into(),
        )
        .unwrap();
        let (run, _) = hub.for_run().unwrap();
        let summary = run_managed(&config, RunOptions::for_slots(100), run).unwrap();
        assert_eq!(summary.downlink.slots, 100);
        journal.finish();
        let server = Server::start("127.0.0.1:0".parse().unwrap(), hub).unwrap();
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let mut client = OperationsClient::connect(format!("http://{}", server.address()))
                .await
                .unwrap();
            let records = client
                .list_messages(proto::MessageQuery {
                    limit: 200,
                    ..Default::default()
                })
                .await
                .unwrap()
                .into_inner()
                .messages;
            assert!(
                records
                    .iter()
                    .any(|m| m.channel == "BCCH" && m.name == "System Information 0")
            );
            assert!(records.iter().all(|m| m.channel != "CCCH"));
            assert!(
                records.iter().all(|m| !m.raw_pdu.is_empty()
                    && m.integrity == proto::Integrity::TxSubmitted as i32)
            );
        });
        server.stop().unwrap();
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(test)]
mod hardware_timing_tests {
    use super::*;
    use std::path::Path;

    fn config() -> BtsConfig {
        BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap()
    }
    #[test]
    fn storage_errors_skip_one_control_step_and_other_errors_still_stop() {
        let skipped: Result<u8, BtsError> = Err(BtsError::Operations(
            crate::operations::StoreError::Invalid("locked"),
        ));
        assert_eq!(contain_store(skipped, "test").unwrap(), None);
        assert_eq!(
            contain_store(Ok::<_, BtsError>(7), "test").unwrap(),
            Some(7)
        );
        assert!(contain_store(Err::<u8, _>(BtsError::ControlQueueFull), "test").is_err());
    }

    #[test]
    fn control_consumer_disconnection_is_clean_only_during_shutdown() {
        let config = config();
        let clock = SharedSlotClock::new(&SlotClock::new(
            config.radio.sample_rate_hz,
            config.samples_per_slot().unwrap(),
            SlotNumber::new(0).unwrap(),
            0,
        ));
        let mut worker = UplinkWorker::new(&config, clock, 0).unwrap();
        let (send, receive) = crossbeam_channel::bounded(1);
        drop(receive);
        let batch = || DecodedWindow {
            window: worker.control_window(Vec::new(), false),
            output: None,
            decode_us: 0,
        };
        let shutdown = AtomicBool::new(false);
        let mut batch = batch;
        assert!(submit_control_window(&send, batch(), &shutdown).is_err());
        shutdown.store(true, Ordering::Relaxed);
        assert!(matches!(
            submit_control_window(&send, batch(), &shutdown),
            Ok(Submitted::Accepted)
        ));
    }

    #[test]
    fn stalled_control_consumer_does_not_block_decoding_and_drops_undelivered_windows() {
        let config = config();
        let (mut radio, handle) = crate::radio::loopback(&config, 1).unwrap();
        let clock = SharedSlotClock::new(&SlotClock::new(
            config.radio.sample_rate_hz,
            config.samples_per_slot().unwrap(),
            SlotNumber::new(0).unwrap(),
            0,
        ));
        let mut worker = UplinkWorker::new(&config, clock, 0).unwrap();
        handle
            .input
            .send(sdr_hal::memory::IqBlock {
                samples: vec![
                    num_complex::Complex32::default();
                    (worker.window_samples() * 2)
                        .div_ceil(crate::rx_queue::READ_BLOCK_SAMPLES)
                        * crate::rx_queue::READ_BLOCK_SAMPLES
                ],
                time_ticks: Some(0),
                discontinuity: false,
            })
            .unwrap();
        drop(handle.input);
        let rx = radio.rx.take().unwrap();
        let (mut queued, writer) =
            crate::rx_queue::RxQueue::new(rx.as_ref(), worker.window_samples());
        let shutdown = AtomicBool::new(false);
        assert!(crate::rx_queue::drain(rx, writer, &shutdown).is_err());
        shutdown.store(false, Ordering::Relaxed);
        let (send, receive) = crossbeam_channel::bounded(1);
        let updates = crossbeam_queue::ArrayQueue::new(1);
        decode_windows(&mut queued, &mut worker, &send, &updates, false, &shutdown).unwrap();
        assert!(receive.try_recv().unwrap().output.is_some());
        assert!(receive.try_recv().is_err());
        assert_eq!(worker.totals().windows, 2);
    }

    #[test]
    fn blind_time_covers_gaps_and_dropped_windows_but_not_startup() {
        assert_eq!(blind_slots(0, 90_000, 15_000), 0);
        assert_eq!(blind_slots(90_000, 90_000, 15_000), 0);
        assert_eq!(blind_slots(90_000, 90_001, 15_000), 1);
        assert_eq!(blind_slots(90_000, 90_000 + 3 * 90_000, 15_000), 18);
        assert_eq!(blind_slots(90_000, 10_000, 15_000), 0);
    }

    #[test]
    fn dispatch_reception_keeps_the_grant_start_and_prunes_released_generations_after_the_window() {
        let mut control = ControlPlane::new(&config()).unwrap();
        let first = control.reserve_dispatch_for(1, 1, 12, 500).unwrap();
        let mut owners = Vec::new();
        update_dispatch_ownership(&mut owners, control.dispatch_reservations(), 60, 0);
        assert_eq!(owners.len(), 1);
        assert_eq!(owners[0].lease.first_slot, 12);
        control.release_dispatch(first);
        let next = control.reserve_dispatch_for(1, 2, 100, 500).unwrap();
        assert_eq!(first.channel, next.channel);
        update_dispatch_ownership(&mut owners, control.dispatch_reservations(), 100, 90);
        assert_eq!(owners.len(), 2);
        assert_eq!(owners[0].reservation, first);
        assert_eq!(owners[0].lease.end_slot, 100 + TRAFFIC_RELEASE_GUARD_SLOTS);
        assert_eq!(owners[1].reservation, next);
        assert_eq!(owners[1].lease.first_slot, 100);
        update_dispatch_ownership(&mut owners, control.dispatch_reservations(), 200, 100);
        assert_eq!(owners[0].lease.end_slot, 100 + TRAFFIC_RELEASE_GUARD_SLOTS);
        update_dispatch_ownership(
            &mut owners,
            control.dispatch_reservations(),
            200,
            (100 + TRAFFIC_RELEASE_GUARD_SLOTS) as i64,
        );
        assert_eq!(owners.len(), 1);
        assert_eq!(owners[0].reservation, next);
    }

    fn run_with_failing_section(section: &str) -> (BtsError, usize) {
        const SLOT_LIMIT: u64 = 400;
        let text = format!(
            "{}\n{section}",
            include_str!("../tests/data/bts.example.yaml")
        );
        let config = BtsConfig::parse(&text, std::path::Path::new("bts.example.yaml")).unwrap();
        let (radio, handle) = crate::radio::loopback(&config, 1).unwrap();
        let driver = thread::spawn(move || {
            let mut blocks = 0;
            while handle.output.recv().is_ok() {
                thread::sleep(Duration::from_millis(1));
                blocks += 1;
            }
            blocks
        });
        let options = RunOptions {
            slots: Some(SLOT_LIMIT),
            shutdown: Arc::new(AtomicBool::new(false)),
            sn0: SlotNumber::new(0).unwrap(),
            frame0: 0,
        };
        let error = run_with_radio(&config, options, radio).unwrap_err();
        let blocks = driver.join().unwrap();
        assert!(blocks < SLOT_LIMIT as usize, "transmitted {blocks} blocks");
        (error, blocks)
    }

    #[test]
    fn a_sip_failure_is_returned_before_transmit_starts() {
        let (error, blocks) = run_with_failing_section(
            "sip:\n  enabled: true\n  listen_addr: \"192.0.2.10:5060\"\n  \
             request_uri_template: \"sip:{called}@sip.example.com:5060\"\n  \
             from_domain: sip.example.com\n  rtp_listen_addr: \"192.0.2.10\"\n",
        );
        assert!(matches!(error, BtsError::Sip(_)), "{error}");
        assert_eq!(blocks, 0);
    }

    #[test]
    fn a_receive_setup_failure_stops_transmit() {
        let (error, _) =
            run_with_failing_section("calls:\n  unmatched_number_audio: /missing/audio.wav\n");
        assert!(matches!(error, BtsError::AudioWav { .. }), "{error}");
    }

    #[test]
    fn a_clipped_burst_is_reported_as_an_overloaded_receiver() {
        let sample = |level: f32| num_complex::Complex32::new(0.0, -level);
        let mut level = ReceiveLevel::default();
        level.observe(&[sample(0.9); 1000]);
        level.observe(&[sample(1.0); ReceiveLevel::MIN_CLIPPED_SAMPLES - 1]);
        assert!(!level.overloaded());
        level.observe(&[sample(1.0)]);
        assert!(level.overloaded());
        assert_eq!(level.peak, 1.0);
    }

    #[test]
    fn transmit_lookahead_is_bounded_in_device_time_and_late_samples_do_not_sleep() {
        assert_eq!(
            transmit_lookahead_wait(3_600, 1_000, 1_000).unwrap(),
            Duration::from_millis(2_570)
        );
        assert_eq!(
            transmit_lookahead_wait(1_100, 1_000, 1_000).unwrap(),
            Duration::from_millis(70)
        );
        assert_eq!(
            transmit_lookahead_wait(900, 1_000, 1_000).unwrap(),
            Duration::ZERO
        );
        assert_eq!(
            transmit_lookahead_wait(600_000_000, 100_000_000, 1_000_000_000).unwrap(),
            Duration::from_millis(470)
        );
        assert!(transmit_lookahead_wait(1, 0, 0).is_err());
    }

    #[test]
    fn network_and_local_uhd_use_the_device_clock_for_duplex_timing() {
        let config = config();
        for kind in ["uhd", "network"] {
            let (mut radio, _handle) = crate::radio::loopback(&config, 8).unwrap();
            radio.kind = kind;
            let before = radio.tx.get_hardware_time().unwrap();
            let epoch = transmit_epoch(&radio).unwrap().unwrap();
            let after = radio.tx.get_hardware_time().unwrap();
            let lead_ticks = radio.tick_rate * TX_START_LEAD_MS / MILLISECONDS_PER_SECOND;
            assert_eq!(epoch.tick_rate, radio.rx.as_ref().unwrap().tick_rate());
            assert!((before + lead_ticks..=after + lead_ticks).contains(&epoch.tx_ticks));
        }
    }

    #[test]
    fn every_transmitted_block_and_filter_tail_share_the_hardware_epoch() {
        let config = config();
        let (mut radio, handle) = crate::radio::loopback(&config, 8).unwrap();
        let mut clock = SlotClock::new(
            config.radio.sample_rate_hz,
            config.samples_per_slot().unwrap(),
            SlotNumber::new(0).unwrap(),
            0,
        );
        let epoch = HardwareEpoch {
            tx_ticks: radio.tx.get_hardware_time().unwrap() + radio.tick_rate,
            tick_rate: radio.tick_rate,
        };
        let shared = SharedSlotClock::with_epoch(&clock, Some(epoch));
        let options = RunOptions {
            slots: Some(2),
            shutdown: Arc::new(AtomicBool::new(false)),
            sn0: SlotNumber::new(0).unwrap(),
            frame0: 0,
        };
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        transmit_loop(
            &mut scheduler,
            radio.tx.as_mut(),
            &mut clock,
            &shared,
            &options,
            None,
        )
        .unwrap();
        let blocks = handle.output.try_iter().collect::<Vec<_>>();
        assert_eq!(blocks.len(), 3);
        let mut count = 0;
        for block in blocks {
            assert_eq!(
                block.time_ticks,
                epoch.ticks_at_sample(count, config.radio.sample_rate_hz)
            );
            count += block.samples.len() as u64;
        }
    }
    #[test]
    fn missed_startup_deadline_sends_neither_slots_nor_a_filter_tail() {
        let config = config();
        let (mut radio, handle) = crate::radio::loopback(&config, 8).unwrap();
        let mut clock = SlotClock::new(
            config.radio.sample_rate_hz,
            config.samples_per_slot().unwrap(),
            SlotNumber::new(0).unwrap(),
            0,
        );
        let shared = SharedSlotClock::with_epoch(
            &clock,
            Some(HardwareEpoch {
                tx_ticks: 0,
                tick_rate: radio.tick_rate,
            }),
        );
        let options = RunOptions {
            slots: Some(2),
            shutdown: Arc::new(AtomicBool::new(false)),
            sn0: SlotNumber::new(0).unwrap(),
            frame0: 0,
        };
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        assert!(
            transmit_loop(
                &mut scheduler,
                radio.tx.as_mut(),
                &mut clock,
                &shared,
                &options,
                None
            )
            .is_err()
        );
        assert!(handle.output.try_recv().is_err());
        assert_eq!(clock.slots_elapsed(), 0);
    }
}
