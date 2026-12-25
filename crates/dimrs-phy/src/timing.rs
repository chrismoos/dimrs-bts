//! Squarer symbol-timing estimate.
//!
//! 1. `p(n) = Σ_k |x_k(n)|²` over the four matched-filter streams.
//! 2. Blocks of 200 symbols (5000 samples): `c_b = Σ_i p(5000b + i)·e^{−j2π i / 25}`.
//! 3. Smooth with a centered box of `w = min(21, n_blocks | 1)` blocks (about 1.05 s), zero
//!    beyond the record.
//! 4. `τ_b = −unwrap(arg c'_b) / 2π · 25` samples at block centers `(b + 0.5)·5000`, plus the
//!    configured constant offset.
//!
//! The centered smoother needs about 0.5 s of look-ahead. A streaming receiver replaces it with
//! a tracking loop.

use num_complex::Complex64;

use dimrs_dsp::{box_sum_same, interp, unwrap_in_place};

use crate::PhyError;
use crate::air::{SAMPLES_PER_SYMBOL, Streams};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimingConfig {
    pub block_symbols: usize,
    pub smooth_blocks: usize,
    /// Constant added to every τ, samples.
    pub offset_samples: f64,
}

impl Default for TimingConfig {
    fn default() -> Self {
        Self {
            block_symbols: 200,
            smooth_blocks: 21,
            offset_samples: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimingEstimate {
    pub centers_samples: Vec<f64>,
    pub tau_samples: Vec<f64>,
}

impl TimingEstimate {
    /// τ at `sample`, linear between centers and held beyond the first and last.
    pub fn tau_at(&self, sample: f64) -> f64 {
        interp(sample, &self.centers_samples, &self.tau_samples)
    }
}

#[derive(Clone, Debug, Default)]
pub struct TimingTrack {
    config: TimingConfig,
    blocks: Vec<Complex64>,
    smoothed: Vec<Complex64>,
}

impl TimingTrack {
    pub fn new(config: TimingConfig) -> Self {
        Self {
            config,
            blocks: Vec::new(),
            smoothed: Vec::new(),
        }
    }

    pub fn estimate(&mut self, streams: &Streams) -> Result<TimingEstimate, PhyError> {
        let len = streams.iter().map(Vec::len).min().unwrap_or(0);
        let block = self.config.block_symbols * SAMPLES_PER_SYMBOL;
        let n_blocks = len / block;
        if n_blocks == 0 {
            return Err(PhyError::RecordTooShort {
                stage: "timing",
                have: len,
                need: block,
                unit: "samples",
            });
        }
        let line: Vec<Complex64> = (0..SAMPLES_PER_SYMBOL)
            .map(|i| {
                Complex64::from_polar(
                    1.0,
                    -std::f64::consts::TAU * i as f64 / SAMPLES_PER_SYMBOL as f64,
                )
            })
            .collect();
        self.blocks.clear();
        for b in 0..n_blocks {
            let mut acc = Complex64::new(0.0, 0.0);
            for i in 0..block {
                let n = b * block + i;
                let p: f32 = streams.iter().map(|s| s[n].norm_sqr()).sum();
                acc += line[i % SAMPLES_PER_SYMBOL] * p as f64;
            }
            self.blocks.push(acc);
        }
        let width = if self.config.smooth_blocks > 1 && n_blocks > 1 {
            self.config.smooth_blocks.min(n_blocks | 1)
        } else {
            1
        };
        box_sum_same(&self.blocks, width, &mut self.smoothed);
        let mut tau: Vec<f64> = self.smoothed.iter().map(|c| c.arg()).collect();
        unwrap_in_place(&mut tau);
        for t in &mut tau {
            *t = -*t / std::f64::consts::TAU * SAMPLES_PER_SYMBOL as f64
                + self.config.offset_samples;
        }
        let centers = (0..n_blocks)
            .map(|b| (b as f64 + 0.5) * block as f64)
            .collect();
        Ok(TimingEstimate {
            centers_samples: centers,
            tau_samples: tau,
        })
    }
}

#[cfg(test)]
mod tests {
    use num_complex::Complex32;

    use super::*;
    use crate::air::empty_streams;

    /// Streams with a power peak once per symbol at sample offset `peak` within the symbol.
    fn pulsed_streams(len: usize, peak: f64) -> Streams {
        let mut s = empty_streams();
        for n in 0..len {
            let ph = std::f64::consts::TAU * (n as f64 - peak) / SAMPLES_PER_SYMBOL as f64;
            let amp = (1.0 + 0.5 * ph.cos()).sqrt() as f32;
            for stream in s.iter_mut() {
                stream.push(Complex32::new(amp, 0.0));
            }
        }
        s
    }

    #[test]
    fn timing_recovers_a_constant_symbol_phase() {
        let streams = pulsed_streams(60_000, 3.25);
        let est = TimingTrack::new(TimingConfig::default())
            .estimate(&streams)
            .unwrap();
        assert_eq!(est.centers_samples.len(), 12);
        assert_eq!(est.centers_samples[0], 2500.0);
        for &t in &est.tau_samples {
            assert!((t - 3.25).abs() < 1e-6, "{t}");
        }
        assert!((est.tau_at(-100.0) - 3.25).abs() < 1e-6);
    }

    #[test]
    fn timing_offset_is_added_to_every_block() {
        let streams = pulsed_streams(20_000, 0.0);
        let est = TimingTrack::new(TimingConfig {
            offset_samples: 9.0,
            ..TimingConfig::default()
        })
        .estimate(&streams)
        .unwrap();
        assert!(est.tau_samples.iter().all(|&t| (t - 9.0).abs() < 1e-6));
    }

    #[test]
    fn timing_needs_one_whole_block() {
        let streams = pulsed_streams(4999, 0.0);
        assert!(matches!(
            TimingTrack::new(TimingConfig::default()).estimate(&streams),
            Err(PhyError::RecordTooShort { .. })
        ));
    }
}
