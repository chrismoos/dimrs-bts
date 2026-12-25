//! Known-reference equalizer.
//!
//! The slots are flattened along time per sub-carrier, `X[k][n]` with `n = 60·slot + pos`, and
//! modeled as
//!
//! ```text
//! X[k][n] = c_k(n)·H(n)·s_k(n) + w
//! ```
//!
//! with `H` a fast channel common to the four sub-carriers (phase noise, flat fading, residual
//! CFO) and `c_k` a slow per-sub-carrier gain (timing residue, frequency selectivity, the per-slot
//! rotation epoch). `ref` and `wgt` start as the known symbols with weight 1 and the data cells
//! with weight 0.
//!
//! 1. Initial `c`: at the positions known on all four sub-carriers (sync), `z = X / ref` and
//!    `c_k = Σ z_k·conj(z_0) / Σ |z_0|²`, one constant per sub-carrier.
//! 2. Rounds `0..=dd_rounds`:
//!    1. `a = c·ref`. `H_raw = Σ_k conj(a)·X·wgt / D` with `D = Σ_k |a|²·wgt`, then
//!       `H = G_h(H_raw·D) / G_h(D)`.
//!    2. `zc = X / (ref·H)` on weighted cells, `wc = wgt·|H|²`, `c_k = G_c(zc·wc) / G_c(wc)`.
//!    3. `eq = X / (c·H)`.
//!    4. Except after the last round: `d` is the nearest 16QAM point of `eq`, the data cells take
//!       `ref = d` and `wgt = exp(−|eq − d|² / dd_error_scale)`, the known cells keep theirs.
//! 3. Noise: `refm` is the reference on known cells and the decision of `eq` elsewhere,
//!    `g² = |c·H|²`, `σ² = Σ |eq − refm|²·g² / cells` over the whole batch, and
//!    `nvar = σ² / g²` per complex cell.
//!
//! `G_h` and `G_c` are Gaussian filters with nearest-value edges (σ in symbols, truncated at 4σ).
//! The output is in the STD-32 frame: sync and pilots equal their table values and data lies on
//! the ±1, ±3 grid.
//!
//! This is the batch form over a whole record. `G_c` is centered over ±2400 symbols (0.6 s), so a
//! streaming equalizer needs that look-ahead or a causal gain tracker, and `G_h` needs 10 symbols
//! of look-ahead.

use num_complex::{Complex32, Complex64};

use dimrs_dsp::GaussianFilter;

use crate::PhyError;
use crate::air::{SLOT_SYMBOLS, SUBCARRIERS, Slot, SlotNoiseVar};
use crate::reference::ReferenceSchedule;

const H_RAW_ENERGY_FLOOR: f64 = 1e-12;

const SMOOTHED_WEIGHT_FLOOR: f64 = 1e-9;

const CHANNEL_GAIN_FLOOR: f64 = 1e-9;

const QAM_MAX_LEVEL: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqualizerConfig {
    pub sigma_h_symbols: f64,
    /// σ of the slow per-sub-carrier gain smoother, symbols (600 = 10 slots).
    pub sigma_c_symbols: f64,
    pub dd_rounds: usize,
    /// Scale of the decision reliability weight `exp(−|eq − d|² / scale)`.
    pub dd_error_scale: f64,
}

impl Default for EqualizerConfig {
    fn default() -> Self {
        Self {
            sigma_h_symbols: 2.5,
            sigma_c_symbols: 600.0,
            dd_rounds: 3,
            dd_error_scale: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqSlot {
    pub symbols: Slot,
    pub nvar: SlotNoiseVar,
}

#[derive(Clone, Debug)]
pub struct EqOutput {
    pub slots: Vec<EqSlot>,
    /// Common fast channel `H(n)`, `60·slots` values.
    pub h: Vec<Complex32>,
    /// Slow gain `c_k(n)` per sub-carrier, `60·slots` values each.
    pub c: [Vec<Complex32>; SUBCARRIERS],
    /// Noise variance `σ²` at unit channel gain.
    pub noise_var: f64,
    /// RMS error of the data cells against their 16QAM decisions, relative to the decisions' RMS.
    pub data_evm: f64,
}

pub struct Equalizer {
    config: EqualizerConfig,
    fast: GaussianFilter,
    slow: GaussianFilter,
    x: [Vec<Complex64>; SUBCARRIERS],
    known: [Vec<Option<Complex64>>; SUBCARRIERS],
    reference: [Vec<Complex64>; SUBCARRIERS],
    weight: [Vec<f64>; SUBCARRIERS],
    gain: [Vec<Complex64>; SUBCARRIERS],
    eq: [Vec<Complex64>; SUBCARRIERS],
    h: Vec<Complex64>,
    num: Vec<Complex64>,
    den: Vec<Complex64>,
    smoothed_num: Vec<Complex64>,
    smoothed_den: Vec<Complex64>,
    weights_packed: Vec<Complex64>,
    smoothed_weights: [Vec<Complex64>; SUBCARRIERS / 2],
}

fn empty4<T>() -> [Vec<T>; SUBCARRIERS] {
    std::array::from_fn(|_| Vec::new())
}

/// Nearest 16QAM level of one axis: `clip(2·floor(v / 2) + 1, −3, 3)`.
fn decide_level(v: f64) -> f64 {
    (2.0 * (v / 2.0).floor() + 1.0).clamp(-QAM_MAX_LEVEL, QAM_MAX_LEVEL)
}

pub fn decide_qam(v: Complex64) -> Complex64 {
    Complex64::new(decide_level(v.re), decide_level(v.im))
}

fn to_c64(v: Complex32) -> Complex64 {
    Complex64::new(f64::from(v.re), f64::from(v.im))
}

fn to_c32(v: Complex64) -> Complex32 {
    Complex32::new(v.re as f32, v.im as f32)
}

impl Equalizer {
    pub fn new(config: EqualizerConfig) -> Self {
        Self {
            config,
            fast: GaussianFilter::new(config.sigma_h_symbols),
            slow: GaussianFilter::new(config.sigma_c_symbols),
            x: empty4(),
            known: empty4(),
            reference: empty4(),
            weight: empty4(),
            gain: empty4(),
            eq: empty4(),
            h: Vec::new(),
            num: Vec::new(),
            den: Vec::new(),
            smoothed_num: Vec::new(),
            smoothed_den: Vec::new(),
            weights_packed: Vec::new(),
            smoothed_weights: std::array::from_fn(|_| Vec::new()),
        }
    }

    pub fn config(&self) -> &EqualizerConfig {
        &self.config
    }

    pub fn run<R: ReferenceSchedule + ?Sized>(
        &mut self,
        slots: &[Slot],
        references: &R,
    ) -> Result<EqOutput, PhyError> {
        if slots.is_empty() {
            return Err(PhyError::RecordTooShort {
                stage: "equalizer",
                have: 0,
                need: 1,
                unit: "slots",
            });
        }
        self.load(slots, references);
        self.initial_gain()?;
        for round in 0..=self.config.dd_rounds {
            self.estimate_channel();
            self.estimate_gain();
            self.equalize();
            if round < self.config.dd_rounds {
                self.decision_directed_update();
            }
        }
        Ok(self.output(slots.len()))
    }

    fn load<R: ReferenceSchedule + ?Sized>(&mut self, slots: &[Slot], references: &R) {
        let n = slots.len() * SLOT_SYMBOLS;
        for k in 0..SUBCARRIERS {
            self.x[k].clear();
            self.known[k].clear();
            self.x[k].reserve(n);
            self.known[k].reserve(n);
        }
        for (i, slot) in slots.iter().enumerate() {
            let r = references.reference(i);
            for (k, row) in slot.iter().enumerate() {
                self.x[k].extend(row.iter().map(|&v| to_c64(v)));
                self.known[k].extend((0..SLOT_SYMBOLS).map(|p| r.value(k, p)));
            }
        }
        for k in 0..SUBCARRIERS {
            let zero = Complex64::new(0.0, 0.0);
            self.reference[k].clear();
            self.reference[k].extend(self.known[k].iter().map(|v| v.unwrap_or(zero)));
            self.weight[k].clear();
            self.weight[k].extend(
                self.known[k]
                    .iter()
                    .map(|v| f64::from(u8::from(v.is_some()))),
            );
        }
    }

    fn initial_gain(&mut self) -> Result<(), PhyError> {
        let n = self.x[0].len();
        let mut cross = [Complex64::new(0.0, 0.0); SUBCARRIERS];
        let mut energy = 0.0;
        for i in 0..n {
            let Some(r0) = self.known[0][i] else {
                continue;
            };
            if !(1..SUBCARRIERS).all(|k| self.known[k][i].is_some()) {
                continue;
            }
            let z0 = self.x[0][i] / r0;
            energy += z0.norm_sqr();
            for (k, acc) in cross.iter_mut().enumerate() {
                let rk = self.known[k][i].expect("known on every sub-carrier; checked above");
                *acc += self.x[k][i] / rk * z0.conj();
            }
        }
        if energy <= 0.0 {
            return Err(PhyError::NoCommonReference);
        }
        for (gain, cross) in self.gain.iter_mut().zip(cross) {
            gain.clear();
            gain.resize(n, cross / energy);
        }
        Ok(())
    }

    fn estimate_channel(&mut self) {
        let n = self.x[0].len();
        self.num.clear();
        self.den.clear();
        for i in 0..n {
            let mut num = Complex64::new(0.0, 0.0);
            let mut den = 0.0;
            for k in 0..SUBCARRIERS {
                let w = self.weight[k][i];
                let a = self.gain[k][i] * self.reference[k][i];
                num += a.conj() * self.x[k][i] * w;
                den += a.norm_sqr() * w;
            }
            // `H_raw` divides by `D` floored at `H_RAW_ENERGY_FLOOR`, and the smoother takes `H_raw·D`.
            let h_raw = if den > 0.0 {
                num / den.max(H_RAW_ENERGY_FLOOR)
            } else {
                Complex64::new(0.0, 0.0)
            };
            self.num.push(h_raw * den);
            self.den.push(Complex64::new(den, 0.0));
        }
        self.fast.apply(&self.num, &mut self.smoothed_num);
        self.fast.apply(&self.den, &mut self.smoothed_den);
        self.h.clear();
        self.h.extend(
            self.smoothed_num
                .iter()
                .zip(&self.smoothed_den)
                .map(|(s, d)| s / d.re.max(SMOOTHED_WEIGHT_FLOOR)),
        );
    }

    fn estimate_gain(&mut self) {
        let n = self.x[0].len();
        let mut wc: [Vec<f64>; SUBCARRIERS] = empty4();
        for (k, wc) in wc.iter_mut().enumerate() {
            wc.reserve(n);
            self.num.clear();
            for i in 0..n {
                let w = self.weight[k][i];
                let h = self.h[i];
                let weight = w * h.norm_sqr();
                let zc = if w > 0.0 {
                    self.x[k][i] / (self.reference[k][i] * h)
                } else {
                    Complex64::new(0.0, 0.0)
                };
                self.num.push(zc * weight);
                wc.push(weight);
            }
            self.slow.apply(&self.num, &mut self.smoothed_num);
            std::mem::swap(&mut self.gain[k], &mut self.smoothed_num);
        }
        for pair in 0..SUBCARRIERS / 2 {
            self.slow.apply_real_pair(
                &wc[2 * pair],
                &wc[2 * pair + 1],
                &mut self.weights_packed,
                &mut self.smoothed_weights[pair],
            );
        }
        for k in 0..SUBCARRIERS {
            let packed = &self.smoothed_weights[k / 2];
            for (g, s) in self.gain[k].iter_mut().zip(packed) {
                let w = if k % 2 == 0 { s.re } else { s.im };
                *g /= w.max(SMOOTHED_WEIGHT_FLOOR);
            }
        }
    }

    fn equalize(&mut self) {
        for k in 0..SUBCARRIERS {
            self.eq[k].clear();
            self.eq[k].extend(
                self.x[k]
                    .iter()
                    .zip(&self.gain[k])
                    .zip(&self.h)
                    .map(|((x, c), h)| x / (c * h)),
            );
        }
    }

    fn decision_directed_update(&mut self) {
        let scale = self.config.dd_error_scale;
        for k in 0..SUBCARRIERS {
            for (i, &eq) in self.eq[k].iter().enumerate() {
                if self.known[k][i].is_some() {
                    continue;
                }
                let d = decide_qam(eq);
                self.reference[k][i] = d;
                self.weight[k][i] = (-(eq - d).norm_sqr() / scale).exp();
            }
        }
    }

    fn output(&self, slot_count: usize) -> EqOutput {
        let n = slot_count * SLOT_SYMBOLS;
        let mut residual = 0.0;
        let mut data_err = 0.0;
        let mut data_ref = 0.0;
        for k in 0..SUBCARRIERS {
            for i in 0..n {
                let eq = self.eq[k][i];
                let refm = match self.known[k][i] {
                    Some(r) => r,
                    None => {
                        let d = decide_qam(eq);
                        data_err += (eq - d).norm_sqr();
                        data_ref += d.norm_sqr();
                        d
                    }
                };
                residual += (eq - refm).norm_sqr() * (self.gain[k][i] * self.h[i]).norm_sqr();
            }
        }
        let noise_var = residual / (SUBCARRIERS * n) as f64;
        let mut slots = Vec::with_capacity(slot_count);
        for s in 0..slot_count {
            let mut symbols = [[Complex32::new(0.0, 0.0); SLOT_SYMBOLS]; SUBCARRIERS];
            let mut nvar = [[0.0f32; SLOT_SYMBOLS]; SUBCARRIERS];
            for k in 0..SUBCARRIERS {
                for p in 0..SLOT_SYMBOLS {
                    let i = s * SLOT_SYMBOLS + p;
                    let g2 = (self.gain[k][i] * self.h[i]).norm_sqr();
                    symbols[k][p] = to_c32(self.eq[k][i]);
                    nvar[k][p] = (noise_var / g2.max(CHANNEL_GAIN_FLOOR)) as f32;
                }
            }
            slots.push(EqSlot { symbols, nvar });
        }
        EqOutput {
            slots,
            h: self.h.iter().map(|&v| to_c32(v)).collect(),
            c: std::array::from_fn(|k| self.gain[k].iter().map(|&v| to_c32(v)).collect()),
            noise_var,
            data_evm: if data_ref > 0.0 {
                (data_err / data_ref).sqrt()
            } else {
                0.0
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::KnownSymbols;

    #[test]
    fn decisions_follow_the_16qam_grid() {
        for (v, want) in [
            (0.0, 1.0),
            (-0.01, -1.0),
            (1.99, 1.0),
            (2.0, 3.0),
            (7.5, 3.0),
            (-2.0, -1.0),
            (-2.01, -3.0),
        ] {
            assert_eq!(decide_level(v), want, "{v}");
        }
    }

    /// Random 16QAM slots with the STD-32 reference, through a channel with a slow per-sub gain,
    /// a fast common phase ramp and no noise.
    #[test]
    fn noiseless_channel_is_removed_exactly_enough_to_decide_every_cell() {
        let r = KnownSymbols::std32();
        let mut state = 0x1234_5678u32;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state % 4) as f64 * 2.0 - 3.0
        };
        let slots_tx: Vec<[[Complex64; SLOT_SYMBOLS]; SUBCARRIERS]> = (0..30)
            .map(|_| {
                std::array::from_fn(|k| {
                    std::array::from_fn(|p| r.value(k, p).unwrap_or(Complex64::new(next(), next())))
                })
            })
            .collect();
        let gains = [
            Complex64::new(1.0, 0.0),
            Complex64::from_polar(0.8, 1.0),
            Complex64::from_polar(1.1, -2.0),
            Complex64::from_polar(0.6, 0.5),
        ];
        let rx: Vec<Slot> = slots_tx
            .iter()
            .enumerate()
            .map(|(s, tx)| {
                std::array::from_fn(|k| {
                    std::array::from_fn(|p| {
                        let n = (s * SLOT_SYMBOLS + p) as f64;
                        let h = Complex64::from_polar(
                            0.3,
                            2.0 * std::f64::consts::PI * 20.0 * n / 4000.0,
                        );
                        to_c32(gains[k] * h * tx[k][p])
                    })
                })
            })
            .collect();
        let out = Equalizer::new(EqualizerConfig::default())
            .run(&rx, &r)
            .unwrap();
        assert_eq!(out.slots.len(), 30);
        for (s, tx) in slots_tx.iter().enumerate() {
            for (k, (got_row, tx_row)) in out.slots[s].symbols.iter().zip(tx).enumerate() {
                for (p, (&got, &want)) in got_row.iter().zip(tx_row).enumerate() {
                    let got = to_c64(got);
                    assert_eq!(
                        decide_qam(got),
                        decide_qam(want),
                        "slot {s} sub {k} pos {p}"
                    );
                    assert!((got - want).norm() < 0.2, "slot {s} sub {k} pos {p}: {got}");
                }
            }
        }
        assert!(out.data_evm < 0.02, "{}", out.data_evm);
    }

    #[test]
    fn empty_batch_is_rejected() {
        let mut eq = Equalizer::new(EqualizerConfig::default());
        assert!(matches!(
            eq.run(&[], &KnownSymbols::std32()),
            Err(PhyError::RecordTooShort { .. })
        ));
    }
}
