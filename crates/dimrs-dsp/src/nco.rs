//! Phasor numerically controlled oscillator.
//!
//! The oscillator advances a unit phasor by one complex multiply per sample in f64. Every
//! [`REBASE_SAMPLES`] samples the phasor is recomputed from the exact phase `φ₀ + f·n / fs`, so
//! the rounding of the recursion never accumulates and the output tracks
//! `exp(j2π(φ₀ + f·n / fs))` to about 1e-12 rad over any record length.

use std::f64::consts::TAU;

use num_complex::{Complex32, Complex64};

const REBASE_SAMPLES: u32 = 512;

#[derive(Clone, Debug)]
pub struct Nco {
    start_cycles: f64,
    step_cycles: f64,
    samples: u64,
    phasor: Complex64,
    step: Complex64,
    until_rebase: u32,
}

impl Nco {
    pub fn new(freq_hz: f64, sample_rate_hz: f64) -> Self {
        Self::with_phase(freq_hz, sample_rate_hz, 0.0)
    }

    /// Oscillator starting at `phase_cycles` (in cycles, not radians) at sample 0.
    pub fn with_phase(freq_hz: f64, sample_rate_hz: f64, phase_cycles: f64) -> Self {
        let step_cycles = freq_hz / sample_rate_hz;
        let mut nco = Self {
            start_cycles: phase_cycles,
            step_cycles,
            samples: 0,
            phasor: Complex64::new(1.0, 0.0),
            step: Complex64::from_polar(1.0, TAU * step_cycles),
            until_rebase: 0,
        };
        nco.rebase();
        nco
    }

    pub fn sample_index(&self) -> u64 {
        self.samples
    }

    /// Phase of the next sample in cycles, in `[0, 1)`.
    pub fn phase_cycles(&self) -> f64 {
        (self.start_cycles + self.step_cycles * self.samples as f64).rem_euclid(1.0)
    }

    fn rebase(&mut self) {
        self.phasor = Complex64::from_polar(1.0, TAU * self.phase_cycles());
        self.until_rebase = REBASE_SAMPLES;
    }

    #[inline]
    pub fn next_sample(&mut self) -> Complex64 {
        if self.until_rebase == 0 {
            self.rebase();
        }
        let out = self.phasor;
        self.phasor *= self.step;
        self.samples += 1;
        self.until_rebase -= 1;
        out
    }

    /// `out[i] = input[i] · nco` for consecutive samples. `out` is cleared first.
    pub fn mix_into(&mut self, input: &[Complex32], out: &mut Vec<Complex32>) {
        out.clear();
        out.reserve(input.len());
        for &x in input {
            let lo = self.next_sample();
            out.push(Complex32::new(lo.re as f32, lo.im as f32) * x);
        }
    }

    pub fn mix_in_place(&mut self, data: &mut [Complex32]) {
        for x in data {
            let lo = self.next_sample();
            *x *= Complex32::new(lo.re as f32, lo.im as f32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nco_tracks_exact_phase_over_long_records() {
        let (f, fs) = (-6753.81, 100_000.0);
        let mut nco = Nco::with_phase(f, fs, 0.125);
        let mut worst = 0.0f64;
        for n in 0..2_000_000u64 {
            let got = nco.next_sample();
            if n % 997 == 0 {
                let want = Complex64::from_polar(1.0, TAU * (0.125 + f * n as f64 / fs));
                worst = worst.max((got - want).norm());
            }
        }
        assert!(worst < 1e-9, "worst phasor error {worst}");
    }

    #[test]
    fn mix_into_matches_per_sample_product_and_continues_across_blocks() {
        let input: Vec<Complex32> = (0..1000)
            .map(|i| Complex32::new((i as f32 * 0.1).cos(), 0.5))
            .collect();
        let mut whole = Nco::new(1234.5, 100_000.0);
        let mut a = Vec::new();
        whole.mix_into(&input, &mut a);
        let mut split = Nco::new(1234.5, 100_000.0);
        let (mut b, mut tail) = (Vec::new(), Vec::new());
        split.mix_into(&input[..333], &mut b);
        split.mix_into(&input[333..], &mut tail);
        b.extend(tail);
        assert_eq!(a, b);
        assert_eq!(split.sample_index(), 1000);
    }
}
