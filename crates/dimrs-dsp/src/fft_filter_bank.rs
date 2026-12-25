//! Frequency-shifted FIR bank by FFT overlap-save: several channels that each mix the input
//! down by their own frequency and apply the same real FIR, sharing one forward FFT per frame.
//!
//! Channel `k` computes the causal convolution
//! `z_k(n) = Σ_i h[i]·x(n − i)·exp(−j2π·s_k·(n − i) / N)`, with `N` the FFT length and `s_k`
//! the channel frequency in whole FFT bins.
//!
//! 1. Frames of `N` inputs overlap by `L − 1` (`L` = number of taps), so each frame yields
//!    `N − L + 1` valid outputs. The first frame starts `L − 1` zeros before sample 0.
//! 2. One forward FFT `X` per frame. Mixing the frame by `exp(−j2π s m / N)` is the circular
//!    shift `X[(q + s) mod N]`, which is exact because `s` is an integer number of bins.
//! 3. Per channel: multiply the shifted spectrum by the FFT of the zero-padded taps, inverse FFT,
//!    keep samples `L − 1 .. N`, and multiply by `exp(−j2π s·n₀ / N)` for the frame start `n₀`,
//!    computed from integers so it has no accumulated phase error.
//!
//! Outputs come out in whole frames, so after `n` inputs a channel holds
//! `floor(n / (N − L + 1))·(N − L + 1)` samples. Feed zeros to flush.

use std::sync::Arc;

use num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

const BIN_TOLERANCE: f64 = 1e-6;

#[derive(Clone, Debug, PartialEq)]
pub enum FftFilterBankError {
    FftTooShort {
        fft_len: usize,
        taps: usize,
    },
    FrequencyOffGrid {
        cycles_per_sample: f64,
        fft_len: usize,
    },
}

impl std::fmt::Display for FftFilterBankError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FftTooShort { fft_len, taps } => {
                write!(f, "FFT length {fft_len} too short for {taps} taps")
            }
            Self::FrequencyOffGrid {
                cycles_per_sample,
                fft_len,
            } => write!(
                f,
                "channel frequency {cycles_per_sample} cycles/sample is not a whole bin at FFT length {fft_len}"
            ),
        }
    }
}

impl std::error::Error for FftFilterBankError {}

#[derive(Clone)]
pub struct FftFilterBank {
    fft_len: usize,
    taps_len: usize,
    taps_freq: Vec<Complex32>,
    shift_bins: Vec<usize>,
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    pending: Vec<Complex32>,
    /// Input index of `pending[0]`, negative for the leading zero history.
    frame_start: i64,
    spectrum: Vec<Complex32>,
    work: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl FftFilterBank {
    /// Each channel frequency is removed from the input, in cycles per sample.
    pub fn new(
        taps: &[f64],
        channel_cycles_per_sample: &[f64],
        fft_len: usize,
    ) -> Result<Self, FftFilterBankError> {
        let taps_len = taps.len();
        if taps_len == 0 || fft_len < taps_len {
            return Err(FftFilterBankError::FftTooShort {
                fft_len,
                taps: taps_len,
            });
        }
        let shift_bins = channel_cycles_per_sample
            .iter()
            .map(|&f| {
                let bins = f * fft_len as f64;
                if (bins - bins.round()).abs() > BIN_TOLERANCE {
                    return Err(FftFilterBankError::FrequencyOffGrid {
                        cycles_per_sample: f,
                        fft_len,
                    });
                }
                Ok((bins.round() as i64).rem_euclid(fft_len as i64) as usize)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut planner = FftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(fft_len);
        let inverse = planner.plan_fft_inverse(fft_len);
        let scratch_len = forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len());
        let mut taps_freq = vec![Complex32::new(0.0, 0.0); fft_len];
        let gain = 1.0 / fft_len as f64;
        for (dst, &t) in taps_freq.iter_mut().zip(taps) {
            *dst = Complex32::new((t * gain) as f32, 0.0);
        }
        let mut scratch = vec![Complex32::new(0.0, 0.0); scratch_len];
        forward.process_with_scratch(&mut taps_freq, &mut scratch);
        Ok(Self {
            fft_len,
            taps_len,
            taps_freq,
            shift_bins,
            forward,
            inverse,
            pending: vec![Complex32::new(0.0, 0.0); taps_len - 1],
            frame_start: -(taps_len as i64 - 1),
            spectrum: vec![Complex32::new(0.0, 0.0); fft_len],
            work: vec![Complex32::new(0.0, 0.0); fft_len],
            scratch,
        })
    }

    pub fn channels(&self) -> usize {
        self.shift_bins.len()
    }

    pub fn frame_outputs(&self) -> usize {
        self.fft_len - self.taps_len + 1
    }

    pub fn process_into(&mut self, input: &[Complex32], outs: &mut [Vec<Complex32>]) {
        assert_eq!(outs.len(), self.channels(), "one output vector per channel");
        self.pending.extend_from_slice(input);
        let valid = self.frame_outputs();
        let n = self.fft_len;
        let mut consumed = 0;
        while self.pending.len() - consumed >= n {
            self.spectrum
                .copy_from_slice(&self.pending[consumed..consumed + n]);
            self.forward
                .process_with_scratch(&mut self.spectrum, &mut self.scratch);
            for (k, out) in outs.iter_mut().enumerate() {
                let shift = self.shift_bins[k];
                for (q, w) in self.work.iter_mut().enumerate() {
                    let src = if q + shift >= n {
                        q + shift - n
                    } else {
                        q + shift
                    };
                    *w = self.spectrum[src] * self.taps_freq[q];
                }
                self.inverse
                    .process_with_scratch(&mut self.work, &mut self.scratch);
                let turns = (shift as i128 * self.frame_start as i128).rem_euclid(n as i128);
                let block_phase = Complex32::from_polar(
                    1.0,
                    (-std::f64::consts::TAU * turns as f64 / n as f64) as f32,
                );
                out.extend(
                    self.work[self.taps_len - 1..]
                        .iter()
                        .map(|v| v * block_phase),
                );
            }
            consumed += valid;
            self.frame_start += valid as i64;
        }
        if consumed > 0 {
            self.pending.copy_within(consumed.., 0);
            self.pending.truncate(self.pending.len() - consumed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fir::ComplexFir;
    use crate::nco::Nco;

    #[test]
    fn filter_bank_matches_mix_then_direct_fir() {
        let taps: Vec<f64> = (0..41)
            .map(|i| (-(i as f64 - 20.0).powi(2) / 50.0).exp() * 0.2)
            .collect();
        let shifts = [-27.0 / 400.0, -9.0 / 400.0, 9.0 / 400.0, 0.0];
        let x: Vec<Complex32> = (0..3000)
            .map(|i| Complex32::new((i as f32 * 0.37).sin(), (i as f32 * 0.071).cos()))
            .collect();
        let mut bank = FftFilterBank::new(&taps, &shifts, 400).unwrap();
        let mut outs = vec![Vec::new(); shifts.len()];
        for chunk in x.chunks(123) {
            bank.process_into(chunk, &mut outs);
        }
        let produced = outs[0].len();
        assert_eq!(produced % bank.frame_outputs(), 0);
        assert!(produced > 2500);
        for (k, &f) in shifts.iter().enumerate() {
            let mut mixed = Vec::new();
            Nco::new(-f, 1.0).mix_into(&x, &mut mixed);
            let mut want = Vec::new();
            ComplexFir::new(&taps).process_into(&mixed, &mut want);
            for (n, (g, w)) in outs[k].iter().zip(&want).enumerate() {
                assert!((g - w).norm() < 1e-5, "channel {k} sample {n}: {g} vs {w}");
            }
        }
    }

    #[test]
    fn filter_bank_rejects_off_grid_frequencies_and_short_ffts() {
        assert!(matches!(
            FftFilterBank::new(&[1.0; 8], &[0.001], 400),
            Err(FftFilterBankError::FrequencyOffGrid { .. })
        ));
        assert!(matches!(
            FftFilterBank::new(&[1.0; 8], &[0.0], 4),
            Err(FftFilterBankError::FftTooShort { .. })
        ));
    }
}
