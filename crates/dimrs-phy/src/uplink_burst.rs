//! Front end for one uplink burst.
//!
//! Nothing in the downlink chain's second-scale smoothing survives a 5 ms burst, so the whole
//! chain runs per burst and the channel model is one complex gain per sub-carrier:
//!
//! 1. [`UplinkBurstFrontEnd::prepare`] removes the window's DC and resamples to 100 kS/s,
//!    25 samples per symbol. There is no symbol-clock correction: a few ppm is nanoseconds over
//!    one burst.
//! 2. [`UplinkBurstFrontEnd::channelize`] is the STD-32 §3.3 four-way mixer and RRC with
//!    a trial carrier offset removed first.
//! 3. [`UplinkBurstFrontEnd::scan`] and [`UplinkBurstFrontEnd::score_at`] score a candidate
//!    first-symbol sample position against the known cells:
//!
//!    ```text
//!    score(o) = (1/4) Σ_k |Σ_p conj(R[k,p])·x_k(o + 25p)|
//!                     / sqrt(Σ_p |x_k(o + 25p)|² · Σ_p |R[k,p]|²)
//!    ```
//!
//!    1.0 is a noiseless match. [`UplinkBurstFrontEnd::for_each_carrier_offset`] repeats the lock
//!    over the trial carrier grid, because a mobile that is locked to the base station
//!    still has a small residual offset.
//! 4. [`UplinkBurstFrontEnd::equalize`] fits one complex gain per sub-carrier on the known cells
//!    and refines it decision-directed. A constant gain usually decodes best, and a
//!    Gaussian-tracked gain recovers a few more bursts, so a caller can try several bandwidths
//!    and keep whichever passes CRC.
//!
//! [`UplinkBurstFrontEnd::modulate`] is the matching transmit side, used by loopback tests.

use num_complex::{Complex32, Complex64};

use dimrs_coding::{NoiseVar, Symbols};
use dimrs_dsp::{
    Ratio, RationalResampler, gaussian_filter_nearest_with, gaussian_kernel, resample_poly_with,
    rrc_taps,
};

use crate::PhyError;
use crate::air::{
    RRC_ROLLOFF, RRC_SPAN_SYMBOLS, SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL, SUBCARRIER_HZ, SUBCARRIERS,
    Streams,
};
use crate::equalizer::decide_qam;
use crate::prep::MAX_RESAMPLE_DENOMINATOR;
use crate::subcarrier_bank::{
    ChannelizerMethod, SubcarrierBank, SubcarrierBankConfig, channelize_with,
};
use crate::uplink_reference::UplinkReference;

/// FFT length of the per-burst channelizer. A burst window is a few thousand samples, so the
/// 8000-point default of the record-length channelizer would pad most of every frame.
pub const BURST_OVERLAP_SAVE_FFT: usize = 2000;

const GAIN_FLOOR: f32 = 1e-12;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UplinkBurstConfig {
    pub carrier_offset_center_hz: f64,
    pub carrier_offset_span_hz: f64,
    pub carrier_offset_step_hz: f64,
    /// Samples either side of a nominal first-symbol position searched by the lock.
    pub lock_half_samples: usize,
    pub dd_rounds: usize,
    /// Scale of the decision reliability weight `exp(−|eq − d|² / scale)`.
    pub dd_error_scale: f64,
    pub channelizer: ChannelizerMethod,
}

impl Default for UplinkBurstConfig {
    fn default() -> Self {
        Self {
            carrier_offset_center_hz: 0.0,
            carrier_offset_span_hz: 100.0,
            carrier_offset_step_hz: 5.0,
            lock_half_samples: 40,
            dd_rounds: 3,
            dd_error_scale: 0.5,
            channelizer: ChannelizerMethod::FftOverlapSave {
                fft_len: BURST_OVERLAP_SAVE_FFT,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BurstLock {
    /// Normalized sync-and-pilot correlation, 1.0 for a noiseless match.
    pub score: f64,
    /// First-symbol position in the channelized streams, samples.
    pub offset: usize,
    /// Trial carrier offset that produced this score, Hz.
    pub carrier_offset_hz: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UplinkBurstEq<const N: usize> {
    pub symbols: Symbols<N>,
    pub nvar: NoiseVar<N>,
    pub gain: [[Complex32; N]; SUBCARRIERS],
    /// RMS error of the data cells against their 16QAM decisions, relative to the decisions'
    /// RMS.
    pub data_evm: f64,
}

pub struct UplinkBurstFrontEnd<const N: usize> {
    reference: UplinkReference<N>,
    config: UplinkBurstConfig,
    input_rate_hz: u32,
    /// Known cells per sub-carrier as `(position, conj(reference))`.
    known: [Vec<(usize, Complex32)>; SUBCARRIERS],
    /// `Σ_p |R[k,p]|²` per sub-carrier.
    reference_energy: [f64; SUBCARRIERS],
    taps: Vec<f64>,
    /// Channelizer with no carrier offset, cloned for each trial offset.
    bank: SubcarrierBank,
    /// Resampler to 100 kS/s that has consumed no input, cloned for each window.
    resampler: RationalResampler,
}

impl<const N: usize> UplinkBurstFrontEnd<N> {
    pub fn new(
        reference: UplinkReference<N>,
        config: UplinkBurstConfig,
        input_rate_hz: u32,
    ) -> Result<Self, PhyError> {
        if input_rate_hz == 0 {
            return Err(PhyError::InvalidInputRate {
                rate_hz: input_rate_hz,
            });
        }
        let known = std::array::from_fn(|sub| {
            reference
                .known_cells_of(sub)
                .map(|(pos, v)| (pos, Complex32::new(v.re as f32, -v.im as f32)))
                .collect()
        });
        let reference_energy = std::array::from_fn(|sub| {
            reference
                .known_cells_of(sub)
                .map(|(_, v)| v.norm_sqr())
                .sum()
        });
        let resample = Ratio::limit_denominator(
            u64::from(SAMPLE_RATE_HZ),
            u64::from(input_rate_hz),
            MAX_RESAMPLE_DENOMINATOR,
        );
        Ok(Self {
            reference,
            config,
            input_rate_hz,
            known,
            reference_energy,
            taps: rrc_taps(RRC_ROLLOFF, SAMPLES_PER_SYMBOL, RRC_SPAN_SYMBOLS),
            resampler: RationalResampler::new(resample),
            bank: SubcarrierBank::new(SubcarrierBankConfig {
                cfo_hz: 0.0,
                method: config.channelizer,
            })?,
        })
    }

    pub fn reference(&self) -> &UplinkReference<N> {
        &self.reference
    }

    pub fn config(&self) -> &UplinkBurstConfig {
        &self.config
    }

    pub fn input_rate_hz(&self) -> u32 {
        self.input_rate_hz
    }

    pub fn input_samples(&self, window_s: f64) -> usize {
        (window_s * f64::from(self.input_rate_hz)).round() as usize
    }

    pub fn prepare(&self, window: &[Complex32], out: &mut Vec<Complex32>) {
        let sum = window.iter().fold(Complex64::new(0.0, 0.0), |a, v| {
            a + Complex64::new(f64::from(v.re), f64::from(v.im))
        });
        let mean = sum / window.len().max(1) as f64;
        let centered: Vec<Complex32> = window
            .iter()
            .map(|v| {
                Complex32::new(
                    (f64::from(v.re) - mean.re) as f32,
                    (f64::from(v.im) - mean.im) as f32,
                )
            })
            .collect();
        resample_poly_with(&self.resampler, &centered, out);
    }

    pub fn channelize(
        &self,
        baseband: &[Complex32],
        carrier_offset_hz: f64,
    ) -> Result<Streams, PhyError> {
        Ok(channelize_with(
            self.bank.with_cfo(carrier_offset_hz),
            baseband,
        ))
    }

    fn offset_limit(&self, streams: &Streams) -> usize {
        let len = streams.iter().map(Vec::len).min().unwrap_or(0);
        len.saturating_sub(SAMPLES_PER_SYMBOL * (N - 1))
    }

    /// Normalized correlation at every candidate first-symbol position, as sums of shifted
    /// arrays. `out` gets [`Self::offset_limit`] values.
    pub fn scan(&self, streams: &Streams, out: &mut Vec<f64>) {
        let n = self.offset_limit(streams);
        out.clear();
        out.resize(n, 0.0);
        if n == 0 {
            return;
        }
        let mut num = vec![Complex64::new(0.0, 0.0); n];
        let mut den = vec![0.0f64; n];
        for (sub, stream) in streams.iter().enumerate() {
            num.fill(Complex64::new(0.0, 0.0));
            den.fill(0.0);
            for &(pos, conj_ref) in &self.known[sub] {
                let base = SAMPLES_PER_SYMBOL * pos;
                let x = &stream[base..base + n];
                let r = Complex64::new(f64::from(conj_ref.re), f64::from(conj_ref.im));
                for (o, &v) in x.iter().enumerate() {
                    let v = Complex64::new(f64::from(v.re), f64::from(v.im));
                    num[o] += r * v;
                    den[o] += v.norm_sqr();
                }
            }
            let energy = self.reference_energy[sub];
            for o in 0..n {
                let d = (den[o] * energy).sqrt();
                out[o] += num[o].norm() / d.max(1e-12) / SUBCARRIERS as f64;
            }
        }
    }

    /// Best lock within `half` samples of `offset`, `None` when that window holds no whole
    /// burst.
    pub fn score_at(&self, streams: &Streams, offset: usize, half: usize) -> Option<BurstLock> {
        let limit = self.offset_limit(streams);
        let lo = offset.saturating_sub(half);
        let hi = (offset + half + 1).min(limit);
        if hi <= lo {
            return None;
        }
        let mut best: Option<BurstLock> = None;
        for o in lo..hi {
            let score = self.score_of(streams, o);
            if best.is_none_or(|b| score > b.score) {
                best = Some(BurstLock {
                    score,
                    offset: o,
                    carrier_offset_hz: 0.0,
                });
            }
        }
        best
    }

    fn score_of(&self, streams: &Streams, offset: usize) -> f64 {
        let mut total = 0.0;
        for (sub, stream) in streams.iter().enumerate() {
            let mut num = Complex64::new(0.0, 0.0);
            let mut den = 0.0;
            for &(pos, conj_ref) in &self.known[sub] {
                let v = stream[offset + SAMPLES_PER_SYMBOL * pos];
                let v = Complex64::new(f64::from(v.re), f64::from(v.im));
                num += Complex64::new(f64::from(conj_ref.re), f64::from(conj_ref.im)) * v;
                den += v.norm_sqr();
            }
            let d = (den * self.reference_energy[sub]).sqrt();
            total += num.norm() / d.max(1e-12);
        }
        total / SUBCARRIERS as f64
    }

    pub fn carrier_offsets(&self) -> impl Iterator<Item = f64> + '_ {
        let c = &self.config;
        let points = (2.0 * c.carrier_offset_span_hz / c.carrier_offset_step_hz).floor() as usize;
        (0..=points).map(move |i| {
            c.carrier_offset_center_hz - c.carrier_offset_span_hz
                + i as f64 * c.carrier_offset_step_hz
        })
    }

    /// Channelizes `baseband` once per trial carrier offset and calls `visit` with that
    /// offset's streams and the best lock within [`UplinkBurstConfig::lock_half_samples`] of
    /// `nominal_offset`.
    pub fn for_each_carrier_offset(
        &self,
        baseband: &[Complex32],
        nominal_offset: usize,
        mut visit: impl FnMut(&Streams, BurstLock),
    ) -> Result<(), PhyError> {
        for carrier_offset_hz in self.carrier_offsets() {
            let streams = self.channelize(baseband, carrier_offset_hz)?;
            if let Some(lock) =
                self.score_at(&streams, nominal_offset, self.config.lock_half_samples)
            {
                visit(
                    &streams,
                    BurstLock {
                        carrier_offset_hz,
                        ..lock
                    },
                );
            }
        }
        Ok(())
    }

    pub fn symbols_at(&self, streams: &Streams, offset: usize) -> Symbols<N> {
        std::array::from_fn(|sub| {
            std::array::from_fn(|pos| streams[sub][offset + SAMPLES_PER_SYMBOL * pos])
        })
    }

    /// The gain of sub-carrier k is one constant over the burst when `gain_sigma_symbols` is
    /// `None`, or tracked by Gaussian kernel regression of that bandwidth in symbols. It is
    /// seeded from the known cells and refined over [`UplinkBurstConfig::dd_rounds`]
    /// decision-directed rounds in which decided data joins the reference with weight
    /// `exp(−|e|² / dd_error_scale)`.
    pub fn equalize(&self, z: &Symbols<N>, gain_sigma_symbols: Option<f64>) -> UplinkBurstEq<N> {
        let known: [[bool; N]; SUBCARRIERS] =
            std::array::from_fn(|sub| std::array::from_fn(|pos| self.reference.is_known(sub, pos)));
        let table: [[Complex64; N]; SUBCARRIERS] = std::array::from_fn(|sub| {
            std::array::from_fn(|pos| {
                self.reference
                    .value(sub, pos)
                    .unwrap_or(Complex64::new(0.0, 0.0))
            })
        });
        let x: [[Complex64; N]; SUBCARRIERS] = std::array::from_fn(|sub| {
            std::array::from_fn(|pos| {
                Complex64::new(f64::from(z[sub][pos].re), f64::from(z[sub][pos].im))
            })
        });

        let mut reference = table;
        let mut weight: [[f64; N]; SUBCARRIERS] =
            std::array::from_fn(|sub| std::array::from_fn(|pos| f64::from(known[sub][pos])));
        let mut gain = [[Complex64::new(1.0, 0.0); N]; SUBCARRIERS];
        let mut eq = [[Complex64::new(0.0, 0.0); N]; SUBCARRIERS];
        let mut num_re = Vec::new();
        let mut num_im = Vec::new();
        let mut den = Vec::new();
        let mut smoothed = Vec::new();

        let kernel = gain_sigma_symbols.map(gaussian_kernel);
        for round in 0..=self.config.dd_rounds {
            for sub in 0..SUBCARRIERS {
                match kernel.as_deref() {
                    None => {
                        let mut num = Complex64::new(0.0, 0.0);
                        let mut d = 0.0;
                        for pos in 0..N {
                            let w = weight[sub][pos];
                            num += reference[sub][pos].conj() * x[sub][pos] * w;
                            d += reference[sub][pos].norm_sqr() * w;
                        }
                        let g = num / d.max(1e-12);
                        gain[sub] = [g; N];
                    }
                    Some(kernel) => {
                        num_re.clear();
                        num_im.clear();
                        den.clear();
                        for pos in 0..N {
                            let w = weight[sub][pos];
                            let v = reference[sub][pos].conj() * x[sub][pos] * w;
                            num_re.push(v.re);
                            num_im.push(v.im);
                            den.push(reference[sub][pos].norm_sqr() * w);
                        }
                        gaussian_filter_nearest_with(&num_re, kernel, &mut smoothed);
                        for (pos, &v) in smoothed.iter().enumerate() {
                            gain[sub][pos].re = v;
                        }
                        gaussian_filter_nearest_with(&num_im, kernel, &mut smoothed);
                        for (pos, &v) in smoothed.iter().enumerate() {
                            gain[sub][pos].im = v;
                        }
                        gaussian_filter_nearest_with(&den, kernel, &mut smoothed);
                        for (pos, &v) in smoothed.iter().enumerate() {
                            gain[sub][pos] /= v.max(1e-12);
                        }
                    }
                }
                for pos in 0..N {
                    let g = gain[sub][pos];
                    eq[sub][pos] = if g.norm() > f64::from(GAIN_FLOOR) {
                        x[sub][pos] / g
                    } else {
                        Complex64::new(0.0, 0.0)
                    };
                }
            }
            if round == self.config.dd_rounds {
                break;
            }
            for sub in 0..SUBCARRIERS {
                for pos in 0..N {
                    if known[sub][pos] {
                        continue;
                    }
                    let d = decide_qam(eq[sub][pos]);
                    let err = (eq[sub][pos] - d).norm_sqr();
                    reference[sub][pos] = d;
                    weight[sub][pos] = (-err / self.config.dd_error_scale).exp();
                }
            }
        }

        let mut residual = 0.0;
        let mut data_residual = 0.0;
        let mut data_energy = 0.0;
        let mut data_cells = 0usize;
        for sub in 0..SUBCARRIERS {
            for pos in 0..N {
                let d = if known[sub][pos] {
                    table[sub][pos]
                } else {
                    decide_qam(eq[sub][pos])
                };
                let e = (eq[sub][pos] - d).norm_sqr();
                residual += e;
                if !known[sub][pos] {
                    data_residual += e;
                    data_energy += d.norm_sqr();
                    data_cells += 1;
                }
            }
        }
        let cells = (SUBCARRIERS * N) as f64;
        let noise_var = (residual / cells).max(1e-6);
        let data_evm = if data_cells > 0 && data_energy > 0.0 {
            (data_residual / data_energy).sqrt()
        } else {
            0.0
        };
        UplinkBurstEq {
            symbols: std::array::from_fn(|sub| {
                std::array::from_fn(|pos| {
                    Complex32::new(eq[sub][pos].re as f32, eq[sub][pos].im as f32)
                })
            }),
            nvar: [[noise_var as f32; N]; SUBCARRIERS],
            gain: std::array::from_fn(|sub| {
                std::array::from_fn(|pos| {
                    Complex32::new(gain[sub][pos].re as f32, gain[sub][pos].im as f32)
                })
            }),
            data_evm,
        }
    }

    /// Baseband at 100 kS/s containing `symbols` as one burst, the first sync symbol at sample
    /// `RRC_SPAN_SYMBOLS·25`. The transmit side of the chain above.
    pub fn modulate(&self, symbols: &Symbols<N>) -> Vec<Complex32> {
        let span = RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
        let len = 2 * span + SAMPLES_PER_SYMBOL * N;
        let mut out = vec![Complex64::new(0.0, 0.0); len];
        let fs = f64::from(SAMPLE_RATE_HZ);
        for (sub, row) in symbols.iter().enumerate() {
            for (pos, &symbol) in row.iter().enumerate() {
                let center = span + SAMPLES_PER_SYMBOL * pos;
                let s = Complex64::new(f64::from(symbol.re), f64::from(symbol.im));
                for (tap, &h) in self.taps.iter().enumerate() {
                    let n = center + tap - span;
                    if n >= len {
                        continue;
                    }
                    let phase = std::f64::consts::TAU * SUBCARRIER_HZ[sub] * n as f64 / fs;
                    out[n] += s * h * Complex64::from_polar(1.0, phase);
                }
            }
        }
        out.iter()
            .map(|v| Complex32::new(v.re as f32, v.im as f32))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::maps::write_real_symbols;
    use dimrs_coding::maps::{color_code_copies, color_code_levels, real_symbols};
    use dimrs_coding::rach::{RACH_STU_RS, decode_rach, descramble, encode_rach, pdu_octets};
    use dimrs_coding::uplink_map::{
        RANDOM_ACCESS_CELLS, RANDOM_ACCESS_COLOR_CODE_CELLS, SUBSLOT_POSITIONS,
    };
    use dimrs_coding::{Bits, ColorCode, SlotNumber};

    type SubSlotFrontEnd = UplinkBurstFrontEnd<SUBSLOT_POSITIONS>;

    const SLOT_NUMBER: u32 = 17_364;
    const PDU_OCTETS: [u8; 11] = [0x06, 0x39, 0x80, 0x6E, 0x13, 0x94, 0, 0, 0, 0, 0];

    fn front_end() -> SubSlotFrontEnd {
        SubSlotFrontEnd::new(
            UplinkReference::sub_slot(),
            UplinkBurstConfig::default(),
            SAMPLE_RATE_HZ,
        )
        .unwrap()
    }

    /// One random-access burst holding `PDU_OCTETS` and color code `cc`.
    fn burst_symbols(cc: ColorCode) -> Symbols<SUBSLOT_POSITIONS> {
        let pdu = Bits::from_fn(|i| (PDU_OCTETS[i / 8] >> (7 - i % 8)) & 1 == 1);
        let stu = encode_rach(&pdu, SlotNumber::new(SLOT_NUMBER).unwrap()).map(f32::from);
        let mut symbols = UplinkReference::sub_slot().symbols();
        write_real_symbols(&mut symbols, &RANDOM_ACCESS_CELLS, &stu);
        write_real_symbols(
            &mut symbols,
            &RANDOM_ACCESS_COLOR_CODE_CELLS,
            &color_code_levels(cc).map(f32::from),
        );
        symbols
    }

    /// A record holding one burst at `start`, with noise, a gain and a carrier offset.
    fn record(
        symbols: &Symbols<SUBSLOT_POSITIONS>,
        start: usize,
        total: usize,
        gain: Complex32,
        carrier_offset_hz: f64,
        noise_rms: f32,
    ) -> Vec<Complex32> {
        let fe = front_end();
        let burst = fe.modulate(symbols);
        let mut state = 0x2468_ace0u32;
        let mut noise = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 - 0.5
        };
        let mut x: Vec<Complex32> = (0..total)
            .map(|_| Complex32::new(noise_rms * noise(), noise_rms * noise()))
            .collect();
        for (i, &v) in burst.iter().enumerate() {
            if start + i >= total {
                break;
            }
            let ph = std::f64::consts::TAU * carrier_offset_hz * (start + i) as f64
                / f64::from(SAMPLE_RATE_HZ);
            x[start + i] += v * gain * Complex32::from_polar(1.0, ph as f32);
        }
        x
    }

    #[test]
    fn a_noiseless_burst_scores_one_at_its_first_sync_symbol() {
        let fe = front_end();
        let symbols = burst_symbols(ColorCode::new(4).unwrap());
        let span = RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
        let x = record(&symbols, 300, 2400, Complex32::new(1.0, 0.0), 0.0, 0.0);
        let streams = fe.channelize(&x, 0.0).unwrap();
        let mut scores = Vec::new();
        fe.scan(&streams, &mut scores);
        let best = scores
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap();
        assert_eq!(best.0, 300 + span);
        assert!(*best.1 > 0.999, "{}", best.1);
    }

    #[test]
    fn the_carrier_offset_grid_recovers_the_offset_and_the_payload() {
        let fe = front_end();
        let cc = ColorCode::new(4).unwrap();
        let symbols = burst_symbols(cc);
        let span = RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
        let nominal = 300 + span;
        let x = record(
            &symbols,
            300,
            2400,
            Complex32::from_polar(0.4, 1.1),
            25.0,
            0.05,
        );
        let mut best: Option<(BurstLock, Symbols<SUBSLOT_POSITIONS>)> = None;
        fe.for_each_carrier_offset(&x, nominal, |streams, lock| {
            if best.as_ref().is_none_or(|(b, _)| lock.score > b.score) {
                best = Some((lock, fe.symbols_at(streams, lock.offset)));
            }
        })
        .unwrap();
        let (lock, z) = best.unwrap();
        assert_eq!(lock.carrier_offset_hz, 25.0);
        assert!(lock.score > 0.98, "{lock:?}");
        assert!(lock.offset.abs_diff(nominal) <= 1, "{lock:?}");

        let eq = fe.equalize(&z, None);
        assert!(eq.data_evm < 0.15, "{}", eq.data_evm);
        let cc_rs = real_symbols(&eq.symbols, &RANDOM_ACCESS_COLOR_CODE_CELLS);
        assert_eq!(color_code_copies(&cc_rs), [cc, cc]);

        let rs = real_symbols(&eq.symbols, &RANDOM_ACCESS_CELLS);
        let var = dimrs_coding::maps::real_symbol_vars(&eq.nvar, &RANDOM_ACCESS_CELLS);
        assert_eq!(rs.len(), RACH_STU_RS);
        let decoded = decode_rach(&rs, &var).unwrap();
        let sn = SlotNumber::new(SLOT_NUMBER).unwrap();
        assert_eq!(pdu_octets(&descramble(&decoded.bits, sn)), PDU_OCTETS);
    }

    #[test]
    fn a_gaussian_tracked_gain_follows_a_drifting_phase() {
        let fe = front_end();
        let symbols = burst_symbols(ColorCode::new(4).unwrap());
        let span = RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;
        // 60 Hz is 0.3 of a cycle over the 5 ms burst, more than a constant gain absorbs.
        let x = record(&symbols, 200, 2000, Complex32::new(1.0, 0.0), 60.0, 0.0);
        let streams = fe.channelize(&x, 0.0).unwrap();
        let z = fe.symbols_at(&streams, 200 + span);
        let constant = fe.equalize(&z, None).data_evm;
        let tracked = fe.equalize(&z, Some(3.0)).data_evm;
        assert!(tracked < constant, "{tracked} vs {constant}");
    }

    #[test]
    fn the_carrier_offset_grid_is_the_configured_one() {
        let fe = front_end();
        let grid: Vec<f64> = fe.carrier_offsets().collect();
        assert_eq!(grid.len(), 41);
        assert_eq!(grid[0], -100.0);
        assert_eq!(grid[40], 100.0);
    }

    #[test]
    fn prepare_halves_a_200_khz_window_and_removes_its_dc() {
        let fe = SubSlotFrontEnd::new(
            UplinkReference::sub_slot(),
            UplinkBurstConfig::default(),
            200_000,
        )
        .unwrap();
        let window: Vec<Complex32> = (0..2000)
            .map(|i| Complex32::new(2.0 + (i as f32 * 0.1).sin(), -1.0))
            .collect();
        let mut out = Vec::new();
        fe.prepare(&window, &mut out);
        assert_eq!(out.len(), 1000);
        let mean: Complex32 = out.iter().sum::<Complex32>() / out.len() as f32;
        assert!(mean.norm() < 0.02, "{mean}");
    }
}
