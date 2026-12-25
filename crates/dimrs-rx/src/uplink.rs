//! Uplink (inbound) random-access receiver.
//!
//! An uplink carrier holds short, sparse bursts instead of a continuous slot stream, so the
//! receiver is burst oriented:
//!
//! 1. [`dimrs_phy::detect_bursts`] finds the power regions of the record.
//! 2. Correlator scans across the carrier-offset range keep the
//!    local maxima above [`UplinkConfig::min_sync_score`]. A burst is then accepted once, by
//!    score, with [`UplinkConfig::min_burst_gap_ms`] between accepted bursts.
//! 3. Per accepted burst the lock is refined over the carrier-offset grid, the burst is
//!    equalized at each gain-tracking bandwidth of [`UplinkConfig::gain_sigma_symbols`], and the
//!    104 STU real symbols are decoded ([`dimrs_coding::rach`]). The candidate with the best
//!    Viterbi metric among those that pass CRC-19 wins.
//! 4. The PDU is descrambled with a slot number from the [`UplinkSlotSource`] and parsed as a
//!    [`RachMessage`].
//!
//! ## The slot-number source
//!
//! The scrambler seed is 2·SN + 1 where **SN is the downlink PCCH slot number of the
//! random-access slot**, so an uplink decode needs the downlink's slot numbering. That dependency
//! is the whole of [`UplinkSlotSource`], with two implementations:
//!
//! - [`DownlinkCompanionSlots`] derives the grid from a decoded downlink companion record and
//!   hands out a slot number, a sub-slot and a window of neighboring slot numbers to try, since
//!   the two records' relative start instant is a calibration.
//! - [`FrameCounterSlots`] is the base-station case: a BTS knows the grid from its own transmit
//!   frame counter, so it hands out one slot number and no window.
//!
//! Nothing below the trait knows where the numbering came from.

use std::collections::BTreeSet;

use num_complex::Complex32;
use serde::Serialize;

use dimrs_coding::maps::{color_code_copies, real_symbol_vars, real_symbols};
use dimrs_coding::rach::{
    RACH_PDU_OCTETS, RachPdu, decode_rach, decode_rach_list, descramble, pdu_octets,
};
use dimrs_coding::uplink_map::{
    RANDOM_ACCESS_CELLS, RANDOM_ACCESS_COLOR_CODE_CELLS, SUBSLOT_POSITIONS,
};
use dimrs_coding::{ColorCode, SlotNumber, Symbols};
use dimrs_l3::rach::{RachMessage, SetupReason, is_channel_request};
use dimrs_phy::air::{SAMPLE_RATE_HZ, SYMBOL_RATE_HZ};
use dimrs_phy::{
    BurstDetectorConfig, BurstLock, PowerRegion, UplinkBurstConfig, UplinkBurstFrontEnd,
    UplinkReference, detect_bursts,
};

use crate::RxError;
use crate::batch_receiver::BatchOutput;
use crate::uplink_basic::{BasicSlotConfig, BasicSlotReceiver, BasicSlotScan};

fn basic_excludes_random_access(
    basic: &crate::uplink_basic::BasicSlotBurst,
    time_s: f64,
    slots: &dyn UplinkSlotSource,
) -> bool {
    let assigned_traffic = slots
        .traffic_color_code_at(basic.time_s)
        .is_some_and(|color_code| basic.color_code_is(color_code));
    let offset_s = time_s - basic.time_s;
    (basic.crc_valid || assigned_traffic)
        && (-BASIC_RACH_MATCH_TOLERANCE_S
            ..=crate::uplink_basic::BURST_DURATION_S + BASIC_RACH_MATCH_TOLERANCE_S)
            .contains(&offset_s)
}

type SubSlotFrontEnd = UplinkBurstFrontEnd<SUBSLOT_POSITIONS>;
type SubSlotSymbols = Symbols<SUBSLOT_POSITIONS>;

pub const SUB_SLOTS_PER_SLOT: u8 = 2;
pub const BASIC_RACH_MATCH_TOLERANCE_S: f64 = 0.001;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SubSlotPosition {
    /// Downlink PCCH slot number of the random-access slot, the scrambler's SN.
    pub slot_number: SlotNumber,
    /// 0 for the first-half sub-slot, 1 for the second half (§4.5.3.6 Request Reference S flag).
    pub sub_slot: u8,
    pub search_slots: u16,
}

pub trait UplinkSlotSource {
    /// The slot grid itself, when the source has one. A basic-slot scan is driven from the grid
    /// rather than from an energy detector sized for a 5 ms sub-slot.
    fn grid(&self) -> Option<SubSlotGrid> {
        None
    }

    /// Where the sub-slot with its first sync symbol at `time_s` sits, `None` when no sub-slot of
    /// the grid is close enough to that instant.
    fn locate(&self, time_s: f64) -> Option<SubSlotPosition>;

    /// Only traffic ownership valid for the receive sample can exclude random access
    /// without a full-slot CRC.
    fn traffic_color_code(&self, _slot: SlotNumber) -> Option<ColorCode> {
        None
    }

    /// Traffic ownership includes partial bursts where a window contains no complete basic slot.
    fn traffic_color_code_at(&self, time_s: f64) -> Option<ColorCode> {
        let grid = self.grid()?;
        let offset = grid.basic_slot_index(time_s)?;
        let number = (i64::from(grid.sn0.get()) + offset).rem_euclid(i64::from(SlotNumber::COUNT));
        self.traffic_color_code(
            SlotNumber::new(number as u32).expect("slot number reduced modulo count"),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubSlotGrid {
    pub slot_reference_s: f64,
    pub slot_period_s: f64,
    pub sn0: SlotNumber,
    /// First sync symbol of sub-slot 0, after the first sync symbol of its downlink slot, in
    /// slots.
    pub phase_slots: f64,
    /// How far a burst may sit from a grid point, in slots.
    pub tolerance_slots: f64,
}

impl SubSlotGrid {
    /// Signed basic-slot offset from sn0. The allocation begins t_s before its first sync symbol.
    pub fn basic_slot_index(&self, time_s: f64) -> Option<i64> {
        if !time_s.is_finite()
            || !self.slot_period_s.is_finite()
            || self.slot_period_s <= 0.0
            || !self.slot_reference_s.is_finite()
            || !self.phase_slots.is_finite()
        {
            return None;
        }
        Some(
            ((time_s - self.slot_reference_s + crate::uplink_basic::FIRST_SYMBOL_S)
                / self.slot_period_s
                - self.phase_slots)
                .floor() as i64,
        )
    }

    /// First sync symbol of sub-slot `sub_slot` of the slot `slots` after `sn0`, s.
    ///
    /// A basic slot occupies its whole slot, so its own first sync symbol is this instant with
    /// `sub_slot` of 0.
    pub fn instant(&self, slots: u16, sub_slot: u8) -> f64 {
        let half = f64::from(sub_slot) / f64::from(SUB_SLOTS_PER_SLOT);
        self.slot_reference_s + (f64::from(slots) + self.phase_slots + half) * self.slot_period_s
    }

    pub fn slots_within(&self, duration_s: f64) -> u16 {
        let last = duration_s - crate::uplink_basic::BURST_DURATION_S;
        let span = (last - self.slot_reference_s) / self.slot_period_s - self.phase_slots;
        if span < 0.0 {
            return 0;
        }
        u16::try_from(span.floor() as i64 + 1).unwrap_or(u16::MAX)
    }

    fn locate(&self, time_s: f64, search_slots: u16) -> Option<SubSlotPosition> {
        let d = (time_s - self.slot_reference_s) / self.slot_period_s - self.phase_slots;
        if !d.is_finite() || !self.slot_period_s.is_finite() || self.slot_period_s <= 0.0 {
            return None;
        }
        let half_slots = (d * f64::from(SUB_SLOTS_PER_SLOT)).round();
        let slots = (half_slots as i64).div_euclid(i64::from(SUB_SLOTS_PER_SLOT));
        let sub_slot = (half_slots as i64).rem_euclid(i64::from(SUB_SLOTS_PER_SLOT)) as u8;
        let residual = d - (slots as f64 + f64::from(sub_slot) / f64::from(SUB_SLOTS_PER_SLOT));
        if residual.abs() > self.tolerance_slots {
            return None;
        }
        if time_s < 0.0 {
            return None;
        }
        let number = (i64::from(self.sn0.get()) + slots).rem_euclid(i64::from(SlotNumber::COUNT));
        Some(SubSlotPosition {
            slot_number: SlotNumber::new(number as u32).ok()?,
            sub_slot,
            search_slots,
        })
    }
}

/// First sync symbol of uplink sub-slot 0 after the first sync symbol of its downlink slot, in
/// slots, for a pair of recordings.
///
/// STD-32 puts it at 1.378 slots, from 19.045 ms (§4.2.2.2 frame offset) and t_s = 1.625 ms
/// (Table 3.3-4). Two recordings that start at different instants add a constant offset, so the
/// caller must calibrate this value for each pair.
pub const DEFAULT_SUB_SLOT_PHASE_SLOTS: f64 = 2.2583;

/// How far a burst may sit from its grid point before it stops being a sub-slot burst, in slots.
/// The two sub-slot phases are 0.5 slots apart.
pub const DEFAULT_PHASE_TOLERANCE_SLOTS: f64 = 0.04;

pub const DEFAULT_SLOT_SEARCH: u16 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DownlinkCompanionSlots {
    pub grid: SubSlotGrid,
    pub search_slots: u16,
}

impl DownlinkCompanionSlots {
    /// `None` when the downlink record has no slot numbering. The downlink must be recorded at
    /// the same instant as the uplink record.
    ///
    /// The downlink front end resamples to exactly 25 samples per measured symbol, so symbol `k`
    /// of the record sits at `k / symbol_rate` in record time and slot `i` starts at symbol
    /// `slot_start + 60·i`.
    pub fn from_downlink(downlink: &BatchOutput) -> Option<Self> {
        let numbering = downlink.record.slot_numbering?;
        let symbol_rate_hz = downlink.prep.symbol_rate_hz;
        Some(Self {
            grid: SubSlotGrid {
                slot_reference_s: downlink.slot_start as f64 / symbol_rate_hz,
                slot_period_s: f64::from(dimrs_phy::SLOT_SYMBOLS as u32) / symbol_rate_hz,
                sn0: numbering.sn0,
                phase_slots: DEFAULT_SUB_SLOT_PHASE_SLOTS,
                tolerance_slots: DEFAULT_PHASE_TOLERANCE_SLOTS,
            },
            search_slots: DEFAULT_SLOT_SEARCH,
        })
    }
}

impl UplinkSlotSource for DownlinkCompanionSlots {
    fn grid(&self) -> Option<SubSlotGrid> {
        Some(self.grid)
    }

    fn locate(&self, time_s: f64) -> Option<SubSlotPosition> {
        self.grid.locate(time_s, self.search_slots)
    }
}

/// Slot numbering supplied by a base station from its own transmit frame counter. The grid is
/// exact, so the descrambler needs no slot-number window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameCounterSlots {
    pub grid: SubSlotGrid,
}

impl UplinkSlotSource for FrameCounterSlots {
    fn grid(&self) -> Option<SubSlotGrid> {
        Some(self.grid)
    }

    fn locate(&self, time_s: f64) -> Option<SubSlotPosition> {
        self.grid.locate(time_s, 0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UplinkConfig {
    /// Enable only when a valid basic slot excludes simultaneous random access at the same instant.
    pub classify_basic_slots_first: bool,
    pub detector: BurstDetectorConfig,
    pub burst: UplinkBurstConfig,
    /// Correlation score a candidate must reach to count as a burst. The
    /// correlator reaches about 0.72 on noise.
    pub min_sync_score: f64,
    pub scan_lead_ms: f64,
    pub scan_trail_ms: f64,
    pub decode_lead_ms: f64,
    pub decode_trail_ms: f64,
    pub peak_separation_samples: usize,
    pub min_burst_gap_ms: f64,
    /// Gain-tracking bandwidths tried for the decode, symbols. `None` is a constant gain.
    pub gain_sigma_symbols: Vec<Option<f64>>,
    pub basic_slot: Option<BasicSlotConfig>,
    /// Trellis paths CRC-19 may choose among for a burst the single-survivor decode fails on.
    /// One disables the retry.
    pub rach_list_lanes: usize,
}

const RACH_CARRIER_OFFSET_SPAN_HZ: f64 = 300.0;

impl Default for UplinkConfig {
    fn default() -> Self {
        Self {
            classify_basic_slots_first: false,
            detector: BurstDetectorConfig::default(),
            burst: UplinkBurstConfig {
                carrier_offset_span_hz: RACH_CARRIER_OFFSET_SPAN_HZ,
                ..UplinkBurstConfig::default()
            },
            min_sync_score: 0.85,
            scan_lead_ms: 6.0,
            scan_trail_ms: 8.0,
            decode_lead_ms: 4.0,
            decode_trail_ms: 6.0,
            peak_separation_samples: 30,
            min_burst_gap_ms: 1.0,
            gain_sigma_symbols: vec![None, Some(3.0), Some(6.0)],
            basic_slot: Some(BasicSlotConfig::default()),
            rach_list_lanes: dimrs_coding::rach::RACH_LIST_LANES,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UplinkBurst {
    pub time_s: f64,
    /// Where the slot-number source puts the burst, `None` when it sits off the sub-slot grid.
    pub position: Option<SubSlotPosition>,
    /// Slot number used for the descrambler, after the slot-number window search.
    pub slot_number: Option<SlotNumber>,
    pub sync_score: f64,
    pub carrier_offset_hz: f64,
    /// The two color-code copies read off the burst, CC0..CC3 and CC4..CC7.
    pub color_code: [ColorCode; 2],
    pub data_evm: f64,
    pub crc_valid: bool,
    /// Gain-tracking bandwidth that decoded the burst, symbols.
    pub gain_sigma_symbols: Option<f64>,
    pub metric: Option<f64>,
    /// Descrambled PDU, `None` where CRC-19 failed or no slot number is known.
    pub octets: Option<[u8; RACH_PDU_OCTETS]>,
    pub message: Option<RachMessage>,
}

impl UplinkBurst {
    pub fn color_code_is(&self, color_code: ColorCode) -> bool {
        self.color_code == [color_code; 2]
    }

    pub fn channel_request(&self) -> Option<dimrs_l3::ChannelRequest> {
        match self.message {
            Some(RachMessage::ChannelRequest(r)) => Some(r),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct UplinkSummary {
    pub power_regions: usize,
    pub bursts: usize,
    /// Bursts per sub-slot, and bursts the slot-number source could not place.
    pub sub_slot_bursts: [usize; SUB_SLOTS_PER_SLOT as usize],
    pub unplaced_bursts: usize,
    pub crc_valid: usize,
    pub color_code_agreed: usize,
    pub channel_requests: usize,
    /// Channel Requests per setup reason, most common first.
    pub setup_reasons: Vec<(SetupReason, usize)>,
    pub distinct_random_references: usize,
    pub basic_slot_slots_scanned: usize,
    /// Highest basic-slot correlation over those slots. On a record with none it settles at the
    /// correlator's false-positive level, which is well under the score a real burst reaches.
    pub basic_slot_max_sync: f64,
    pub basic_slots: usize,
    pub basic_slot_crc_valid: usize,
}

impl std::fmt::Display for UplinkSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "power_regions={} bursts={} sub_slot_0={} sub_slot_1={} crc19_valid={}/{} \
             color_code_agreed={}/{} channel_requests={} random_references={} \
             basic_slots={}/{} basic_slot_max_sync={:.3} basic_slot_crc29={}",
            self.power_regions,
            self.bursts,
            self.sub_slot_bursts[0],
            self.sub_slot_bursts[1],
            self.crc_valid,
            self.bursts,
            self.color_code_agreed,
            self.bursts,
            self.channel_requests,
            self.distinct_random_references,
            self.basic_slots,
            self.basic_slot_slots_scanned,
            self.basic_slot_max_sync,
            self.basic_slot_crc_valid
        )
    }
}

#[derive(Clone, Debug)]
pub struct UplinkOutput {
    pub input_rate_hz: u32,
    pub record_s: f64,
    /// Every power region of the record, whether or not it held a burst.
    pub regions: Vec<PowerRegion>,
    pub noise_floor: f64,
    pub bursts: Vec<UplinkBurst>,
    /// The basic-slot grid scan, `None` when it was not configured or the source has no grid.
    pub basic_slot_scan: Option<BasicSlotScan>,
    pub summary: UplinkSummary,
}

#[derive(Clone, Debug, Default)]
pub struct UplinkReceiver {
    config: UplinkConfig,
}

struct Decoded {
    metric: f64,
    gain_sigma_symbols: Option<f64>,
    pdu: RachPdu,
}

impl UplinkReceiver {
    pub fn new(config: UplinkConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &UplinkConfig {
        &self.config
    }

    pub fn run(
        &self,
        samples: &[Complex32],
        input_rate_hz: u32,
        slots: &dyn UplinkSlotSource,
    ) -> Result<UplinkOutput, RxError> {
        let front_end = SubSlotFrontEnd::new(
            UplinkReference::sub_slot(),
            self.config.burst,
            input_rate_hz,
        )?;
        let detection = detect_bursts(samples, input_rate_hz, self.config.detector);
        let found = self.scan_regions(&front_end, samples, input_rate_hz, &detection.regions)?;
        let basic_slot_scan = self.scan_basic_slots(samples, input_rate_hz, slots)?;
        let mut bursts = Vec::with_capacity(found.len());
        for time_s in found {
            if self.config.classify_basic_slots_first
                && (slots.traffic_color_code_at(time_s).is_some()
                    || basic_slot_scan.as_ref().is_some_and(|scan| {
                        scan.bursts
                            .iter()
                            .any(|basic| basic_excludes_random_access(basic, time_s, slots))
                    }))
            {
                continue;
            }
            if let Some(burst) =
                self.decode_burst(&front_end, samples, input_rate_hz, time_s, slots)?
            {
                bursts.push(burst);
            }
        }
        let mut summary = summarize(&detection.regions, &bursts);
        if let Some(scan) = &basic_slot_scan {
            summary.basic_slot_slots_scanned = scan.probes.len();
            summary.basic_slot_max_sync = scan.max_sync_score();
            summary.basic_slots = scan.bursts.len();
            summary.basic_slot_crc_valid = scan.crc_valid();
        }
        Ok(UplinkOutput {
            input_rate_hz,
            record_s: samples.len() as f64 / f64::from(input_rate_hz),
            regions: detection.regions,
            noise_floor: detection.noise_floor,
            bursts,
            basic_slot_scan,
            summary,
        })
    }

    fn scan_basic_slots(
        &self,
        samples: &[Complex32],
        input_rate_hz: u32,
        slots: &dyn UplinkSlotSource,
    ) -> Result<Option<BasicSlotScan>, RxError> {
        let (Some(config), Some(grid)) = (self.config.basic_slot.clone(), slots.grid()) else {
            return Ok(None);
        };
        let receiver = BasicSlotReceiver::new(config, input_rate_hz)?;
        receiver.scan_slot_grid(samples, &grid, grid.sn0).map(Some)
    }

    fn scan_regions(
        &self,
        front_end: &SubSlotFrontEnd,
        samples: &[Complex32],
        input_rate_hz: u32,
        regions: &[PowerRegion],
    ) -> Result<Vec<f64>, RxError> {
        let mut candidates: Vec<(f64, f64)> = Vec::new();
        let mut baseband = Vec::new();
        let mut scores = Vec::new();
        const MAX_ACQUISITION_STEP_HZ: f64 = 100.0;
        let span = self.config.burst.carrier_offset_span_hz;
        let sides = (span / MAX_ACQUISITION_STEP_HZ).ceil() as i32;
        let step_hz = if sides == 0 {
            0.0
        } else {
            span / f64::from(sides)
        };
        let center_hz = self.config.burst.carrier_offset_center_hz;
        for region in regions {
            let (start, window) = window_of(
                samples,
                input_rate_hz,
                region.start_s - self.config.scan_lead_ms / 1000.0,
                region.end_s() + self.config.scan_trail_ms / 1000.0,
            );
            if window.is_empty() {
                continue;
            }
            front_end.prepare(window, &mut baseband);
            let window_t0 = start as f64 / f64::from(input_rate_hz);
            for step in -sides..=sides {
                let streams =
                    front_end.channelize(&baseband, center_hz + f64::from(step) * step_hz)?;
                front_end.scan(&streams, &mut scores);
                for (offset, &score) in scores.iter().enumerate() {
                    if score < self.config.min_sync_score
                        || !is_local_max(&scores, offset, self.config.peak_separation_samples)
                    {
                        continue;
                    }
                    candidates.push((window_t0 + offset as f64 / f64::from(SAMPLE_RATE_HZ), score));
                }
            }
        }
        // Scan windows of neighboring regions overlap, so accept by score and keep the bursts
        // apart.
        candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
        let gap_s = self.config.min_burst_gap_ms / 1000.0;
        let mut accepted: Vec<f64> = Vec::new();
        for (time_s, _) in candidates {
            if accepted.iter().all(|&t| (t - time_s).abs() >= gap_s) {
                accepted.push(time_s);
            }
        }
        accepted.sort_by(f64::total_cmp);
        Ok(accepted)
    }

    fn decode_burst(
        &self,
        front_end: &SubSlotFrontEnd,
        samples: &[Complex32],
        input_rate_hz: u32,
        time_s: f64,
        slots: &dyn UplinkSlotSource,
    ) -> Result<Option<UplinkBurst>, RxError> {
        let burst_s = f64::from(SUBSLOT_POSITIONS as u32) / f64::from(SYMBOL_RATE_HZ);
        let (start, window) = window_of(
            samples,
            input_rate_hz,
            time_s - self.config.decode_lead_ms / 1000.0,
            time_s + burst_s + self.config.decode_trail_ms / 1000.0,
        );
        if window.is_empty() {
            return Ok(None);
        }
        let mut baseband = Vec::new();
        front_end.prepare(window, &mut baseband);
        let window_t0 = start as f64 / f64::from(input_rate_hz);
        let nominal = ((time_s - window_t0) * f64::from(SAMPLE_RATE_HZ)).round();
        if nominal < 0.0 {
            return Ok(None);
        }
        let nominal = nominal as usize;

        let mut best: Option<(BurstLock, SubSlotSymbols)> = None;
        let mut decoded: Option<Decoded> = None;
        front_end.for_each_carrier_offset(&baseband, nominal, |streams, lock| {
            let z = front_end.symbols_at(streams, lock.offset);
            if best.as_ref().is_none_or(|(b, _)| lock.score > b.score) {
                best = Some((lock, z));
            }
            for &sigma in &self.config.gain_sigma_symbols {
                let eq = front_end.equalize(&z, sigma);
                let rs = real_symbols(&eq.symbols, &RANDOM_ACCESS_CELLS);
                let var = real_symbol_vars(&eq.nvar, &RANDOM_ACCESS_CELLS);
                let Ok(block) = decode_rach(&rs, &var) else {
                    continue;
                };
                let metric = f64::from(block.metric);
                if decoded.as_ref().is_none_or(|d| metric < d.metric) {
                    decoded = Some(Decoded {
                        metric,
                        gain_sigma_symbols: sigma,
                        pdu: block.bits,
                    });
                }
            }
        })?;
        // A burst that locks and still fails CRC-19 is usually a near miss, with the right
        // codeword a few places down the list. Only those bursts pay for the deeper search.
        if decoded.is_none() && self.config.rach_list_lanes > 1 {
            front_end.for_each_carrier_offset(&baseband, nominal, |streams, lock| {
                let z = front_end.symbols_at(streams, lock.offset);
                for &sigma in &self.config.gain_sigma_symbols {
                    let eq = front_end.equalize(&z, sigma);
                    let rs = real_symbols(&eq.symbols, &RANDOM_ACCESS_CELLS);
                    let var = real_symbol_vars(&eq.nvar, &RANDOM_ACCESS_CELLS);
                    let Ok(block) = decode_rach_list(&rs, &var, self.config.rach_list_lanes) else {
                        continue;
                    };
                    let metric = f64::from(block.metric);
                    if decoded.as_ref().is_none_or(|d| metric < d.metric) {
                        decoded = Some(Decoded {
                            metric,
                            gain_sigma_symbols: sigma,
                            pdu: block.bits,
                        });
                    }
                }
            })?;
        }
        let Some((lock, z)) = best else {
            return Ok(None);
        };
        let reported_sigma = self.config.gain_sigma_symbols.first().copied().flatten();
        let eq = front_end.equalize(&z, reported_sigma);
        let color_code =
            color_code_copies(&real_symbols(&eq.symbols, &RANDOM_ACCESS_COLOR_CODE_CELLS));
        let position = slots.locate(time_s);
        let slot_number = position.map(|p| match &decoded {
            Some(d) => resolve_slot_number(&d.pdu, p),
            None => p.slot_number,
        });
        let plain = decoded
            .as_ref()
            .zip(slot_number)
            .map(|(d, sn)| pdu_octets(&descramble(&d.pdu, sn)));
        Ok(Some(UplinkBurst {
            time_s,
            position,
            slot_number,
            sync_score: lock.score,
            carrier_offset_hz: lock.carrier_offset_hz,
            color_code,
            data_evm: eq.data_evm,
            crc_valid: decoded.is_some(),
            gain_sigma_symbols: decoded.as_ref().and_then(|d| d.gain_sigma_symbols),
            metric: decoded.as_ref().map(|d| d.metric),
            message: plain.and_then(|o| RachMessage::parse(&o).ok()),
            octets: plain,
        }))
    }
}

fn resolve_slot_number(pdu: &RachPdu, position: SubSlotPosition) -> SlotNumber {
    let predicted = position.slot_number;
    for delta in 0..=position.search_slots {
        for candidate in [
            predicted.wrapping_add(delta),
            predicted.wrapping_add(SlotNumber::COUNT - delta),
        ] {
            if is_channel_request(&pdu_octets(&descramble(pdu, candidate))) {
                return candidate;
            }
        }
    }
    predicted
}

fn is_local_max(scores: &[f64], offset: usize, half: usize) -> bool {
    let lo = offset.saturating_sub(half);
    let hi = (offset + half + 1).min(scores.len());
    scores[lo..hi].iter().all(|&v| v <= scores[offset])
}

fn window_of(
    samples: &[Complex32],
    input_rate_hz: u32,
    start_s: f64,
    end_s: f64,
) -> (usize, &[Complex32]) {
    let fs = f64::from(input_rate_hz);
    let start = (start_s * fs).round().max(0.0) as usize;
    let end = (end_s * fs).round().max(0.0) as usize;
    let start = start.min(samples.len());
    let end = end.clamp(start, samples.len());
    (start, &samples[start..end])
}

fn summarize(regions: &[PowerRegion], bursts: &[UplinkBurst]) -> UplinkSummary {
    let mut summary = UplinkSummary {
        power_regions: regions.len(),
        bursts: bursts.len(),
        ..UplinkSummary::default()
    };
    let mut reasons: Vec<(SetupReason, usize)> = Vec::new();
    let mut references: BTreeSet<u32> = BTreeSet::new();
    for burst in bursts {
        match burst.position.map(|p| p.sub_slot) {
            Some(sub) if usize::from(sub) < summary.sub_slot_bursts.len() => {
                summary.sub_slot_bursts[usize::from(sub)] += 1;
            }
            _ => summary.unplaced_bursts += 1,
        }
        summary.crc_valid += usize::from(burst.crc_valid);
        summary.color_code_agreed += usize::from(burst.color_code[0] == burst.color_code[1]);
        if let Some(request) = burst.channel_request() {
            summary.channel_requests += 1;
            references.insert(request.random_reference);
            match reasons.iter_mut().find(|(r, _)| *r == request.setup_reason) {
                Some((_, count)) => *count += 1,
                None => reasons.push((request.setup_reason, 1)),
            }
        }
    }
    reasons.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    summary.setup_reasons = reasons;
    summary.distinct_random_references = references.len();
    summary
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::Bits;
    use dimrs_coding::maps::{color_code_levels, write_real_symbols};
    use dimrs_coding::rach::encode_rach;
    use dimrs_phy::SLOT_SYMBOLS;
    use dimrs_phy::air::RRC_SPAN_SYMBOLS;
    use dimrs_phy::air::SAMPLES_PER_SYMBOL;
    use dimrs_phy::uplink_burst::BURST_OVERLAP_SAVE_FFT;

    const COLOR_CODE: u8 = 4;
    const SN0: u32 = 11_688;

    #[test]
    fn a_degenerate_grid_places_nothing() {
        for period in [0.0, f64::NAN, f64::INFINITY] {
            let grid = SubSlotGrid {
                slot_reference_s: 0.0,
                slot_period_s: period,
                sn0: SlotNumber::new(SN0).unwrap(),
                phase_slots: 0.0,
                tolerance_slots: 0.5,
            };
            assert!(grid.locate(1.0, 0).is_none(), "period {period}");
        }
    }

    fn grid() -> SubSlotGrid {
        SubSlotGrid {
            slot_reference_s: 0.002,
            slot_period_s: 0.015,
            sn0: SlotNumber::new(SN0).unwrap(),
            phase_slots: DEFAULT_SUB_SLOT_PHASE_SLOTS,
            tolerance_slots: DEFAULT_PHASE_TOLERANCE_SLOTS,
        }
    }

    fn sub_slot_time(g: &SubSlotGrid, slots: u16, sub: u8) -> f64 {
        g.slot_reference_s
            + (f64::from(slots) + g.phase_slots + 0.5 * f64::from(sub)) * g.slot_period_s
    }

    #[test]
    fn the_grid_places_both_sub_slots_of_a_slot() {
        let g = grid();
        for slots in [0u16, 1, 7, 1200] {
            for sub in [0u8, 1] {
                let p = g.locate(sub_slot_time(&g, slots, sub), 4).unwrap();
                assert_eq!(p.slot_number.get(), (SN0 + u32::from(slots)) as u16);
                assert_eq!(p.sub_slot, sub);
                assert_eq!(p.search_slots, 4);
            }
        }
    }

    #[test]
    fn early_window_bursts_use_the_previous_downlink_slot_across_counter_wrap() {
        let g = SubSlotGrid {
            sn0: SlotNumber::new(0).unwrap(),
            ..grid()
        };
        for prior_slots in [1, 2] {
            for sub_slot in [0, 1] {
                let time_s = g.slot_reference_s
                    + (g.phase_slots - f64::from(prior_slots) + 0.5 * f64::from(sub_slot))
                        * g.slot_period_s;
                assert!(time_s >= 0.0);
                let position = g.locate(time_s, 0).unwrap();
                assert_eq!(position.slot_number.get(), SlotNumber::COUNT - prior_slots);
                assert_eq!(position.sub_slot, sub_slot);
            }
        }
    }

    #[test]
    fn the_grid_rejects_an_instant_between_the_two_phases() {
        let g = grid();
        let t = 0.5 * (sub_slot_time(&g, 5, 0) + sub_slot_time(&g, 5, 1));
        assert_eq!(g.locate(t, 4), None);
        let near = sub_slot_time(&g, 5, 1) + 0.03 * g.slot_period_s;
        assert_eq!(g.locate(near, 4).unwrap().sub_slot, 1);
        assert_eq!(g.locate(-1.0, 4), None);
    }

    #[test]
    fn a_frame_counter_source_hands_out_no_slot_window() {
        let source = FrameCounterSlots { grid: grid() };
        let p = source.locate(sub_slot_time(&grid(), 3, 1)).unwrap();
        assert_eq!(p.search_slots, 0);
        assert_eq!(p.slot_number.get(), (SN0 + 3) as u16);
    }

    #[test]
    fn the_slot_window_search_finds_the_scrambling_slot() {
        let sn = SlotNumber::new(17_364).unwrap();
        let octets = [0x06, 0x39, 0x80, 0x6E, 0x13, 0x94, 0, 0, 0, 0, 0];
        let plain: RachPdu = Bits::from_fn(|i| (octets[i / 8] >> (7 - i % 8)) & 1 == 1);
        let scrambled = descramble(&plain, sn);
        for delta in 0..=4u16 {
            for predicted in [sn.wrapping_add(delta), sn.wrapping_add(30_240 - delta)] {
                let position = SubSlotPosition {
                    slot_number: predicted,
                    sub_slot: 0,
                    search_slots: DEFAULT_SLOT_SEARCH,
                };
                assert_eq!(resolve_slot_number(&scrambled, position), sn);
            }
        }
        let far = SubSlotPosition {
            slot_number: sn.wrapping_add(9),
            sub_slot: 0,
            search_slots: DEFAULT_SLOT_SEARCH,
        };
        assert_eq!(resolve_slot_number(&scrambled, far).get(), sn.get() + 9);
    }

    fn burst(slots: u16, sub: u8, reason: u8, reference: u32) -> (f64, Vec<Complex32>) {
        let g = grid();
        let sn = SlotNumber::new(SN0 + u32::from(slots)).unwrap();
        let octets = [
            0x06,
            0x39,
            reason,
            (reference >> 16) as u8,
            (reference >> 8) as u8,
            reference as u8,
            0,
            0,
            0,
            0,
            0,
        ];
        let pdu: RachPdu = Bits::from_fn(|i| (octets[i / 8] >> (7 - i % 8)) & 1 == 1);
        let stu = encode_rach(&pdu, sn).map(f32::from);
        let mut symbols = UplinkReference::sub_slot().symbols();
        write_real_symbols(&mut symbols, &RANDOM_ACCESS_CELLS, &stu);
        write_real_symbols(
            &mut symbols,
            &RANDOM_ACCESS_COLOR_CODE_CELLS,
            &color_code_levels(ColorCode::new(COLOR_CODE).unwrap()).map(f32::from),
        );
        let front_end = SubSlotFrontEnd::new(
            UplinkReference::sub_slot(),
            UplinkBurstConfig::default(),
            SAMPLE_RATE_HZ,
        )
        .unwrap();
        (sub_slot_time(&g, slots, sub), front_end.modulate(&symbols))
    }

    #[test]
    fn the_receiver_decodes_synthetic_bursts_on_the_downlink_grid() {
        let seconds = 0.6;
        let n = (seconds * f64::from(SAMPLE_RATE_HZ)) as usize;
        let mut state = 0x1357_9bdfu32;
        let mut noise = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 - 0.5
        };
        let mut record: Vec<Complex32> = (0..n)
            .map(|_| Complex32::new(1e-3 * noise(), 1e-3 * noise()))
            .collect();
        let span = RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
        let planted = [(6u16, 0u8, 0x80u8, 0x6E_1394u32), (18, 1, 0x00, 0x9A_3055)];
        for (&(slots, sub, reason, reference), offset_hz) in planted.iter().zip([-200.0, 200.0]) {
            let (time_s, waveform) = burst(slots, sub, reason, reference);
            let start = (time_s * f64::from(SAMPLE_RATE_HZ)).round() as usize - span;
            for (i, &v) in waveform.iter().enumerate() {
                let phase = std::f32::consts::TAU * offset_hz * i as f32 / SAMPLE_RATE_HZ as f32;
                record[start + i] += v * Complex32::from_polar(0.3, phase);
            }
        }
        let source = FrameCounterSlots { grid: grid() };
        let config = UplinkConfig {
            burst: UplinkBurstConfig {
                channelizer: dimrs_phy::ChannelizerMethod::FftOverlapSave {
                    fft_len: BURST_OVERLAP_SAVE_FFT,
                },
                ..UplinkConfig::default().burst
            },
            ..UplinkConfig::default()
        };
        let out = UplinkReceiver::new(config.clone())
            .run(&record, SAMPLE_RATE_HZ, &source)
            .unwrap();
        let classified = UplinkReceiver::new(UplinkConfig {
            classify_basic_slots_first: true,
            ..config
        })
        .run(&record, SAMPLE_RATE_HZ, &source)
        .unwrap();
        assert_eq!(classified.bursts, out.bursts);
        assert_eq!(out.summary.bursts, planted.len(), "{:?}", out.summary);
        assert_eq!(out.summary.sub_slot_bursts, [1, 1]);
        assert_eq!(out.summary.crc_valid, planted.len());
        assert_eq!(out.summary.channel_requests, planted.len());
        assert_eq!(out.summary.distinct_random_references, 2);
        let cc = ColorCode::new(COLOR_CODE).unwrap();
        for (burst, &(slots, sub, reason, reference)) in out.bursts.iter().zip(&planted) {
            assert!(burst.color_code_is(cc), "{:?}", burst.color_code);
            assert_eq!(
                burst.slot_number.unwrap().get(),
                (SN0 + u32::from(slots)) as u16
            );
            assert_eq!(burst.position.unwrap().sub_slot, sub);
            let request = burst.channel_request().unwrap();
            assert_eq!(request.setup_reason, SetupReason::from_octet(reason));
            assert_eq!(request.random_reference, reference);
            assert!(burst.sync_score > 0.98, "{burst:?}");
        }
        assert_eq!(
            out.summary.setup_reasons.len(),
            2,
            "{:?}",
            out.summary.setup_reasons
        );
    }

    #[test]
    fn basic_slot_classification_preserves_a_separate_random_access_burst() {
        use dimrs_coding::dcch::{DcchPdu, encode_dcch_ntu};
        let mut record = vec![Complex32::default(); SAMPLE_RATE_HZ as usize / 2];
        let (time_s, waveform) = burst(6, 0, 0x80, 0x6E_1394);
        let at = (time_s * f64::from(SAMPLE_RATE_HZ)).round() as usize
            - RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
        record[at..at + waveform.len()].copy_from_slice(&waveform);
        let receiver = BasicSlotReceiver::new(BasicSlotConfig::default(), SAMPLE_RATE_HZ).unwrap();
        let time_s = grid().instant(12, 0);
        let waveform = receiver.modulate(
            &encode_dcch_ntu(&DcchPdu::default(), SlotNumber::new(SN0 + 12).unwrap()),
            ColorCode::new(COLOR_CODE).unwrap(),
        );
        let at = (time_s * f64::from(SAMPLE_RATE_HZ)).round() as usize
            - receiver.modulate_lead_samples();
        record[at..at + waveform.len()].copy_from_slice(&waveform);
        let source = FrameCounterSlots { grid: grid() };
        let generic = UplinkReceiver::default()
            .run(&record, SAMPLE_RATE_HZ, &source)
            .unwrap();
        let classified = UplinkReceiver::new(UplinkConfig {
            classify_basic_slots_first: true,
            ..UplinkConfig::default()
        })
        .run(&record, SAMPLE_RATE_HZ, &source)
        .unwrap();
        let valid = |output: &UplinkOutput| {
            output
                .bursts
                .iter()
                .filter(|burst| burst.crc_valid)
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(valid(&classified), valid(&generic));
        assert_eq!(classified.summary.channel_requests, 1);
        assert_eq!(classified.basic_slot_scan.as_ref().unwrap().crc_valid(), 1);
        assert_eq!(generic.basic_slot_scan.as_ref().unwrap().crc_valid(), 1);
        assert!(classified.bursts.len() < generic.bursts.len());
    }

    #[test]
    fn traffic_ownership_preserves_separate_access_and_basic_classification_checks_color() {
        struct TrafficSource {
            source: FrameCounterSlots,
            slot: SlotNumber,
            color_code: ColorCode,
        }
        impl UplinkSlotSource for TrafficSource {
            fn grid(&self) -> Option<SubSlotGrid> {
                self.source.grid()
            }
            fn locate(&self, time_s: f64) -> Option<SubSlotPosition> {
                self.source.locate(time_s)
            }
            fn traffic_color_code(&self, slot: SlotNumber) -> Option<ColorCode> {
                (slot == self.slot).then_some(self.color_code)
            }
        }
        let mut record = vec![Complex32::default(); SAMPLE_RATE_HZ as usize / 2];
        let (time_s, waveform) = burst(6, 0, 0x80, 0x6E_1394);
        let at = (time_s * f64::from(SAMPLE_RATE_HZ)).round() as usize
            - RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
        record[at..at + waveform.len()].copy_from_slice(&waveform);
        let receiver = BasicSlotReceiver::new(BasicSlotConfig::default(), SAMPLE_RATE_HZ).unwrap();
        let time_s = grid().instant(12, 0);
        let ntu = std::array::from_fn(|i| if i % 3 == 0 { 3 } else { -3 });
        let waveform = receiver.modulate(&ntu, ColorCode::new(COLOR_CODE).unwrap());
        let at = (time_s * f64::from(SAMPLE_RATE_HZ)).round() as usize
            - receiver.modulate_lead_samples();
        record[at..at + waveform.len()].copy_from_slice(&waveform);
        let mut source = TrafficSource {
            source: FrameCounterSlots { grid: grid() },
            slot: SlotNumber::new(SN0 + 12).unwrap(),
            color_code: ColorCode::new(COLOR_CODE).unwrap(),
        };
        let rx = UplinkReceiver::new(UplinkConfig {
            classify_basic_slots_first: true,
            ..UplinkConfig::default()
        });
        let correct = rx.run(&record, SAMPLE_RATE_HZ, &source).unwrap();
        source.color_code = ColorCode::new((COLOR_CODE + 1) % ColorCode::COUNT).unwrap();
        let wrong_cc = rx.run(&record, SAMPLE_RATE_HZ, &source).unwrap();
        source.color_code = ColorCode::new(COLOR_CODE).unwrap();
        source.slot = source.slot.wrapping_add(1);
        let wrong_slot = rx.run(&record, SAMPLE_RATE_HZ, &source).unwrap();
        assert_eq!(correct.summary.channel_requests, 1);
        assert_eq!(correct.summary.crc_valid, 1);
        assert_eq!(correct.basic_slot_scan.as_ref().unwrap().bursts.len(), 1);
        assert_eq!(correct.basic_slot_scan.as_ref().unwrap().crc_valid(), 0);
        let basic = &correct.basic_slot_scan.as_ref().unwrap().bursts[0];
        assert!(!basic_excludes_random_access(basic, basic.time_s, &source));
        source.slot = SlotNumber::new(SN0 + 12).unwrap();
        source.color_code = ColorCode::new((COLOR_CODE + 1) % ColorCode::COUNT).unwrap();
        assert!(!basic_excludes_random_access(basic, basic.time_s, &source));
        source.color_code = ColorCode::new(COLOR_CODE).unwrap();
        assert!(basic_excludes_random_access(basic, basic.time_s, &source));
        assert!(basic_excludes_random_access(
            basic,
            basic.time_s + grid().slot_period_s / 2.0,
            &source
        ));
        assert!(!basic_excludes_random_access(
            basic,
            basic.time_s + grid().slot_period_s,
            &source
        ));
        assert_eq!(wrong_cc.summary.channel_requests, 1);
        assert_eq!(wrong_slot.summary.channel_requests, 1);
    }

    #[test]
    fn traffic_ownership_excludes_both_access_halves_without_a_complete_basic_slot() {
        struct TrafficSource {
            source: FrameCounterSlots,
            owned: Option<SlotNumber>,
        }
        impl UplinkSlotSource for TrafficSource {
            fn grid(&self) -> Option<SubSlotGrid> {
                self.source.grid()
            }
            fn locate(&self, time_s: f64) -> Option<SubSlotPosition> {
                self.source.locate(time_s)
            }
            fn traffic_color_code(&self, slot: SlotNumber) -> Option<ColorCode> {
                (self.owned == Some(slot)).then_some(ColorCode::new(COLOR_CODE).unwrap())
            }
        }
        for sub_slot in [0, 1] {
            let mut record = vec![Complex32::default(); SAMPLE_RATE_HZ as usize / 2];
            for (slot, half, reference) in [(6, 0, 0x6E_1394), (12, sub_slot, 0x42_1111)] {
                let (time_s, waveform) = burst(slot, half, 0x80, reference);
                let at = (time_s * f64::from(SAMPLE_RATE_HZ)).round() as usize
                    - RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
                record[at..at + waveform.len()].copy_from_slice(&waveform);
            }
            let mut source = TrafficSource {
                source: FrameCounterSlots { grid: grid() },
                owned: Some(SlotNumber::new(SN0 + 12).unwrap()),
            };
            let rx = UplinkReceiver::new(UplinkConfig {
                classify_basic_slots_first: true,
                ..UplinkConfig::default()
            });
            let owned = rx.run(&record, SAMPLE_RATE_HZ, &source).unwrap();
            source.owned = None;
            let free = rx.run(&record, SAMPLE_RATE_HZ, &source).unwrap();
            assert_eq!(owned.summary.crc_valid, 1);
            assert_eq!(owned.summary.channel_requests, 1);
            assert!(owned.basic_slot_scan.unwrap().bursts.is_empty());
            assert_eq!(free.summary.crc_valid, 2);
            assert_eq!(free.summary.channel_requests, 2);
        }
    }

    #[test]
    fn an_idle_record_decodes_to_nothing() {
        let record = vec![Complex32::new(0.0, 0.0); SAMPLE_RATE_HZ as usize / 10];
        let out = UplinkReceiver::default()
            .run(&record, SAMPLE_RATE_HZ, &FrameCounterSlots { grid: grid() })
            .unwrap();
        // The grid scan still runs and still reports what it searched, which is how an empty
        // result is told apart from a scan that never happened.
        assert_eq!(
            out.summary,
            UplinkSummary {
                basic_slot_slots_scanned: 4,
                ..UplinkSummary::default()
            }
        );
        assert!(out.bursts.is_empty());
        assert!(out.basic_slot_scan.expect("the scan ran").bursts.is_empty());
    }

    #[test]
    fn the_downlink_companion_grid_uses_the_measured_symbol_rate() {
        // One slot is 60 symbols, so a 2.5 ppm fast clock shortens it by 37 ns.
        let symbol_rate_hz = 4000.0101;
        let g = SubSlotGrid {
            slot_reference_s: 8.0 / symbol_rate_hz,
            slot_period_s: f64::from(SLOT_SYMBOLS as u32) / symbol_rate_hz,
            sn0: SlotNumber::new(SN0).unwrap(),
            phase_slots: DEFAULT_SUB_SLOT_PHASE_SLOTS,
            tolerance_slots: DEFAULT_PHASE_TOLERANCE_SLOTS,
        };
        assert!((g.slot_period_s - 0.015).abs() < 1e-7);
        let p = g.locate(sub_slot_time(&g, 11_000, 1), 4).unwrap();
        assert_eq!(p.slot_number.get(), ((SN0 + 11_000) % 30_240) as u16);
        assert_eq!(p.sub_slot, 1);
    }
}
