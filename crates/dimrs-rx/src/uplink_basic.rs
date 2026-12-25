//! Uplink basic-slot (reserved-access) receiver.
//!
//! A basic slot is 53 symbols in 15 ms holding one 336-RS NTU, against the random-access
//! sub-slot's 20 symbols in 7.5 ms. A mobile sends it once it has been assigned a channel, so the
//! bursts of one channel arrive on a lattice of `interleave` × 15 ms.
//!
//! The instants are known in advance, so the reader visits the lattice points instead of
//! searching for energy. An energy detector sized for a 5 ms sub-slot fragments a 13 ms basic
//! slot.
//!
//! Every burst reports [`BasicSlotBurst::codeword_error`], the fraction of symbols the
//! Viterbi has to change for the run to be a valid rate-1/2 codeword. Near zero means the cell
//! ordering is right and the payload is coded. About a third means it is not, which is what a
//! wrong map and an uncoded payload both look like. A mis-ordered map otherwise reads as a CRC
//! failure, indistinguishable from noise.

use num_complex::Complex32;
use serde::Serialize;

use dimrs_coding::dcch::{
    DCCH_PDU_BITS, DcchPdu, dcch_octets, dcch_sapi, decode_dcch_ntu_block,
    decode_dcch_ntu_block_list, descramble_dcch,
};
use dimrs_coding::interleave::{DCCH_PTU_RS, deinterleave_dcch, deinterleave_tch_voice};
use dimrs_coding::maps::{Axis, Cell, SUBCARRIERS};
use dimrs_coding::maps::{color_code_copies, real_symbol_vars, real_symbols};
use dimrs_coding::trellis;
use dimrs_coding::trellis_order::{OrderError, RecoveredOrder, recover_order};
use dimrs_coding::uplink_map::{
    BASIC_SLOT_POSITIONS, RESERVED_ACCESS_CELLS, RESERVED_ACCESS_COLOR_CODE_CELLS,
    RESERVED_ACCESS_RS, UplinkBurstKind, is_reference_cell,
};
use dimrs_coding::{ColorCode, SlotNumber, Symbols};
use dimrs_l2::{DcchFrame, DcchFrameOutcome, DcchLink};
use dimrs_l3::{DcchL3Message, L3Error};
use dimrs_phy::air::{SAMPLE_RATE_HZ, SLOT_SYMBOLS, SYMBOL_RATE_HZ};
use dimrs_phy::{BurstLock, UplinkBurstConfig, UplinkBurstFrontEnd, UplinkReference};

use crate::RxError;
use crate::uplink::SubSlotGrid;

type BasicSlotFrontEnd = UplinkBurstFrontEnd<BASIC_SLOT_POSITIONS>;
type BasicSlotSymbols = Symbols<BASIC_SLOT_POSITIONS>;

/// NTU RS indices of the steal code (Table 4.2.4.2-2). The spec allows ±3 here only.
pub const STEAL_CODE_RS: [usize; 4] = [0, 1, 334, 335];

/// Instants of one assigned channel's basic slots.
///
/// A channel is an arithmetic progression of slot numbers, `SN mod interleave = offset`, so its
/// bursts land every `interleave` slots. The origin is the instant of the first sync symbol, not
/// the slot boundary: a mobile opens its AGC preamble 25 to 65 µs into the slot and sends its
/// first symbol at t_s = 1625 µs (Tables 3.3-4 and 3.3-6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BasicSlotLattice {
    pub period_s: f64,
    pub origin_s: f64,
}

impl BasicSlotLattice {
    pub fn of_channel(interleave: u8, offset: u8, slot_zero_s: f64) -> Self {
        Self {
            period_s: f64::from(interleave) * SLOT_DURATION_S,
            origin_s: slot_zero_s + f64::from(offset) * SLOT_DURATION_S + FIRST_SYMBOL_S,
        }
    }

    /// Least-squares lattice through burst instants, with its residual in seconds.
    ///
    /// `nominal_period_s` only has to be close enough to assign each instant to the right
    /// lattice point, so the interleave times 15 ms is always good enough.
    pub fn fit(times: &[f64], nominal_period_s: f64) -> Option<(Self, f64)> {
        if times.len() < 2 || nominal_period_s <= 0.0 {
            return None;
        }
        let k: Vec<f64> = times
            .iter()
            .map(|t| ((t - times[0]) / nominal_period_s).round())
            .collect();
        let n = k.len() as f64;
        let (sk, st) = (k.iter().sum::<f64>(), times.iter().sum::<f64>());
        let skk = k.iter().map(|k| k * k).sum::<f64>();
        let skt = k.iter().zip(times).map(|(k, t)| k * t).sum::<f64>();
        let det = n * skk - sk * sk;
        if det.abs() < f64::EPSILON {
            return None;
        }
        let period = (n * skt - sk * st) / det;
        let origin = (st - period * sk) / n;
        let residual = (k
            .iter()
            .zip(times)
            .map(|(k, t)| (t - (period * k + origin)).powi(2))
            .sum::<f64>()
            / n)
            .sqrt();
        Some((
            Self {
                period_s: period,
                origin_s: origin,
            },
            residual,
        ))
    }

    pub fn instant(&self, index: usize) -> f64 {
        self.period_s * index as f64 + self.origin_s
    }

    pub fn points_within(&self, duration_s: f64) -> usize {
        let last = duration_s - BURST_DURATION_S - TRAIL_S;
        if self.period_s <= 0.0 || last < self.origin_s {
            return 0;
        }
        ((last - self.origin_s) / self.period_s).floor() as usize + 1
    }
}

/// First symbol of an uplink burst within its slot, s (t_s of Table 3.3-6).
pub const FIRST_SYMBOL_S: f64 = 0.001_625;
pub const BURST_DURATION_S: f64 = (BASIC_SLOT_POSITIONS - 1) as f64 / SYMBOL_RATE_HZ as f64;
/// Envelope decay after the last symbol, s (t8 of Table 3.3-6).
const TRAIL_S: f64 = 0.000_333;
const SLOT_DURATION_S: f64 = SLOT_SYMBOLS as f64 / SYMBOL_RATE_HZ as f64;

#[derive(Clone, Debug, PartialEq)]
pub struct BasicSlotConfig {
    pub burst: UplinkBurstConfig,
    pub min_sync_score: f64,
    pub decode_lead_ms: f64,
    pub decode_trail_ms: f64,
    /// Gain-tracking bandwidths tried, symbols. `None` is a constant gain over the burst.
    pub gain_sigma_symbols: Vec<Option<f64>>,
    /// Trellis paths CRC-29 may choose among when the single-survivor decode fails. One disables
    /// the retry.
    pub list_lanes: usize,
}

impl Default for BasicSlotConfig {
    fn default() -> Self {
        Self {
            burst: UplinkBurstConfig::default(),
            min_sync_score: 0.85,
            decode_lead_ms: 4.0,
            decode_trail_ms: 4.0,
            gain_sigma_symbols: vec![None, Some(6.0), Some(3.0)],
            list_lanes: dimrs_coding::dcch::DCCH_LIST_LANES,
        }
    }
}

/// How far a symbol run is from being a valid rate-1/2 codeword, per candidate cell ordering.
///
/// Zero is a codeword. Uncoded data sits near 0.33, and so does a codeword read in the wrong
/// order, so a low value is the only evidence that an ordering is right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct CodewordError {
    /// DCCH and TCH data order (STD-32 §4.2.4.2), k = 2 + (i div 4) + 83 (i mod 4).
    pub dcch: f32,
    /// TCH voice order (STD-32 §4.2.4.2), k = 2 + i.
    pub tch_voice: f32,
    /// The rate-3/4 TCM over the NTU's cells, taken as RS pairs in index order.
    ///
    /// The rate-1/2 figures cannot speak for this code and neither can the ordering search,
    /// because its parity chain needs the rate-1/2 structure to grow. Its scale is its own: a TCM codeword
    /// reads 0.00 and random 4-PAM reads about 0.126, against 0.33 for the rate-1/2 code.
    pub tcm: f32,
}

#[derive(Clone, Debug)]
pub struct BasicSlotBurst {
    pub index: usize,
    pub time_s: f64,
    pub sync_score: f64,
    pub carrier_offset_hz: f64,
    pub data_evm: f64,
    /// The two color-code copies, CC0..CC3 and CC4..CC7.
    pub color_code: [ColorCode; 2],
    /// The 336 NTU real symbols in Table 4.2.6.7-2 order.
    pub ntu_rs: Box<[f32; RESERVED_ACCESS_RS]>,
    pub ntu_var: Box<[f32; RESERVED_ACCESS_RS]>,
    /// Every equalized cell of the burst, for [`recover_symbol_map`].
    pub symbols: Box<BasicSlotSymbols>,
    /// T0, T1, T334, T335. Magnitudes other than 3 mean these are not steal-code cells.
    pub steal_code: [f32; 4],
    pub codeword_error: CodewordError,
    /// Whether the NTU decodes to a CRC-29 valid block. The CRC covers the scrambled PDU, so
    /// this is answerable without a slot number.
    pub crc_valid: bool,
    pub metric: Option<f32>,
    pub dcch: Option<DcchPdu>,
    pub frame: Option<DcchFrame>,
}

impl BasicSlotBurst {
    pub fn color_code_is(&self, color_code: ColorCode) -> bool {
        self.color_code == [color_code; 2]
    }

    pub fn steal_code_is_legal(&self) -> bool {
        self.steal_code.iter().all(|r| (r.abs() - 3.0).abs() < 1.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct BasicSlotSummary {
    pub lattice_points: usize,
    pub bursts: usize,
    /// Bursts with an NTU that decodes to a CRC-29 valid block, with or without a slot number.
    pub crc_valid: usize,
    pub dcch_valid: usize,
    pub color_code_agreed: usize,
    pub legal_steal_codes: usize,
    pub median_sync_score: f64,
    pub median_data_evm: f64,
    pub median_codeword_error: CodewordError,
}

impl std::fmt::Display for BasicSlotSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "lattice_points={} bursts={} sync={:.3} evm={:.1}% crc29={}/{} \
             color_code_agreed={}/{} legal_steal={}/{} \
             codeword_err=dcch:{:.3}/voice:{:.3}/tcm:{:.3}",
            self.lattice_points,
            self.bursts,
            self.median_sync_score,
            self.median_data_evm * 100.0,
            self.crc_valid,
            self.bursts,
            self.color_code_agreed,
            self.bursts,
            self.legal_steal_codes,
            self.bursts,
            self.median_codeword_error.dcch,
            self.median_codeword_error.tch_voice,
            self.median_codeword_error.tcm
        )
    }
}

pub struct BasicSlotReceiver {
    config: BasicSlotConfig,
    front_end: BasicSlotFrontEnd,
}

impl BasicSlotReceiver {
    pub fn new(config: BasicSlotConfig, input_rate_hz: u32) -> Result<Self, RxError> {
        if config.gain_sigma_symbols.is_empty() {
            return Err(RxError::InvalidConfig(
                "gain_sigma_symbols needs at least one entry",
            ));
        }
        let front_end =
            BasicSlotFrontEnd::new(UplinkReference::basic_slot(), config.burst, input_rate_hz)?;
        Ok(Self { config, front_end })
    }

    pub fn config(&self) -> &BasicSlotConfig {
        &self.config
    }

    /// Correct a lattice's origin onto the measured first sync symbol.
    ///
    /// A lattice seeded from an energy detector opens at the AGC preamble, about 1.6 ms before
    /// the first symbol, which is four times the lock's own offset search. This sweeps the whole
    /// window on `probes` points and shifts the origin by the median correction, leaving the
    /// period alone. A base station needs none of this: it knows the slot boundary from its own
    /// frame counter, so its origin is that boundary plus `FIRST_SYMBOL_S` exactly.
    pub fn refine_origin(
        &self,
        samples: &[Complex32],
        lattice: BasicSlotLattice,
        probes: usize,
    ) -> Result<Option<BasicSlotLattice>, RxError> {
        let fs = f64::from(self.front_end.input_rate_hz());
        let duration_s = samples.len() as f64 / fs;
        let points = lattice.points_within(duration_s).min(probes);
        let mut corrections = Vec::new();
        let mut scores = Vec::new();
        for index in 0..points {
            let predicted = lattice.instant(index);
            let start = ((predicted - self.config.decode_lead_ms / 1000.0) * fs)
                .round()
                .max(0.0) as usize;
            let start = start.min(samples.len());
            let end = (((predicted + BURST_DURATION_S + self.config.decode_trail_ms / 1000.0) * fs)
                .round()
                .max(0.0) as usize)
                .clamp(start, samples.len());
            if start == end {
                continue;
            }
            let mut baseband = Vec::new();
            self.front_end.prepare(&samples[start..end], &mut baseband);
            let mut best: Option<(f64, usize)> = None;
            for carrier_offset_hz in self.front_end.carrier_offsets() {
                let streams = self.front_end.channelize(&baseband, carrier_offset_hz)?;
                let mut sweep = Vec::new();
                self.front_end.scan(&streams, &mut sweep);
                for (offset, &score) in sweep.iter().enumerate() {
                    if best.is_none_or(|(b, _)| score > b) {
                        best = Some((score, offset));
                    }
                }
            }
            let Some((score, offset)) = best else {
                continue;
            };
            if score < self.config.min_sync_score {
                continue;
            }
            let measured = start as f64 / fs + offset as f64 / f64::from(SAMPLE_RATE_HZ);
            corrections.push(measured - predicted);
            scores.push(score);
        }
        if corrections.is_empty() {
            return Ok(None);
        }
        corrections.sort_by(f64::total_cmp);
        let shift = corrections[corrections.len() / 2];
        Ok(Some(BasicSlotLattice {
            period_s: lattice.period_s,
            origin_s: lattice.origin_s + shift,
        }))
    }

    pub fn read_lattice(
        &self,
        samples: &[Complex32],
        lattice: BasicSlotLattice,
        slot_number: Option<SlotNumber>,
    ) -> Result<Vec<BasicSlotBurst>, RxError> {
        let duration_s = samples.len() as f64 / f64::from(self.front_end.input_rate_hz());
        let mut out = Vec::new();
        for index in 0..lattice.points_within(duration_s) {
            if let Some(burst) =
                self.read_at(samples, lattice.instant(index), index, slot_number)?
            {
                out.push(burst);
            }
        }
        Ok(out)
    }

    pub fn read_at(
        &self,
        samples: &[Complex32],
        time_s: f64,
        index: usize,
        slot_number: Option<SlotNumber>,
    ) -> Result<Option<BasicSlotBurst>, RxError> {
        let fs = f64::from(self.front_end.input_rate_hz());
        let start_s = time_s - self.config.decode_lead_ms / 1000.0;
        let end_s = time_s + BURST_DURATION_S + self.config.decode_trail_ms / 1000.0;
        let start = (start_s * fs).round().max(0.0) as usize;
        let start = start.min(samples.len());
        let end = ((end_s * fs).round().max(0.0) as usize).clamp(start, samples.len());
        let window = &samples[start..end];
        if window.is_empty() {
            return Ok(None);
        }
        let mut baseband = Vec::new();
        self.front_end.prepare(window, &mut baseband);
        let nominal = (time_s - start as f64 / fs) * f64::from(SAMPLE_RATE_HZ);
        if nominal < 0.0 {
            return Ok(None);
        }
        let nominal = nominal.round() as usize;

        let mut best: Option<(BurstLock, BasicSlotSymbols)> = None;
        self.front_end
            .for_each_carrier_offset(&baseband, nominal, |streams, lock| {
                if best.as_ref().is_none_or(|(b, _)| lock.score > b.score) {
                    best = Some((lock, self.front_end.symbols_at(streams, lock.offset)));
                }
            })?;
        let Some((lock, z)) = best else {
            return Ok(None);
        };
        if lock.score < self.config.min_sync_score {
            return Ok(None);
        }

        let mut chosen = None;
        for &sigma in &self.config.gain_sigma_symbols {
            let eq = self.front_end.equalize(&z, sigma);
            if chosen
                .as_ref()
                .is_none_or(|c: &dimrs_phy::UplinkBurstEq<BASIC_SLOT_POSITIONS>| {
                    eq.data_evm < c.data_evm
                })
            {
                chosen = Some(eq);
            }
        }
        let eq = chosen.expect("gain_sigma_symbols is never empty");

        let ntu_rs = Box::new(real_symbols(&eq.symbols, &RESERVED_ACCESS_CELLS));
        let ntu_var = real_symbol_vars(&eq.nvar, &RESERVED_ACCESS_CELLS);
        let color_code = color_code_copies(&real_symbols(
            &eq.symbols,
            &RESERVED_ACCESS_COLOR_CODE_CELLS,
        ));

        // The CRC covers the scrambled PDU, so it is checked without a slot number.
        // A weak burst can put the best path on the wrong codeword by a small margin, and
        // CRC-29 can choose among more paths.
        let block = decode_dcch_ntu_block(&ntu_rs, &ntu_var).or_else(|first| {
            match self.config.list_lanes {
                lanes if lanes > 1 => decode_dcch_ntu_block_list(&ntu_rs, &ntu_var, lanes),
                _ => Err(first),
            }
        });
        let pdu = block.as_ref().ok().and_then(|b| {
            slot_number.map(|sn| {
                let mut bits = b.bits;
                descramble_dcch(&mut bits, sn);
                bits
            })
        });
        let frame = pdu.map(|p| DcchFrame::from_octets(dcch_sapi(&p), dcch_octets(&p)));
        Ok(Some(BasicSlotBurst {
            index,
            time_s,
            sync_score: lock.score,
            carrier_offset_hz: lock.carrier_offset_hz,
            data_evm: eq.data_evm,
            color_code,
            steal_code: std::array::from_fn(|i| ntu_rs[STEAL_CODE_RS[i]]),
            codeword_error: CodewordError {
                dcch: codeword_error(&deinterleave_dcch(&ntu_rs), &deinterleave_dcch(&ntu_var)),
                tch_voice: codeword_error(
                    &deinterleave_tch_voice(&ntu_rs),
                    &deinterleave_tch_voice(&ntu_var),
                ),
                tcm: tcm_codeword_error(&ntu_rs, &ntu_var),
            },
            crc_valid: block.is_ok(),
            metric: block.as_ref().ok().map(|b| b.metric),
            dcch: pdu,
            frame,
            ntu_rs,
            ntu_var: Box::new(ntu_var),
            symbols: Box::new(eq.symbols),
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct BasicSlotProbe {
    pub slots: u16,
    pub time_s: f64,
    pub sync_score: f64,
    pub carrier_offset_hz: f64,
}

#[derive(Clone, Debug, Default)]
pub struct BasicSlotScan {
    pub probes: Vec<BasicSlotProbe>,
    pub bursts: Vec<BasicSlotBurst>,
}

impl BasicSlotScan {
    pub fn max_sync_score(&self) -> f64 {
        self.probes.iter().map(|p| p.sync_score).fold(0.0, f64::max)
    }

    pub fn crc_valid(&self) -> usize {
        self.bursts.iter().filter(|b| b.crc_valid).count()
    }
}

impl std::fmt::Display for BasicSlotScan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "slots_scanned={} basic_slots={} max_sync={:.3} crc29={}/{}",
            self.probes.len(),
            self.bursts.len(),
            self.max_sync_score(),
            self.crc_valid(),
            self.bursts.len()
        )
    }
}

impl BasicSlotReceiver {
    /// Unlike [`Self::read_at`] this reports scores below [`BasicSlotConfig::min_sync_score`]
    /// and skips the decode. A record with no basic slot peaks at the correlator's false-positive
    /// level, not at zero.
    pub fn probe_at(
        &self,
        samples: &[Complex32],
        time_s: f64,
    ) -> Result<Option<BasicSlotProbe>, RxError> {
        let fs = f64::from(self.front_end.input_rate_hz());
        let start_s = time_s - self.config.decode_lead_ms / 1000.0;
        let end_s = time_s + BURST_DURATION_S + self.config.decode_trail_ms / 1000.0;
        let start = ((start_s * fs).round().max(0.0) as usize).min(samples.len());
        let end = ((end_s * fs).round().max(0.0) as usize).clamp(start, samples.len());
        let window = &samples[start..end];
        if window.is_empty() {
            return Ok(None);
        }
        let mut baseband = Vec::new();
        self.front_end.prepare(window, &mut baseband);
        let nominal = (time_s - start as f64 / fs) * f64::from(SAMPLE_RATE_HZ);
        if nominal < 0.0 {
            return Ok(None);
        }
        let nominal = nominal.round() as usize;
        let mut best: Option<BurstLock> = None;
        self.front_end
            .for_each_carrier_offset(&baseband, nominal, |_, lock| {
                if best.as_ref().is_none_or(|b| lock.score > b.score) {
                    best = Some(lock);
                }
            })?;
        Ok(best.map(|lock| BasicSlotProbe {
            slots: 0,
            time_s: start as f64 / fs + lock.offset as f64 / f64::from(SAMPLE_RATE_HZ),
            sync_score: lock.score,
            carrier_offset_hz: lock.carrier_offset_hz,
        }))
    }

    /// Each slot is searched only around its own first-symbol instant, so the cost is one lock
    /// per slot and a hit is already numbered. An energy detector sized for a 5 ms sub-slot
    /// fragments a 13.25 ms burst, and a lattice fit needs a cadence that a few bursts do not
    /// show.
    pub fn scan_slot_grid(
        &self,
        samples: &[Complex32],
        grid: &SubSlotGrid,
        slot_zero: SlotNumber,
    ) -> Result<BasicSlotScan, RxError> {
        let duration_s = samples.len() as f64 / f64::from(self.front_end.input_rate_hz());
        let mut scan = BasicSlotScan::default();
        for slots in 0..grid.slots_within(duration_s) {
            let nominal = grid.instant(slots, 0);
            let Some(mut probe) = self.probe_at(samples, nominal)? else {
                continue;
            };
            probe.slots = slots;
            scan.probes.push(probe);
            if probe.sync_score < self.config.min_sync_score {
                continue;
            }
            let sn = slot_zero.wrapping_add(slots);
            if let Some(burst) = self.read_at(samples, nominal, usize::from(slots), Some(sn))? {
                scan.bursts.push(burst);
            }
        }
        Ok(scan)
    }
}

/// Fraction of symbols the TCM Viterbi has to change for `rs` to be a valid rate-3/4 codeword.
///
/// Consecutive real symbols of the NTU are the two axes of one cell, which is the pair the TCM
/// steps over.
pub fn tcm_codeword_error(rs: &[f32; RESERVED_ACCESS_RS], var: &[f32; RESERVED_ACCESS_RS]) -> f32 {
    const STEPS: usize = RESERVED_ACCESS_RS / 2;
    let pairs: [[f32; 2]; STEPS] = std::array::from_fn(|t| [rs[2 * t], rs[2 * t + 1]]);
    let vars: [[f32; 2]; STEPS] = std::array::from_fn(|t| [var[2 * t], var[2 * t + 1]]);
    let decoded = trellis::tcm::viterbi::<STEPS>(&pairs, &vars);
    let reencoded = trellis::tcm::encode::<STEPS>(&decoded.tribits);
    let changed = (0..STEPS)
        .flat_map(|t| {
            [
                (pairs[t][0], reencoded[t][0]),
                (pairs[t][1], reencoded[t][1]),
            ]
        })
        .filter(|&(r, out)| nearest_level(r) != out)
        .count();
    changed as f32 / RESERVED_ACCESS_RS as f32
}

pub fn codeword_error(rs: &[f32; DCCH_PTU_RS], var: &[f32; DCCH_PTU_RS]) -> f32 {
    let decoded = trellis::viterbi(rs, var);
    let reencoded = trellis::encode(&decoded.bits);
    let changed = rs
        .iter()
        .zip(reencoded)
        .filter(|&(&r, out)| nearest_level(r) != out)
        .count();
    changed as f32 / DCCH_PTU_RS as f32
}

fn nearest_level(r: f32) -> i8 {
    match r {
        r if r < -2.0 => -3,
        r if r < 0.0 => -1,
        r if r < 2.0 => 1,
        _ => 3,
    }
}

pub fn summarize(lattice_points: usize, bursts: &[BasicSlotBurst]) -> BasicSlotSummary {
    let median = |mut v: Vec<f64>| -> f64 {
        if v.is_empty() {
            return 0.0;
        }
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    BasicSlotSummary {
        lattice_points,
        bursts: bursts.len(),
        crc_valid: bursts.iter().filter(|b| b.crc_valid).count(),
        dcch_valid: bursts.iter().filter(|b| b.dcch.is_some()).count(),
        color_code_agreed: bursts
            .iter()
            .filter(|b| b.color_code[0] == b.color_code[1])
            .count(),
        legal_steal_codes: bursts.iter().filter(|b| b.steal_code_is_legal()).count(),
        median_sync_score: median(bursts.iter().map(|b| b.sync_score).collect()),
        median_data_evm: median(bursts.iter().map(|b| b.data_evm).collect()),
        median_codeword_error: CodewordError {
            dcch: median(
                bursts
                    .iter()
                    .map(|b| f64::from(b.codeword_error.dcch))
                    .collect(),
            ) as f32,
            tcm: median(
                bursts
                    .iter()
                    .map(|b| f64::from(b.codeword_error.tcm))
                    .collect(),
            ) as f32,
            tch_voice: median(
                bursts
                    .iter()
                    .map(|b| f64::from(b.codeword_error.tch_voice))
                    .collect(),
            ) as f32,
        },
    }
}

const _: () = assert!(DCCH_PDU_BITS == 291);

/// Every cell that Tables 3.3-3A and 3.3-3C do not use as a reference.
pub fn payload_candidate_cells() -> Vec<Cell> {
    let mut cells = Vec::new();
    for pos in 0..BASIC_SLOT_POSITIONS {
        for sub in 0..SUBCARRIERS {
            if is_reference_cell(UplinkBurstKind::BasicSlot, sub, pos) {
                continue;
            }
            for axis in [Axis::X, Axis::Y] {
                cells.push(Cell {
                    pos: pos as u8,
                    sub: sub as u8,
                    axis,
                });
            }
        }
    }
    cells
}

pub fn payload_groups(bursts: &[BasicSlotBurst], agreement: f64) -> Vec<Vec<usize>> {
    let level =
        |b: &BasicSlotBurst| -> Vec<i8> { b.ntu_rs.iter().map(|&r| nearest_level(r)).collect() };
    let levels: Vec<Vec<i8>> = bursts.iter().map(level).collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..bursts.len() {
        let mut placed = false;
        for group in groups.iter_mut() {
            let same = levels[i]
                .iter()
                .zip(&levels[group[0]])
                .filter(|(a, b)| a == b)
                .count();
            if same as f64 / levels[i].len() as f64 > agreement {
                group.push(i);
                placed = true;
                break;
            }
        }
        if !placed {
            groups.push(vec![i]);
        }
    }
    groups
}

/// Reads the cell ordering out of the signal ([`dimrs_coding::trellis_order`]) instead of assuming
/// Table 4.2.6.7-2. Needs several bursts with different payloads on one channel.
///
/// Each payload group is averaged before its symbols are hard-decided, because one misread
/// symbol in one group breaks the chain the recovery grows.
pub fn recover_symbol_map(
    bursts: &[BasicSlotBurst],
    block_rs: usize,
    tolerance: usize,
) -> Result<RecoveredOrder, OrderError> {
    let cells = payload_candidate_cells();
    let groups = payload_groups(bursts, PAYLOAD_AGREEMENT);
    let words: Vec<Vec<i8>> = groups
        .iter()
        .map(|group| {
            cells
                .iter()
                .map(|cell| {
                    let sum: f32 = group
                        .iter()
                        .map(|&i| real_of(&bursts[i].symbols, *cell))
                        .sum();
                    nearest_level(sum / group.len() as f32)
                })
                .collect()
        })
        .collect();
    recover_order(&words, block_rs, tolerance)
}

fn real_of(symbols: &BasicSlotSymbols, cell: Cell) -> f32 {
    let z = symbols[cell.sub as usize][cell.pos as usize];
    match cell.axis {
        Axis::X => z.re,
        Axis::Y => z.im,
    }
}

const PAYLOAD_AGREEMENT: f64 = 0.95;

#[derive(Clone, Debug)]
pub enum LinkOutcome {
    NoBlock,
    NoPayload,
    Retransmission,
    Segment,
    Message(BasicSlotL3),
    Rejected(String),
}

#[derive(Clone, Debug)]
pub struct BasicSlotL3 {
    pub index: usize,
    pub sapi: u8,
    pub octets: Vec<u8>,
    pub message: Result<DcchL3Message, L3Error>,
}

/// Layer 2 and Layer 3 of one assigned channel's basic slots.
///
/// A Layer 3 message can span several bursts, so a channel keeps one link for as long as it is
/// assigned. An unrecognized message parses as [`dimrs_l3::DcchL3Body::Unknown`] with its name and
/// octets.
#[derive(Default)]
pub struct BasicSlotLink {
    link: DcchLink,
}

impl BasicSlotLink {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, burst: &BasicSlotBurst) -> LinkOutcome {
        let Some(frame) = burst.frame.as_ref() else {
            return LinkOutcome::NoBlock;
        };
        match self.link.push(frame) {
            Ok(DcchFrameOutcome::NoPayload) => LinkOutcome::NoPayload,
            Ok(DcchFrameOutcome::Retransmission) => LinkOutcome::Retransmission,
            Ok(DcchFrameOutcome::Segment) => LinkOutcome::Segment,
            Ok(DcchFrameOutcome::Message(message)) => LinkOutcome::Message(BasicSlotL3 {
                index: burst.index,
                sapi: message.sapi,
                octets: message.octets.to_vec(),
                message: DcchL3Message::parse(message.octets),
            }),
            Err(error) => LinkOutcome::Rejected(error.to_string()),
        }
    }
}

impl BasicSlotReceiver {
    /// The first sync symbol lands [`modulate_lead_samples`] into the result.
    pub fn modulate(
        &self,
        ntu_rs: &[i8; RESERVED_ACCESS_RS],
        color_code: ColorCode,
    ) -> Vec<Complex32> {
        let mut symbols = self.front_end.reference().symbols();
        let mut put = |cell: Cell, level: i8| {
            let z = &mut symbols[cell.sub as usize][cell.pos as usize];
            match cell.axis {
                Axis::X => z.re = f32::from(level),
                Axis::Y => z.im = f32::from(level),
            }
        };
        for (k, cell) in RESERVED_ACCESS_CELLS.iter().enumerate() {
            put(*cell, ntu_rs[k]);
        }
        // The 4 color-code bits twice, -3 for zero and +3 for one.
        for (i, cell) in RESERVED_ACCESS_COLOR_CODE_CELLS.iter().enumerate() {
            let bit = (color_code.get() >> (3 - i % 4)) & 1;
            put(*cell, if bit == 1 { 3 } else { -3 });
        }
        self.front_end.modulate(&symbols)
    }

    pub fn modulate_lead_samples(&self) -> usize {
        dimrs_phy::air::RRC_SPAN_SYMBOLS * dimrs_phy::air::SAMPLES_PER_SYMBOL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receiver_without_a_gain_sigma_is_rejected() {
        let config = BasicSlotConfig {
            gain_sigma_symbols: Vec::new(),
            ..BasicSlotConfig::default()
        };
        assert!(matches!(
            BasicSlotReceiver::new(config, 100_000),
            Err(RxError::InvalidConfig(_))
        ));
    }

    #[test]
    fn a_channel_lattice_steps_by_the_interleave_and_opens_at_the_first_symbol() {
        let l = BasicSlotLattice::of_channel(3, 1, 0.0);
        assert!((l.period_s - 3.0 * SLOT_DURATION_S).abs() < 1e-12);
        assert!((l.origin_s - (SLOT_DURATION_S + FIRST_SYMBOL_S)).abs() < 1e-12);
        assert!((l.instant(2) - l.instant(1) - l.period_s).abs() < 1e-12);
    }

    #[test]
    fn fitting_a_lattice_recovers_the_period_it_was_built_from() {
        let truth = BasicSlotLattice {
            period_s: 0.045_001,
            origin_s: 0.006_4,
        };
        let times: Vec<f64> = (0..50).map(|i| truth.instant(i)).collect();
        let (fit, residual) = BasicSlotLattice::fit(&times, 0.045).expect("fits");
        assert!((fit.period_s - truth.period_s).abs() < 1e-9, "{fit:?}");
        assert!((fit.origin_s - truth.origin_s).abs() < 1e-9, "{fit:?}");
        assert!(residual < 1e-9);
    }

    #[test]
    fn fitting_a_lattice_tolerates_gaps_and_jitter() {
        let truth = BasicSlotLattice {
            period_s: 0.045,
            origin_s: 0.01,
        };
        let times: Vec<f64> = [0, 1, 2, 5, 6, 9, 13, 14]
            .iter()
            .map(|&i| truth.instant(i) + if i % 2 == 0 { 20e-6 } else { -20e-6 })
            .collect();
        let (fit, residual) = BasicSlotLattice::fit(&times, 0.045).expect("fits");
        assert!((fit.period_s - truth.period_s).abs() < 1e-6, "{fit:?}");
        assert!(residual < 30e-6, "{residual}");
    }

    #[test]
    fn a_lattice_only_offers_points_whose_whole_burst_fits() {
        let l = BasicSlotLattice {
            period_s: 0.045,
            origin_s: 0.0,
        };
        assert_eq!(l.points_within(0.0), 0);
        assert_eq!(l.points_within(0.014), 1);
        assert_eq!(l.points_within(0.045), 1);
        assert_eq!(l.points_within(0.060), 2);
    }

    #[test]
    fn a_real_codeword_reads_as_a_codeword_and_random_symbols_do_not() {
        // The last three bits stay zero so the encoder ends in state 0, as the Viterbi assumes.
        let mut bits = dimrs_coding::Bits::<DCCH_PTU_RS>::default();
        let mut x = 1u32;
        for i in 0..DCCH_PTU_RS - 3 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            bits.set(i, (x >> 16) & 1 == 1);
        }
        let coded = trellis::encode(&bits);
        let rs: [f32; DCCH_PTU_RS] = std::array::from_fn(|i| f32::from(coded[i]));
        let var = [0.05f32; DCCH_PTU_RS];
        assert_eq!(codeword_error(&rs, &var), 0.0);

        let scrambled: [f32; DCCH_PTU_RS] = std::array::from_fn(|i| {
            let j = (i * 7 + 3) % DCCH_PTU_RS;
            f32::from(coded[j])
        });
        assert!(codeword_error(&scrambled, &var) > 0.2);
    }

    #[test]
    fn the_steal_code_is_legal_only_at_plus_or_minus_three() {
        let burst = |steal: [f32; 4]| BasicSlotBurst {
            index: 0,
            time_s: 0.0,
            sync_score: 1.0,
            carrier_offset_hz: 0.0,
            data_evm: 0.0,
            color_code: [ColorCode::new(0).unwrap(); 2],
            ntu_rs: Box::new([0.0; RESERVED_ACCESS_RS]),
            ntu_var: Box::new([1.0; RESERVED_ACCESS_RS]),
            symbols: Box::new([[num_complex::Complex32::new(0.0, 0.0); BASIC_SLOT_POSITIONS]; 4]),
            steal_code: steal,
            codeword_error: CodewordError::default(),
            crc_valid: false,
            metric: None,
            dcch: None,
            frame: None,
        };
        assert!(burst([-3.0, 3.0, 3.0, -3.0]).steal_code_is_legal());
        assert!(!burst([1.09, 2.91, 0.98, 3.03]).steal_code_is_legal());
    }
}
