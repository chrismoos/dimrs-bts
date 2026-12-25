//! One sub-carrier of the downlink modulator (STD-32 §3.3 Fig. 3.3-1).
//!
//! Sub-carrier k transmits
//!
//! ```text
//! y_k(t) = Σ_m Σ_{n=0..59} a_k(m, n) · p(t − t_m − nT) · exp(j2π f_k (t − t_m))
//! ```
//!
//! where `p` is the RRC pulse, `T` = 250 µs and `t_m` is the instant of sync symbol 0 of slot m,
//! so the sub-carrier phase is zero at the first sync symbol of every slot.
//!
//! The mixer commutes with the constant per-slot factor, so the same signal comes out of three
//! steps that stream one slot at a time:
//!
//! 1. Write the 60 symbols of slot m into an impulse train at 25 samples per symbol, each
//!    multiplied by [`slot_phase`], `exp(−j2π f_k t_m)`.
//! 2. Shape the train with the RRC pulse. The filter is causal, so its output lags the impulses
//!    by half the pulse length.
//! 3. Mix by one oscillator at f_k that never restarts, started at the phase that compensates
//!    that lag.
//!
//! Seen through a receiver's continuous mixer, the per-slot factor is a rotation of +90° per slot
//! on sub-carriers 0 and 2 and −90° per slot on 1 and 3, because f_k · 15 ms is −101.25, −33.75,
//! +33.75 and +101.25 cycles. The fractional parts are all multiples of a quarter turn, so the
//! factor repeats every [`SLOT_PHASE_PERIOD`] slots.

use std::f64::consts::TAU;

use num_complex::{Complex32, Complex64};

use dimrs_dsp::{ComplexFir, Nco};
use dimrs_phy::{SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL, SLOT_SYMBOLS, SUBCARRIER_HZ, SYMBOL_RATE_HZ};

pub const SLOT_SAMPLES: usize = SLOT_SYMBOLS * SAMPLES_PER_SYMBOL;

pub const SLOT_PHASE_PERIOD: usize = 4;

fn cycles_per_slot(sub: usize) -> f64 {
    SUBCARRIER_HZ[sub] * SLOT_SYMBOLS as f64 / f64::from(SYMBOL_RATE_HZ)
}

/// The per-slot phase factor `exp(−j2π f_k t_m)` of slot `slot_index` on sub-carrier `sub`.
///
/// It is the inverse of the rotation a receiver applies when it builds its slot tensor
/// (`dimrs_phy::slot_sync`), so a slot modulated with it arrives in the STD-32 frame.
pub fn slot_phase(slot_index: usize, sub: usize) -> Complex32 {
    let turns = (-cycles_per_slot(sub) * slot_index as f64).rem_euclid(1.0);
    let p = Complex64::from_polar(1.0, TAU * turns);
    Complex32::new(p.re as f32, p.im as f32)
}

#[derive(Clone, Debug)]
pub(crate) struct SubcarrierSynth {
    sub: usize,
    impulses: Vec<Complex32>,
    shaped: Vec<Complex32>,
    pulse: ComplexFir,
    mixer: Nco,
}

impl SubcarrierSynth {
    pub(crate) fn new(sub: usize, taps: &[f64], delay_samples: usize) -> Self {
        let fs = f64::from(SAMPLE_RATE_HZ);
        let lag_cycles = (-SUBCARRIER_HZ[sub] * delay_samples as f64 / fs).rem_euclid(1.0);
        Self {
            sub,
            impulses: vec![Complex32::new(0.0, 0.0); SLOT_SAMPLES],
            shaped: Vec::with_capacity(SLOT_SAMPLES),
            pulse: ComplexFir::new(taps),
            mixer: Nco::with_phase(SUBCARRIER_HZ[sub], fs, lag_cycles),
        }
    }

    /// Adds this sub-carrier's contribution to one slot of samples. `out` holds
    /// [`SLOT_SAMPLES`] samples and is accumulated into, so the four sub-carriers sum there.
    pub(crate) fn add_slot(
        &mut self,
        symbols: &[Complex32; SLOT_SYMBOLS],
        slot_index: usize,
        out: &mut [Complex32],
    ) {
        let phase = slot_phase(slot_index % SLOT_PHASE_PERIOD, self.sub);
        self.impulses.fill(Complex32::new(0.0, 0.0));
        for (n, &a) in symbols.iter().enumerate() {
            self.impulses[n * SAMPLES_PER_SYMBOL] = a * phase;
        }
        self.shaped.clear();
        self.pulse.process_into(&self.impulses, &mut self.shaped);
        self.mixer.mix_in_place(&mut self.shaped);
        for (o, &s) in out.iter_mut().zip(&self.shaped) {
            *o += s;
        }
    }
}

#[cfg(test)]
mod tests {
    use dimrs_dsp::rrc_taps;
    use dimrs_phy::SUBCARRIERS;
    use dimrs_phy::slot_sync::slot_rotation;

    use super::*;

    #[test]
    fn slot_phase_turns_a_quarter_per_slot_in_opposite_directions() {
        let j = Complex32::new(0.0, 1.0);
        for (sub, step) in [(0, j), (1, -j), (2, j), (3, -j)] {
            let mut want = Complex32::new(1.0, 0.0);
            for m in 0..SLOT_PHASE_PERIOD + 1 {
                assert!(
                    (slot_phase(m, sub) - want).norm() < 1e-6,
                    "sub {sub} slot {m}: {} vs {want}",
                    slot_phase(m, sub)
                );
                want *= step;
            }
        }
    }

    #[test]
    fn slot_phase_inverts_the_receivers_slot_rotation() {
        for sub in 0..SUBCARRIERS {
            for m in 0..9 {
                let product = slot_phase(m, sub) * slot_rotation(m, sub);
                assert!(
                    (product - Complex32::new(1.0, 0.0)).norm() < 1e-6,
                    "sub {sub} slot {m}: {product}"
                );
            }
        }
    }

    #[test]
    fn slot_phase_repeats_every_four_slots() {
        for sub in 0..SUBCARRIERS {
            for m in 0..13 {
                assert!(
                    (slot_phase(m + SLOT_PHASE_PERIOD, sub) - slot_phase(m, sub)).norm() < 1e-6
                );
            }
        }
    }

    /// One impulse on one sub-carrier reproduces the transmit pulse at the sub-carrier frequency.
    #[test]
    fn a_single_symbol_comes_out_as_the_shaped_tone() {
        let span = 8;
        let taps = rrc_taps(0.2, SAMPLES_PER_SYMBOL, span);
        let delay = span * SAMPLES_PER_SYMBOL;
        let sub = 2;
        let mut synth = SubcarrierSynth::new(sub, &taps, delay);
        let mut symbols = [Complex32::new(0.0, 0.0); SLOT_SYMBOLS];
        symbols[span] = Complex32::new(2.0, 0.0);
        let mut out = vec![Complex32::new(0.0, 0.0); SLOT_SAMPLES];
        synth.add_slot(&symbols, 0, &mut out);

        let peak = 2 * span * SAMPLES_PER_SYMBOL;
        let fs = f64::from(SAMPLE_RATE_HZ);
        for (i, &have) in out.iter().enumerate() {
            let tap = (i as isize - peak as isize) + delay as isize;
            let want = if (0..taps.len() as isize).contains(&tap) {
                let t = (i as f64 - delay as f64) / fs;
                Complex64::from_polar(2.0 * taps[tap as usize], TAU * SUBCARRIER_HZ[sub] * t)
            } else {
                Complex64::new(0.0, 0.0)
            };
            let got = Complex64::new(f64::from(have.re), f64::from(have.im));
            assert!((got - want).norm() < 1e-5, "sample {i}: {got} vs {want}");
        }
    }

    #[test]
    fn the_pulse_tail_carries_into_the_next_slot() {
        let taps = rrc_taps(0.2, SAMPLES_PER_SYMBOL, 8);
        let mut synth = SubcarrierSynth::new(0, &taps, 8 * SAMPLES_PER_SYMBOL);
        let mut symbols = [Complex32::new(0.0, 0.0); SLOT_SYMBOLS];
        symbols[SLOT_SYMBOLS - 1] = Complex32::new(3.0, 3.0);
        let mut first = vec![Complex32::new(0.0, 0.0); SLOT_SAMPLES];
        synth.add_slot(&symbols, 0, &mut first);
        let mut second = vec![Complex32::new(0.0, 0.0); SLOT_SAMPLES];
        synth.add_slot(&[Complex32::new(0.0, 0.0); SLOT_SYMBOLS], 1, &mut second);
        let tail: f32 = second.iter().map(|v| v.norm_sqr()).sum();
        assert!(tail > 1.0, "last symbol left no tail: {tail}");
    }
}
