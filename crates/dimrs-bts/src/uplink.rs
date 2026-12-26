//! Uplink receive: streaming samples off the radio and decoding random access.
//!
//! The uplink consists of short sparse bursts rather than a continuous slot stream, so the burst
//! detector works over a window of samples rather than slot by slot. This module fills one
//! window from the radio's receive half, hands it to [`UplinkReceiver`], and reports the bursts.
//!
//! ## Where the slot numbers come from
//!
//! The uplink scrambler is seeded from the **downlink** slot number of the random-access slot, so
//! an uplink decode needs the downlink numbering. A base station knows it exactly from its own
//! transmit slot counter, which is why this uses [`FrameCounterSlots`] and not the
//! `DownlinkCompanionSlots` search that a pair of recordings needs: there is no window of candidate
//! slot numbers to try, only the one the clock says.
//!
//! Both halves of the radio come out of one [`sdr_hal::Radio::split`] and run at one sample rate,
//! so the receive sample index maps onto the transmit slot grid by a constant:
//! [`RadioHalves::timing_offset_samples`](crate::radio::RadioHalves::timing_offset_samples).

use std::sync::Arc;
use std::time::Duration;

use log::{debug, info, trace, warn};
use num_complex::Complex32;

use dimrs_coding::{ColorCode, SlotNumber};
use dimrs_l2::Channel;
use dimrs_rx::uplink_basic;
use dimrs_rx::{
    BasicSlotBurst, BasicSlotConfig, BasicSlotLattice, BasicSlotReceiver, FrameCounterSlots,
    SubSlotGrid, UplinkBurst, UplinkConfig, UplinkOutput, UplinkReceiver,
};
use sdr_hal::{RadioRx, ReadTimeout};

use crate::BtsError;
use crate::clock::SharedSlotClock;
use crate::config::{BtsConfig, SLOT_PERIOD_MS, SLOTS_PER_SECOND_NUMERATOR};

/// Samples read from the radio per `rx_read`. One 15 ms slot at 1 MS/s.
const READ_BLOCK_SAMPLES: usize = 15_000;
const LIVE_RACH_LIST_LANES: usize = 16;
const READ_TIMEOUT: ReadTimeout = ReadTimeout::For(Duration::from_millis(100));
/// Median codeword error above which an assigned channel's payload is not a rate-1/2 codeword.
/// Uncoded data and a mis-ordered symbol map both sit near 0.33.
const CODEWORD_ERROR_WARN: f32 = 0.25;
/// The burst detector takes its noise floor from the median block power, so most of a window must
/// be received samples.
const MAX_FILL_DIVISOR: usize = 3;
const CODEWORD_WARN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UplinkTotals {
    pub windows: u64,
    pub samples: u64,
    pub power_regions: u64,
    pub bursts: u64,
    pub crc_valid: u64,
    pub channel_requests: u64,
    pub unplaced_bursts: u64,
    /// Basic-slot lattice points visited on assigned channels, and bursts found at them.
    pub basic_slot_points: u64,
    pub basic_slots: u64,
    pub basic_slot_dcch: u64,
    pub basic_slot_reused: u64,
}

impl std::fmt::Display for UplinkTotals {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "windows={} samples={} power_regions={} bursts={} crc19_valid={} \
             channel_requests={} unplaced={} basic_slots={}/{} basic_dcch={} basic_reused={}",
            self.windows,
            self.samples,
            self.power_regions,
            self.bursts,
            self.crc_valid,
            self.channel_requests,
            self.unplaced_bursts,
            self.basic_slots,
            self.basic_slot_points,
            self.basic_slot_dcch,
            self.basic_slot_reused
        )
    }
}

/// Endpoints are elapsed TX slots with an exclusive end, independent of wrapped SN.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TrafficLease {
    pub channel: Channel,
    pub first_slot: u64,
    pub end_slot: u64,
    pub tcch_from_slot: Option<u64>,
}

impl TrafficLease {
    pub(crate) fn owns_tcch(&self, elapsed: u64, sn: SlotNumber) -> bool {
        self.first_slot <= elapsed
            && elapsed < self.end_slot
            && self.channel.contains(sn)
            && self.tcch_from_slot.is_some_and(|start| elapsed >= start)
    }

    pub(crate) fn owns_traffic(&self, elapsed: u64, sn: SlotNumber) -> bool {
        self.first_slot <= elapsed
            && elapsed < self.end_slot
            && self.channel.contains(sn)
            && !self.tcch_from_slot.is_some_and(|start| elapsed >= start)
    }
}

struct TrafficSlots<'a> {
    source: FrameCounterSlots,
    leases: &'a [TrafficLease],
    elapsed_slot_zero: i64,
    color_code: ColorCode,
}

impl dimrs_rx::uplink::UplinkSlotSource for TrafficSlots<'_> {
    fn grid(&self) -> Option<SubSlotGrid> {
        Some(self.source.grid)
    }
    fn locate(&self, time_s: f64) -> Option<dimrs_rx::uplink::SubSlotPosition> {
        self.source.locate(time_s)
    }
    fn traffic_color_code_at(&self, time_s: f64) -> Option<ColorCode> {
        let grid = self.source.grid;
        let offset = grid.basic_slot_index(time_s)?;
        let elapsed = self.elapsed_slot_zero.checked_add(offset)?;
        let elapsed = u64::try_from(elapsed).ok()?;
        let sn = (i64::from(grid.sn0.get()) + offset).rem_euclid(i64::from(SlotNumber::COUNT));
        let sn = SlotNumber::new(sn as u32).expect("slot number reduced modulo count");
        self.leases
            .iter()
            .any(|lease| lease.owns_traffic(elapsed, sn))
            .then_some(self.color_code)
    }
}

pub(crate) struct ControlWindow {
    samples: Vec<Complex32>,
    source: FrameCounterSlots,
    start_sample: u64,
    elapsed_slot_zero: i64,
    history_start_slot: i64,
    totals: UplinkTotals,
    discontinuity: Option<u64>,
    end_sample: u64,
    channels: Vec<(Channel, Vec<BasicSlotBurst>)>,
}

impl ControlWindow {
    pub(crate) fn window(&self) -> &[Complex32] {
        &self.samples
    }
    pub(crate) fn slot_source(&self) -> FrameCounterSlots {
        self.source
    }
    pub(crate) fn window_start_sample(&self) -> u64 {
        self.start_sample
    }
    pub(crate) fn end_sample(&self) -> u64 {
        self.end_sample
    }
    pub(crate) fn mark_discontinuity(&mut self) {
        self.discontinuity.get_or_insert(self.start_sample);
    }
    pub(crate) fn traffic_history_start_slot(&self) -> i64 {
        self.history_start_slot
    }
    pub(crate) fn totals(&self) -> UplinkTotals {
        self.totals
    }
    pub(crate) fn take_discontinuity(&mut self) -> Option<u64> {
        self.discontinuity.take()
    }
    pub(crate) fn basic_slot_number(&self, time_s: f64) -> SlotNumber {
        let grid = self.source.grid;
        let offset = ((time_s - grid.phase_slots * grid.slot_period_s - grid.slot_reference_s)
            / grid.slot_period_s)
            .round() as i64;
        let number = (i64::from(grid.sn0.get()) + offset).rem_euclid(i64::from(SlotNumber::COUNT));
        SlotNumber::new(number as u32).expect("slot number reduced modulo the slot count")
    }
    pub(crate) fn elapsed_basic_slot(&self, time_s: f64) -> Option<u64> {
        let offset = self.source.grid.basic_slot_index(time_s)?;
        u64::try_from(self.elapsed_slot_zero.checked_add(offset)?).ok()
    }
    pub(crate) fn read_channels(
        &self,
        channels: &[Channel],
    ) -> Vec<(Channel, Vec<BasicSlotBurst>)> {
        self.channels
            .iter()
            .filter(|(channel, _)| channels.contains(channel))
            .cloned()
            .collect()
    }
}

#[derive(Clone, Copy)]
struct Received {
    start_sample: u64,
    from: usize,
    to: usize,
}

pub struct UplinkWorker {
    receiver: UplinkReceiver,
    /// Reads the 53-symbol basic slots of an assigned channel, where the random-access receiver
    /// only reads 20-symbol sub-slots.
    basic: BasicSlotReceiver,
    clock: Arc<SharedSlotClock>,
    window: Vec<Complex32>,
    block: Vec<Complex32>,
    basic_tail: Vec<Complex32>,
    window_samples: usize,
    timing_offset_samples: i64,
    phase_tolerance_slots: f64,
    auto_calibrate: bool,
    cal_adjust_samples: i64,
    cal_residuals: Vec<f64>,
    cal_done: bool,
    /// Receive-stream sample index of the current window's first sample.
    window_start_sample: u64,
    stream_origin_ticks: Option<u64>,
    discontinuity: bool,
    timestamp_gap_pending: bool,
    carried: Option<Received>,
    filled_samples: usize,
    print_decoded: bool,
    color_code: ColorCode,
    traffic_channels: Vec<Channel>,
    codeword_warned: std::collections::BTreeMap<(u8, u8), std::time::Instant>,
    totals: UplinkTotals,
}

impl UplinkWorker {
    pub fn new(
        config: &BtsConfig,
        clock: Arc<SharedSlotClock>,
        timing_offset_samples: i64,
    ) -> Result<Self, BtsError> {
        let window_samples = config.uplink_window_samples();
        let basic = BasicSlotReceiver::new(
            BasicSlotConfig {
                min_sync_score: config.uplink.basic_min_sync_score,
                ..BasicSlotConfig::default()
            },
            config.radio.sample_rate_hz,
        )?;
        Ok(Self {
            receiver: UplinkReceiver::new(UplinkConfig {
                classify_basic_slots_first: true,
                rach_list_lanes: LIVE_RACH_LIST_LANES,
                ..UplinkConfig::default()
            }),
            basic,
            clock,
            window: Vec::with_capacity(window_samples),
            basic_tail: Vec::new(),
            block: vec![Complex32::new(0.0, 0.0); READ_BLOCK_SAMPLES],
            window_samples,
            timing_offset_samples,
            phase_tolerance_slots: config.uplink.phase_tolerance_slots,
            auto_calibrate: config.uplink.auto_calibrate,
            cal_adjust_samples: 0,
            cal_residuals: Vec::new(),
            cal_done: false,
            window_start_sample: 0,
            stream_origin_ticks: None,
            discontinuity: false,
            timestamp_gap_pending: false,
            carried: None,
            filled_samples: 0,
            print_decoded: config.log.decoded_slots,
            color_code: config.color_code()?,
            traffic_channels: Vec::new(),
            codeword_warned: std::collections::BTreeMap::new(),
            totals: UplinkTotals::default(),
        })
    }

    pub fn totals(&self) -> UplinkTotals {
        self.totals
    }

    /// The control side's view of this window. Samples are copied only for capture recording.
    pub(crate) fn control_window(
        &mut self,
        channels: Vec<(Channel, Vec<BasicSlotBurst>)>,
        include_samples: bool,
    ) -> ControlWindow {
        ControlWindow {
            samples: if include_samples {
                self.window.clone()
            } else {
                Vec::new()
            },
            source: self.slot_source(),
            start_sample: self.window_start_sample,
            elapsed_slot_zero: self.elapsed_slot_zero(),
            history_start_slot: self.traffic_history_start_slot(),
            totals: self.totals,
            discontinuity: self.take_discontinuity(),
            end_sample: self.window_start_sample + self.window.len() as u64,
            channels,
        }
    }

    pub(crate) fn basic_slot_number(&self, time_s: f64) -> SlotNumber {
        let grid = self.slot_source().grid;
        let offset = ((time_s - grid.phase_slots * grid.slot_period_s - grid.slot_reference_s)
            / grid.slot_period_s)
            .round() as i64;
        let number = (i64::from(grid.sn0.get()) + offset).rem_euclid(i64::from(SlotNumber::COUNT));
        SlotNumber::new(number as u32).expect("slot number reduced modulo the slot count")
    }

    pub fn window_samples(&self) -> usize {
        self.window_samples
    }

    pub fn window(&self) -> &[Complex32] {
        &self.window
    }

    pub fn fill_window(&mut self, rx: &mut dyn RadioRx) -> Result<bool, BtsError> {
        self.fill_window_with_poll(rx, || Ok(()))
    }

    pub(crate) fn fill_window_with_poll(
        &mut self,
        rx: &mut dyn RadioRx,
        mut poll: impl FnMut() -> Result<(), BtsError>,
    ) -> Result<bool, BtsError> {
        while self.window.len() < self.window_samples {
            poll()?;
            let received = match self.carried.take() {
                Some(received) => received,
                None => {
                    let want = (self.window_samples - self.window.len()).min(self.block.len());
                    let read = match rx.read(&mut self.block[..want], READ_TIMEOUT) {
                        Ok(read) => read,
                        Err(error) if error.kind() == sdr_hal::error::ErrorKind::Timeout => {
                            return Ok(false);
                        }
                        Err(error) => return Err(BtsError::radio(error)),
                    };
                    if read.overflow {
                        self.timestamp_gap_pending = true;
                    }
                    if read.samples_read == 0 {
                        return Ok(false);
                    }
                    let Some(received) = self.locate(&read, rx.tick_rate())? else {
                        continue;
                    };
                    received
                }
            };
            self.align(received.start_sample);
            let count = (received.to - received.from).min(self.window_samples - self.window.len());
            let end = received.from + count;
            self.window
                .extend_from_slice(&self.block[received.from..end]);
            if end < received.to {
                self.carried = Some(Received {
                    start_sample: received.start_sample + count as u64,
                    from: end,
                    to: received.to,
                });
            }
        }
        Ok(true)
    }

    fn locate(
        &mut self,
        read: &sdr_hal::RxReadResult,
        tick_rate: u64,
    ) -> Result<Option<Received>, BtsError> {
        let expected = self.window_start_sample + self.window.len() as u64;
        let gap_pending = std::mem::take(&mut self.timestamp_gap_pending);
        if let Some(epoch) = self.clock.hardware_epoch() {
            if tick_rate != epoch.tick_rate {
                return Err(BtsError::radio(
                    "RX and TX timestamp clock rates differ".into(),
                ));
            }
            let index = epoch
                .sample_index(read.time_ticks, self.clock.sample_rate_hz())
                .ok_or_else(|| BtsError::radio("RX timestamp exceeds sample-index range".into()))?;
            if self.stream_origin_ticks.is_none() {
                self.stream_origin_ticks = Some(read.time_ticks);
                info!(
                    "RX timing anchor: first_rx_ticks={} tx_epoch_ticks={} sample_index={index}",
                    read.time_ticks, epoch.tx_ticks
                );
            }
            if index < 0 && index.unsigned_abs() >= read.samples_read as u64 {
                return Ok(None);
            }
            return Ok(Some(Received {
                start_sample: index.max(0) as u64,
                from: if index < 0 {
                    index.unsigned_abs() as usize
                } else {
                    0
                },
                to: read.samples_read,
            }));
        }
        let origin = *self.stream_origin_ticks.get_or_insert(read.time_ticks);
        let start_sample = if gap_pending {
            if tick_rate == 0 || read.time_ticks < origin {
                return Err(BtsError::radio(sdr_hal::error::Error::invalid_setting(
                    "RX timestamp clock is zero or moved backwards",
                )));
            }
            let elapsed_ticks = u128::from(read.time_ticks - origin);
            u64::try_from(
                (elapsed_ticks * u128::from(self.clock.sample_rate_hz())
                    + u128::from(tick_rate / 2))
                    / u128::from(tick_rate),
            )
            .map_err(|error| BtsError::radio(error.to_string().into()))?
        } else {
            expected
        };
        Ok(Some(Received {
            start_sample,
            from: 0,
            to: read.samples_read,
        }))
    }

    fn align(&mut self, start_sample: u64) {
        const TIMESTAMP_ROUNDING_SAMPLES: u64 = 1;
        let expected = self.window_start_sample + self.window.len() as u64;
        if expected == 0 {
            self.window_start_sample = start_sample;
            return;
        }
        if start_sample.abs_diff(expected) <= TIMESTAMP_ROUNDING_SAMPLES {
            if self.window.is_empty() {
                self.window_start_sample = start_sample;
            }
            return;
        }
        let room = self.window_samples - self.window.len();
        let missing = start_sample
            .checked_sub(expected)
            .map(|missing| usize::try_from(missing).unwrap_or(usize::MAX));
        if let Some(missing) = missing
            && self.filled_samples + missing.min(room) <= self.window_samples / MAX_FILL_DIVISOR
        {
            let fill = missing.min(room);
            warn!(
                "RX gap: expected_sample={expected} actual_sample={start_sample} filled_samples={fill}"
            );
            self.window
                .resize(self.window.len() + fill, Complex32::default());
            self.filled_samples += fill;
            return;
        }
        warn!(
            "RX timestamp discontinuity: expected_sample={expected} actual_sample={start_sample} discarded_samples={}",
            self.window.len()
        );
        self.window.clear();
        self.basic_tail.clear();
        self.filled_samples = 0;
        self.window_start_sample = start_sample;
        self.discontinuity = true;
    }

    pub(crate) fn take_discontinuity(&mut self) -> Option<u64> {
        std::mem::take(&mut self.discontinuity).then_some(self.window_start_sample)
    }

    /// The exact sub-slot grid of the current window, from the transmit slot counter.
    pub fn slot_source(&self) -> FrameCounterSlots {
        let samples_per_slot = i64::from(self.clock.samples_per_slot());
        let sample_rate_hz = f64::from(self.clock.sample_rate_hz());
        let transmit_index =
            self.window_start_sample as i64 + self.timing_offset_samples + self.cal_adjust_samples;
        let slots = transmit_index.div_euclid(samples_per_slot);
        let within_slot = transmit_index.rem_euclid(samples_per_slot);
        let period = i64::from(SlotNumber::COUNT);
        FrameCounterSlots {
            grid: SubSlotGrid {
                // The slot boundary sits this far before the window's first sample.
                slot_reference_s: -(within_slot as f64) / sample_rate_hz,
                slot_period_s: SLOT_PERIOD_MS as f64 / SLOTS_PER_SECOND_NUMERATOR as f64,
                sn0: self.clock.slot_number_at(slots.rem_euclid(period) as u64),
                phase_slots: crate::protocol::SUB_SLOT_PHASE_SLOTS,
                tolerance_slots: self.phase_tolerance_slots,
            },
        }
    }

    /// Decodes the filled window. The window stays in place so a caller can hand the same
    /// samples to the capture recorder.
    pub fn decode(&mut self) -> Result<UplinkOutput, BtsError> {
        self.decode_traffic(&[])
    }

    pub(crate) fn decode_traffic(
        &mut self,
        channels: &[Channel],
    ) -> Result<UplinkOutput, BtsError> {
        let leases: Vec<_> = channels
            .iter()
            .map(|&channel| TrafficLease {
                channel,
                tcch_from_slot: None,
                first_slot: 0,
                end_slot: u64::MAX,
            })
            .collect();
        self.decode_traffic_leases(&leases)
    }

    /// Earlier leases cannot overlap this window, including its deferred uplink bursts.
    pub(crate) fn traffic_history_start_slot(&self) -> i64 {
        let grid = self.slot_source().grid;
        let earliest = ((-uplink_basic::BURST_DURATION_S
            - dimrs_rx::uplink::BASIC_RACH_MATCH_TOLERANCE_S
            - grid.slot_reference_s)
            / grid.slot_period_s
            - grid.phase_slots)
            .ceil() as i64;
        self.elapsed_slot_zero() + earliest
    }

    fn elapsed_slot_zero(&self) -> i64 {
        (self.window_start_sample as i64 + self.timing_offset_samples)
            .div_euclid(i64::from(self.clock.samples_per_slot()))
    }

    pub(crate) fn decode_traffic_leases(
        &mut self,
        leases: &[TrafficLease],
    ) -> Result<UplinkOutput, BtsError> {
        self.traffic_channels.clear();
        self.traffic_channels
            .extend(leases.iter().map(|lease| lease.channel));
        let slots = TrafficSlots {
            source: self.slot_source(),
            leases,
            elapsed_slot_zero: self.elapsed_slot_zero(),
            color_code: self.color_code,
        };
        let output = self
            .receiver
            .run(&self.window, self.clock.sample_rate_hz(), &slots)?;
        self.totals.windows += 1;
        self.totals.samples += self.window.len() as u64;
        self.totals.power_regions += output.summary.power_regions as u64;
        self.totals.bursts += output.summary.bursts as u64;
        self.totals.crc_valid += output.summary.crc_valid as u64;
        self.totals.channel_requests += output.summary.channel_requests as u64;
        self.totals.unplaced_bursts += output.summary.unplaced_bursts as u64;
        trace!(
            "uplink window start_sample={} sn0={} {}",
            self.window_start_sample, slots.source.grid.sn0, output.summary
        );
        if output.summary.bursts > 0 {
            info!(
                "uplink window sn0={} {}",
                slots.source.grid.sn0, output.summary
            );
        }
        if self.print_decoded {
            for burst in &output.bursts {
                self.print(burst);
            }
        }
        self.auto_calibrate(&slots.source.grid, &output);
        Ok(output)
    }

    /// Shifts the slot grid once per run onto the measured random-access burst phase, so
    /// reserved-access basic slots line up without manual per-launch timing calibration.
    fn auto_calibrate(&mut self, grid: &SubSlotGrid, output: &UplinkOutput) {
        const MIN_BURSTS: usize = 6;
        const MAX_RESIDUAL_SLOTS: f64 = 0.45;
        if !self.auto_calibrate || self.cal_done {
            return;
        }
        // Use every CRC-valid random-access burst, placed or not: an unplaced burst still has a
        // measurable residual, so calibration can bootstrap even when the initial grid is beyond
        // the placement tolerance.
        for burst in &output.bursts {
            if !burst.crc_valid {
                continue;
            }
            let d = (burst.time_s - grid.slot_reference_s) / grid.slot_period_s - grid.phase_slots;
            self.cal_residuals.push(d - (2.0 * d).round() / 2.0);
        }
        if self.cal_residuals.len() < MIN_BURSTS {
            return;
        }
        self.cal_residuals.sort_by(f64::total_cmp);
        let median = self.cal_residuals[self.cal_residuals.len() / 2];
        self.cal_done = true;
        if median.abs() > MAX_RESIDUAL_SLOTS {
            log::warn!("uplink auto-calibration skipped: residual {median:.5} slots out of range");
            return;
        }
        let samples_per_slot = f64::from(self.clock.samples_per_slot());
        self.cal_adjust_samples = -(median * samples_per_slot).round() as i64;
        log::info!(
            "uplink auto-calibrated: residual={median:.5} slots adjust={} samples effective_timing_offset={}",
            self.cal_adjust_samples,
            self.timing_offset_samples + self.cal_adjust_samples
        );
    }

    pub fn channel_lattice(&self, channel: Channel) -> Option<BasicSlotLattice> {
        let grid = self.slot_source().grid;
        let interleave = i64::from(channel.interleave);
        if interleave == 0 {
            return None;
        }
        let first_slot =
            (-grid.slot_reference_s / grid.slot_period_s - grid.phase_slots).ceil() as i64;
        for slots in first_slot..first_slot + interleave {
            let sn = (i64::from(grid.sn0.get()) + slots).rem_euclid(i64::from(SlotNumber::COUNT));
            if sn % interleave == i64::from(channel.offset) {
                return Some(BasicSlotLattice {
                    period_s: interleave as f64 * grid.slot_period_s,
                    origin_s: grid.slot_reference_s
                        + (slots as f64 + grid.phase_slots) * grid.slot_period_s,
                });
            }
        }
        None
    }

    /// `scan` must come from this worker’s current window.
    pub fn read_channels(
        &mut self,
        channels: &[Channel],
        scan: Option<&uplink_basic::BasicSlotScan>,
    ) -> Result<Vec<(Channel, Vec<BasicSlotBurst>)>, BtsError> {
        let mut out = Vec::new();
        for &channel in channels {
            let Some(lattice) = self.channel_lattice(channel) else {
                continue;
            };
            let sn = self.slot_source().grid.sn0;
            let duration_s = self.window.len() as f64 / f64::from(self.clock.sample_rate_hz());
            let points = lattice.points_within(duration_s);
            let mut bursts = Vec::new();
            let prior_s = lattice.origin_s - lattice.period_s;
            let tail_s = self.basic_tail.len() as f64 / f64::from(self.clock.sample_rate_hz());
            let deferred = prior_s < 0.0
                && prior_s + tail_s >= 0.0
                && (BasicSlotLattice {
                    origin_s: prior_s,
                    period_s: lattice.period_s,
                })
                .points_within(0.0)
                    == 0;
            if deferred {
                let mut joined = Vec::with_capacity(self.basic_tail.len() + self.window.len());
                joined.extend_from_slice(&self.basic_tail);
                joined.extend_from_slice(&self.window);
                let sn = self.basic_slot_number(prior_s);
                if let Some(mut burst) =
                    self.basic.read_at(&joined, prior_s + tail_s, 0, Some(sn))?
                {
                    burst.time_s = prior_s;
                    bursts.push(burst);
                }
            }
            for index in 0..points {
                let time_s = lattice.instant(index);
                let sn = self.basic_slot_number(time_s);
                let grid = self.slot_source().grid;
                let grid_index = ((time_s - grid.slot_reference_s) / grid.slot_period_s
                    - grid.phase_slots)
                    .round();
                let cached = scan.and_then(|scan| {
                    if grid_index < 0.0 || grid_index > f64::from(u16::MAX) {
                        return None;
                    }
                    let slot = grid_index as u16;
                    let tolerance_s = 0.5 / f64::from(self.clock.sample_rate_hz());
                    if (grid.instant(slot, 0) - time_s).abs() > tolerance_s
                        || !scan.probes.iter().any(|probe| probe.slots == slot)
                    {
                        return None;
                    }
                    Some(
                        scan.bursts
                            .iter()
                            .find(|burst| burst.index == usize::from(slot))
                            .cloned(),
                    )
                });
                self.totals.basic_slot_reused += u64::from(cached.is_some());
                let burst = match cached {
                    Some(mut burst) => {
                        if let Some(burst) = &mut burst {
                            burst.index = index;
                        }
                        burst
                    }
                    None => self.basic.read_at(&self.window, time_s, index, Some(sn))?,
                };
                if let Some(burst) = burst {
                    bursts.push(burst);
                }
            }
            self.totals.basic_slot_points += points as u64 + u64::from(deferred);
            self.totals.basic_slots += bursts.len() as u64;
            self.totals.basic_slot_dcch +=
                bursts.iter().filter(|b| b.dcch.is_some()).count() as u64;
            let summary = uplink_basic::summarize(points, &bursts);
            if bursts.is_empty() {
                debug!(
                    "channel ({}, {}) quiet: {points} lattice points, nothing reached the sync threshold",
                    channel.interleave, channel.offset
                );
            } else {
                debug!(
                    "channel ({}, {}) sn0={sn} {summary}",
                    channel.interleave, channel.offset
                );
                for burst in &bursts {
                    debug!(
                        "  basic slot {} t={:.4}s sync={:.3} cfo={:+.0}Hz evm={:.1}% cc={:?} steal={:?} legal_steal={} codeword_err=dcch:{:.3}/voice:{:.3} {}",
                        burst.index,
                        burst.time_s,
                        burst.sync_score,
                        burst.carrier_offset_hz,
                        burst.data_evm * 100.0,
                        burst.color_code.map(|c| c.get()),
                        burst.steal_code.map(|r| (r * 100.0).round() / 100.0),
                        burst.steal_code_is_legal(),
                        burst.codeword_error.dcch,
                        burst.codeword_error.tch_voice,
                        match (burst.crc_valid, burst.frame.as_ref()) {
                            (true, Some(frame)) => format!(
                                "crc29 ok sapi={} control=${:02X} more={} len={}",
                                frame.sapi,
                                frame.control_octet(),
                                frame.more,
                                frame.length
                            ),
                            (true, None) => "crc29 ok, no slot number to descramble".to_string(),
                            (false, _) if self.traffic_channels.contains(&channel) =>
                                "traffic payload, awaiting ACCH reassembly".to_string(),
                            (false, _) => "crc29 failed".to_string(),
                        }
                    );
                }
                if !self.traffic_channels.contains(&channel)
                    && summary.median_codeword_error.dcch > CODEWORD_ERROR_WARN
                    && self
                        .codeword_warned
                        .get(&(channel.interleave, channel.offset))
                        .is_none_or(|at| at.elapsed() >= CODEWORD_WARN_INTERVAL)
                {
                    self.codeword_warned.insert(
                        (channel.interleave, channel.offset),
                        std::time::Instant::now(),
                    );
                    warn!(
                        "channel ({}, {}) has bursts that are not a rate-1/2 codeword in any tested order (codeword error {:.3}). They are not signaling bursts",
                        channel.interleave, channel.offset, summary.median_codeword_error.dcch
                    );
                }
            }
            out.push((channel, bursts));
        }
        Ok(out)
    }

    pub fn advance(&mut self) {
        const BASIC_OVERLAP_MS: u32 = 20;
        let keep = (self.clock.sample_rate_hz() * BASIC_OVERLAP_MS
            / SLOTS_PER_SECOND_NUMERATOR as u32) as usize;
        self.basic_tail.clear();
        self.basic_tail
            .extend_from_slice(&self.window[self.window.len().saturating_sub(keep)..]);
        self.window_start_sample += self.window.len() as u64;
        self.window.clear();
        self.filled_samples = 0;
    }

    fn print(&self, burst: &UplinkBurst) {
        let sn = burst
            .slot_number
            .map(|sn| sn.to_string())
            .unwrap_or_else(|| "?".to_string());
        let sub_slot = burst
            .position
            .map(|p| p.sub_slot.to_string())
            .unwrap_or_else(|| "?".to_string());
        match &burst.message {
            Some(message) => debug!(
                "uplink burst t={:.6}s sn={sn} sub_slot={sub_slot} score={:.3} \
                 cfo={:.0}Hz cc={}/{} evm={:.3} crc19={} message={message:?}",
                burst.time_s,
                burst.sync_score,
                burst.carrier_offset_hz,
                burst.color_code[0],
                burst.color_code[1],
                burst.data_evm,
                burst.crc_valid
            ),
            None => debug!(
                "uplink burst t={:.6}s sn={sn} sub_slot={sub_slot} score={:.3} \
                 cfo={:.0}Hz cc={}/{} evm={:.3} crc19={} undecoded",
                burst.time_s,
                burst.sync_score,
                burst.carrier_offset_hz,
                burst.color_code[0],
                burst.color_code[1],
                burst.data_evm,
                burst.crc_valid
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::clock::SlotClock;

    use super::*;

    const EXAMPLE: &str = include_str!("../tests/data/bts.example.yaml");

    fn config() -> BtsConfig {
        BtsConfig::parse(EXAMPLE, Path::new("bts.example.yaml")).expect("valid configuration")
    }

    fn worker(config: &BtsConfig) -> UplinkWorker {
        let clock = SlotClock::new(
            config.radio.sample_rate_hz,
            config.samples_per_slot().unwrap(),
            SlotNumber::new(1000).unwrap(),
            0,
        );
        UplinkWorker::new(config, SharedSlotClock::new(&clock), 0).expect("builds a worker")
    }

    /// A receive half that hands out a fixed number of zero samples and then ends the stream,
    /// which is how a file-backed radio behaves.
    struct FiniteRx {
        remaining: usize,
        ticks: u64,
        overflow: bool,
    }

    impl RadioRx for FiniteRx {
        fn rx_sample_rate_hz(&self) -> f64 {
            1_000_000.0
        }

        fn tick_rate(&self) -> u64 {
            1_000_000
        }

        fn get_hardware_time(&self) -> Result<u64, sdr_hal::error::Error> {
            Ok(self.ticks)
        }

        fn rx_read(
            &mut self,
            buf: &mut [Complex32],
            _timeout_us: i64,
        ) -> Result<sdr_hal::RxReadResult, sdr_hal::error::Error> {
            let samples_read = buf.len().min(self.remaining);
            buf[..samples_read].fill(Complex32::new(0.0, 0.0));
            self.remaining -= samples_read;
            let time_ticks = self.ticks;
            self.ticks += samples_read as u64;
            Ok(sdr_hal::RxReadResult {
                samples_read,
                time_ticks,
                overflow: std::mem::take(&mut self.overflow),
            })
        }

        fn rx_activate(&mut self, _time_ticks: Option<u64>) -> Result<(), sdr_hal::error::Error> {
            Ok(())
        }

        fn stop(&mut self) -> Result<(), sdr_hal::error::Error> {
            Ok(())
        }
    }

    #[test]
    fn the_window_is_one_configured_period_of_samples() {
        let config = config();
        let worker = worker(&config);
        assert_eq!(worker.window_samples(), 90_000);
    }

    #[test]
    fn audio_polling_continues_between_reads_before_a_receive_window_is_full() {
        let config = config();
        let mut worker = worker(&config);
        let mut rx = FiniteRx {
            remaining: worker.window_samples(),
            ticks: 0,
            overflow: false,
        };
        let expected_polls = worker.window_samples().div_ceil(worker.block.len());
        let mut polls = 0;
        assert!(
            worker
                .fill_window_with_poll(&mut rx, || {
                    polls += 1;
                    Ok(())
                })
                .unwrap()
        );
        assert_eq!(polls, expected_polls);
        assert!(polls > 1);
        assert_eq!(rx.remaining, 0);
        worker.advance();
        rx.remaining = worker.window_samples();
        assert!(
            worker
                .fill_window_with_poll(&mut rx, || {
                    Err(BtsError::radio("audio polling failed".into()))
                })
                .is_err()
        );
        assert_eq!(rx.remaining, worker.window_samples());
    }

    #[test]
    fn a_timeout_preserves_the_partial_window_and_the_next_read_completes_it() {
        let config = config();
        let mut worker = worker(&config);
        let mut rx = FiniteRx {
            remaining: 30_000,
            ticks: 0,
            overflow: false,
        };
        assert!(!worker.fill_window(&mut rx).unwrap());
        rx.remaining = 60_000;
        assert!(worker.fill_window(&mut rx).unwrap());
        assert_eq!(worker.window().len(), 90_000);
        assert!(worker.take_discontinuity().is_none());
    }

    #[test]
    fn resumed_samples_after_overflow_start_a_new_window_at_their_timestamp() {
        let config = config();
        let mut worker = worker(&config);
        let mut rx = FiniteRx {
            remaining: 30_000,
            ticks: 0,
            overflow: false,
        };
        assert!(!worker.fill_window(&mut rx).unwrap());
        rx.overflow = true;
        assert!(!worker.fill_window(&mut rx).unwrap());
        assert_eq!(worker.window().len(), 30_000);
        rx.ticks = 450_000;
        rx.remaining = 90_000;
        assert!(worker.fill_window(&mut rx).unwrap());
        assert_eq!(worker.window().len(), 90_000);
        assert_eq!(worker.window_start_sample, 450_000);
        assert_eq!(worker.take_discontinuity(), Some(450_000));
        assert_eq!(
            worker.slot_source().grid.sn0,
            SlotNumber::new(1030).unwrap()
        );
    }

    #[test]
    fn an_empty_read_returns_with_the_partial_window_intact() {
        let config = config();
        let mut worker = worker(&config);
        let mut rx = FiniteRx {
            remaining: 30_000,
            ticks: 0,
            overflow: false,
        };
        assert!(!worker.fill_window(&mut rx).unwrap());
        assert_eq!(worker.window().len(), 30_000);
    }

    #[test]
    fn filling_a_whole_window_succeeds_and_advancing_moves_the_stream_position() {
        let config = config();
        let mut worker = worker(&config);
        let mut rx = FiniteRx {
            remaining: 1_000_000,
            ticks: 0,
            overflow: false,
        };
        assert!(worker.fill_window(&mut rx).unwrap());
        assert_eq!(worker.window().len(), 90_000);
        assert_eq!(
            worker.slot_source().grid.sn0,
            SlotNumber::new(1000).unwrap()
        );
        worker.advance();
        assert!(worker.window().is_empty());
        assert_eq!(
            worker.slot_source().grid.sn0,
            SlotNumber::new(1006).unwrap()
        );
    }

    #[test]
    fn the_grid_places_the_slot_boundary_before_a_window_starting_mid_slot() {
        let config = config();
        let mut worker = worker(&config);
        // Half a slot into the stream.
        worker.window_start_sample = 7_500;
        let grid = worker.slot_source().grid;
        assert_eq!(grid.sn0, SlotNumber::new(1000).unwrap());
        assert!((grid.slot_reference_s - -0.0075).abs() < 1e-12);
        assert_eq!(grid.slot_period_s, 0.015);
        assert_eq!(grid.phase_slots, 1.3783);
        assert_eq!(grid.tolerance_slots, 0.04);
    }

    #[test]
    fn the_timing_offset_shifts_the_grid_onto_the_transmit_slot_numbering() {
        let mut worker = worker(&config());
        // Three slots of offset.
        worker.timing_offset_samples = 45_000;
        assert_eq!(
            worker.slot_source().grid.sn0,
            SlotNumber::new(1003).unwrap()
        );
    }

    #[test]
    fn a_channel_lattice_steps_by_the_interleave_and_lands_on_that_channels_slots() {
        let config = config();
        let worker = worker(&config);
        let grid = worker.slot_source().grid;
        for interleave in [2u8, 3, 4, 6, 8, 12] {
            for offset in 0..interleave {
                let channel = Channel { interleave, offset };
                let lattice = worker
                    .channel_lattice(channel)
                    .expect("every channel has a lattice point in a 300 ms window");
                assert!(
                    (lattice.period_s - f64::from(interleave) * grid.slot_period_s).abs() < 1e-12,
                    "{channel:?} {lattice:?}"
                );
                assert!(lattice.origin_s >= 0.0 && lattice.origin_s < lattice.period_s);
                for i in 0..3 {
                    let since_reference = lattice.instant(i)
                        - grid.phase_slots * grid.slot_period_s
                        - grid.slot_reference_s;
                    let slots = since_reference / grid.slot_period_s;
                    assert!(
                        (slots - slots.round()).abs() < 1e-9,
                        "{channel:?} instant {i} is not on a slot boundary"
                    );
                    let sn = SlotNumber::new(
                        (i64::from(grid.sn0.get()) + slots.round() as i64)
                            .rem_euclid(i64::from(SlotNumber::COUNT))
                            as u32,
                    )
                    .unwrap();
                    assert!(channel.contains(sn), "{channel:?} does not contain {sn}");
                }
            }
        }
    }

    #[test]
    fn reading_a_silent_assigned_channel_reports_lattice_points_and_no_bursts() {
        let config = config();
        let mut worker = worker(&config);
        let mut rx = FiniteRx {
            remaining: 90_000,
            ticks: 0,
            overflow: false,
        };
        assert!(worker.fill_window(&mut rx).unwrap());
        let channel = Channel {
            interleave: 6,
            offset: 0,
        };
        let read = worker.read_channels(&[channel], None).unwrap();
        assert_eq!(read.len(), 1);
        assert!(read[0].1.is_empty(), "silence must not produce a burst");
        let totals = worker.totals();
        assert_eq!(totals.basic_slot_points, 1);
        assert_eq!(totals.basic_slots, 0);
        assert_eq!(totals.basic_slot_dcch, 0);
    }

    #[test]
    fn a_silent_window_decodes_to_no_bursts() {
        let config = config();
        let mut worker = worker(&config);
        let mut rx = FiniteRx {
            remaining: 90_000,
            ticks: 0,
            overflow: false,
        };
        assert!(worker.fill_window(&mut rx).unwrap());
        let output = worker.decode().unwrap();
        assert_eq!(output.summary.bursts, 0);
        assert_eq!(worker.totals().windows, 1);
        assert_eq!(worker.totals().samples, 90_000);
        assert_eq!(worker.totals().bursts, 0);
    }
    #[test]
    fn dispatch_hang_time_keeps_tcch_floor_access_out_of_traffic_ownership() {
        use dimrs_rx::uplink::UplinkSlotSource;
        let grid = SubSlotGrid {
            slot_reference_s: 0.0,
            slot_period_s: 0.015,
            sn0: SlotNumber::new(0).unwrap(),
            phase_slots: 1.3783,
            tolerance_slots: 0.04,
        };
        let lease = TrafficLease {
            channel: Channel {
                interleave: 6,
                offset: 2,
            },
            first_slot: 12,
            end_slot: 150,
            tcch_from_slot: Some(50),
        };
        let cc = ColorCode::new(4).unwrap();
        let slots = TrafficSlots {
            source: FrameCounterSlots { grid },
            leases: &[lease],
            elapsed_slot_zero: 0,
            color_code: cc,
        };
        for (sn, owned) in [
            (8, false),
            (14, true),
            (44, true),
            (50, false),
            (56, false),
            (62, false),
            (146, false),
            (152, false),
        ] {
            assert_eq!(
                slots.traffic_color_code_at(grid.instant(sn, 0)),
                owned.then_some(cc),
                "sn={sn}"
            );
        }
    }

    #[test]
    fn traffic_leases_follow_receive_time_across_slot_wrap_release_and_reuse() {
        use dimrs_rx::uplink::UplinkSlotSource;
        let grid = SubSlotGrid {
            slot_reference_s: -0.002,
            slot_period_s: 0.015,
            sn0: SlotNumber::new(u32::from(SlotNumber::COUNT) - 2).unwrap(),
            phase_slots: 1.3783,
            tolerance_slots: 0.04,
        };
        let channel = Channel {
            interleave: 3,
            offset: 1,
        };
        let leases = [
            TrafficLease {
                channel,
                tcch_from_slot: None,
                first_slot: 100,
                end_slot: 103,
            },
            TrafficLease {
                channel,
                tcch_from_slot: None,
                first_slot: 106,
                end_slot: 112,
            },
        ];
        let color_code = ColorCode::new(4).unwrap();
        let source = TrafficSlots {
            source: FrameCounterSlots { grid },
            leases: &leases,
            elapsed_slot_zero: 100,
            color_code,
        };
        for sub_slot in [0, 1] {
            assert_eq!(
                source.traffic_color_code_at(grid.instant(0, sub_slot)),
                Some(color_code)
            );
            assert_eq!(
                source.traffic_color_code_at(grid.instant(3, sub_slot)),
                None
            );
            assert_eq!(
                source.traffic_color_code_at(grid.instant(6, sub_slot)),
                Some(color_code)
            );
        }
        assert_eq!(source.traffic_color_code_at(grid.instant(1, 0)), None);
        let deferred = TrafficSlots {
            source: FrameCounterSlots {
                grid: SubSlotGrid {
                    slot_reference_s: -0.014,
                    sn0: SlotNumber::new(u32::from(SlotNumber::COUNT) - 1).unwrap(),
                    ..grid
                },
            },
            leases: &leases,
            elapsed_slot_zero: 101,
            color_code,
        };
        assert_eq!(deferred.traffic_color_code_at(0.0), Some(color_code));
        assert!(source.traffic_color_code_at(f64::NAN).is_none());
    }

    #[test]
    fn basic_slot_split_across_windows_is_decoded_once_with_its_own_slot_number() {
        use dimrs_coding::dcch::{DcchPdu, encode_dcch_ntu};
        for cached in [false, true] {
            let text = EXAMPLE
                .replace("sample_rate_hz: 1000000", "sample_rate_hz: 100000")
                .replace("rx_bandwidth_hz: 1000000", "rx_bandwidth_hz: 100000");
            let config = BtsConfig::parse(&text, Path::new("bts.example.yaml")).unwrap();
            let mut worker = worker(&config);
            worker.timing_offset_samples = -200;
            let channel = Channel {
                interleave: 12,
                offset: 8,
            };
            let sn = SlotNumber::new(1004).unwrap();
            let mut pdu = DcchPdu::default();
            let raw: [u8; 4] = [0xC4, 2, 5, 0x80];
            for (i, octet) in raw.into_iter().enumerate() {
                pdu.set_uint(3 + i * 8, 8, u64::from(octet));
            }
            let samples = worker
                .basic
                .modulate(&encode_dcch_ntu(&pdu, sn), config.color_code().unwrap());
            let mut stream = vec![Complex32::default(); worker.window_samples * 2];
            let at = ((4.0 + crate::protocol::SUB_SLOT_PHASE_SLOTS) * 1500.0 + 200.0).round()
                as usize
                - worker.basic.modulate_lead_samples();
            stream[at..at + samples.len()].copy_from_slice(&samples);
            worker
                .window
                .extend_from_slice(&stream[..worker.window_samples]);
            let scan = cached.then(|| worker.decode().unwrap());
            assert!(
                worker
                    .read_channels(
                        &[channel],
                        scan.as_ref()
                            .and_then(|output| output.basic_slot_scan.as_ref())
                    )
                    .unwrap()[0]
                    .1
                    .is_empty()
            );
            worker.advance();
            worker
                .window
                .extend_from_slice(&stream[worker.window_samples..]);
            let scan = cached.then(|| worker.decode().unwrap());
            let got = worker
                .read_channels(
                    &[channel],
                    scan.as_ref()
                        .and_then(|output| output.basic_slot_scan.as_ref()),
                )
                .unwrap();
            assert_eq!(got[0].1.len(), 1);
            assert_eq!(got[0].1[0].dcch, Some(pdu));
            assert!(got[0].1[0].time_s < 0.0);
            worker.advance();
            worker
                .window
                .resize(worker.window_samples, Complex32::default());
            let scan = cached.then(|| worker.decode().unwrap());
            assert!(
                worker
                    .read_channels(
                        &[channel],
                        scan.as_ref()
                            .and_then(|output| output.basic_slot_scan.as_ref())
                    )
                    .unwrap()[0]
                    .1
                    .is_empty()
            );
        }
    }

    #[test]
    fn assigned_channel_reuses_grid_decodes_without_changing_frames() {
        use dimrs_coding::dcch::{DcchPdu, encode_dcch_ntu};
        let mut config = config();
        config.radio.sample_rate_hz = 100_000;
        let mut worker = worker(&config);
        let channel = Channel {
            interleave: 6,
            offset: 5,
        };
        let lattice = worker.channel_lattice(channel).unwrap();
        let time_s = lattice.instant(0);
        let sn = worker.basic_slot_number(time_s);
        let mut pdu = DcchPdu::default();
        for (index, octet) in [0xC4, 2, 5, 0x80].into_iter().enumerate() {
            pdu.set_uint(3 + index * 8, 8, octet);
        }
        let samples = worker
            .basic
            .modulate(&encode_dcch_ntu(&pdu, sn), config.color_code().unwrap());
        worker
            .window
            .resize(worker.window_samples, Complex32::default());
        let at = (time_s * f64::from(config.radio.sample_rate_hz)).round() as usize
            - worker.basic.modulate_lead_samples();
        worker.window[at..at + samples.len()].copy_from_slice(&samples);
        let scan = worker.decode().unwrap();
        let plain = worker.read_channels(&[channel], None).unwrap();
        let cached = worker
            .read_channels(&[channel], scan.basic_slot_scan.as_ref())
            .unwrap();
        let frames = |values: &[(Channel, Vec<BasicSlotBurst>)]| {
            values[0]
                .1
                .iter()
                .map(|burst| (burst.index, burst.frame, burst.crc_valid))
                .collect::<Vec<_>>()
        };
        assert_eq!(frames(&plain), frames(&cached));
        assert_eq!(cached[0].1.len(), 1);
        assert_eq!(cached[0].1[0].dcch, Some(pdu));
        assert!(worker.totals.basic_slot_reused > 0);
    }

    #[test]
    fn hardware_timestamps_keep_the_grid_independent_of_receive_startup_delay() {
        let config = config();
        let epoch = crate::clock::HardwareEpoch {
            tx_ticks: 1_000_000,
            tick_rate: 1_000_000,
        };
        for (rx_ticks, expected_sample) in [(900_000, 0), (1_040_000, 40_000), (1_217_123, 217_123)]
        {
            let clock = SlotClock::new(
                config.radio.sample_rate_hz,
                config.samples_per_slot().unwrap(),
                SlotNumber::new(1000).unwrap(),
                0,
            );
            let shared = SharedSlotClock::with_epoch(&clock, Some(epoch));
            let mut worker = UplinkWorker::new(&config, shared.clone(), 0).unwrap();
            let mut rx = FiniteRx {
                remaining: worker.window_samples + 200_000,
                ticks: rx_ticks,
                overflow: false,
            };
            assert!(worker.fill_window(&mut rx).unwrap());
            assert_eq!(worker.window_start_sample, expected_sample);
            let grid = worker.slot_source().grid;
            assert_eq!(
                grid.sn0,
                shared.slot_number_at(expected_sample / u64::from(clock.samples_per_slot()))
            );
            assert!(
                (grid.slot_reference_s
                    + (expected_sample % u64::from(clock.samples_per_slot())) as f64
                        / f64::from(config.radio.sample_rate_hz))
                .abs()
                    < 1e-9
            );
        }
    }
    #[test]
    fn hardware_timestamp_gap_discards_partial_samples_and_preserves_absolute_slot_position() {
        let config = config();
        let clock = SlotClock::new(
            config.radio.sample_rate_hz,
            config.samples_per_slot().unwrap(),
            SlotNumber::new(1000).unwrap(),
            0,
        );
        let epoch = crate::clock::HardwareEpoch {
            tx_ticks: 1_000_000,
            tick_rate: 1_000_000,
        };
        let mut worker =
            UplinkWorker::new(&config, SharedSlotClock::with_epoch(&clock, Some(epoch)), 0)
                .unwrap();
        worker.window.resize(1000, Complex32::new(1.0, 0.0));
        let mut rx = FiniteRx {
            remaining: worker.window_samples,
            ticks: 1_090_000,
            overflow: false,
        };
        assert!(worker.fill_window(&mut rx).unwrap());
        assert_eq!(worker.window_start_sample, 90_000);
        assert_eq!(worker.take_discontinuity(), Some(90_000));
        assert!(worker.window.iter().all(|sample| sample.norm() == 0.0));
        assert_eq!(
            worker.slot_source().grid.sn0,
            SlotNumber::new(1006).unwrap()
        );
    }

    struct GappedRx(std::collections::VecDeque<(u64, usize)>);

    impl RadioRx for GappedRx {
        fn rx_sample_rate_hz(&self) -> f64 {
            1_000_000.0
        }
        fn tick_rate(&self) -> u64 {
            1_000_000
        }
        fn get_hardware_time(&self) -> Result<u64, sdr_hal::error::Error> {
            Ok(0)
        }
        fn rx_read(
            &mut self,
            buf: &mut [Complex32],
            _timeout_us: i64,
        ) -> Result<sdr_hal::RxReadResult, sdr_hal::error::Error> {
            let Some((start, left)) = self.0.front_mut() else {
                return Ok(sdr_hal::RxReadResult {
                    samples_read: 0,
                    time_ticks: 0,
                    overflow: false,
                });
            };
            let samples_read = buf.len().min(*left);
            buf[..samples_read].fill(Complex32::new(1.0, 0.0));
            let time_ticks = *start;
            *start += samples_read as u64;
            *left -= samples_read;
            if *left == 0 {
                self.0.pop_front();
            }
            Ok(sdr_hal::RxReadResult {
                samples_read,
                time_ticks,
                overflow: false,
            })
        }
        fn rx_activate(&mut self, _: Option<u64>) -> Result<(), sdr_hal::error::Error> {
            Ok(())
        }
        fn stop(&mut self) -> Result<(), sdr_hal::error::Error> {
            Ok(())
        }
    }

    fn windows_across(first_run: usize, gap: u64) -> Vec<(u64, usize, bool)> {
        let config = config();
        let clock = SlotClock::new(
            config.radio.sample_rate_hz,
            config.samples_per_slot().unwrap(),
            SlotNumber::new(1000).unwrap(),
            0,
        );
        let epoch = crate::clock::HardwareEpoch {
            tx_ticks: 0,
            tick_rate: 1_000_000,
        };
        let mut worker =
            UplinkWorker::new(&config, SharedSlotClock::with_epoch(&clock, Some(epoch)), 0)
                .unwrap();
        let resume = first_run as u64 + gap;
        let mut rx = GappedRx([(0, first_run), (resume, 400_000)].into());
        let mut windows = Vec::new();
        while worker.fill_window(&mut rx).unwrap() {
            assert_eq!(worker.window().len(), worker.window_samples());
            for (offset, sample) in worker.window().iter().enumerate() {
                let at = worker.window_start_sample + offset as u64;
                let received = at < first_run as u64 || at >= resume;
                assert_eq!(sample.re == 1.0, received, "sample {at}");
            }
            let zeros = worker.window().iter().filter(|s| s.re == 0.0).count();
            windows.push((
                worker.window_start_sample,
                zeros,
                worker.take_discontinuity().is_some(),
            ));
            worker.advance();
        }
        windows
    }

    #[test]
    fn a_short_gap_is_filled_and_loses_no_received_samples() {
        let windows = windows_across(40_000, 20_000);
        assert_eq!(windows[0], (0, 20_000, false));
        assert_eq!(windows[1], (90_000, 0, false));
    }

    #[test]
    fn a_short_gap_across_a_window_boundary_is_filled_in_both_windows() {
        let windows = windows_across(80_000, 20_000);
        assert_eq!(windows[0], (0, 10_000, false));
        assert_eq!(windows[1], (90_000, 10_000, false));
    }

    #[test]
    fn a_long_gap_keeps_a_mostly_received_window_and_resumes_at_the_next_sample() {
        for gap in [84_000, 122_000, 2_000_000, 15_000_000] {
            let windows = windows_across(70_000, gap);
            assert_eq!(windows[0], (0, 20_000, false), "gap {gap}");
            assert_eq!(windows[1], (70_000 + gap, 0, true), "gap {gap}");
            assert!(
                windows[2..]
                    .iter()
                    .all(|&(_, zeros, gap)| zeros == 0 && !gap)
            );
        }
    }

    #[test]
    fn a_long_gap_early_in_a_window_restarts_it() {
        let windows = windows_across(10_000, 84_000);
        assert_eq!(windows[0], (94_000, 0, true));
    }
}
