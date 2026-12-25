//! Symbol sampling with the sub-carrier phase correction.
//!
//! For symbol `k = 0 .. floor(N / 25) − 3`, the instant is `t = 25k + τ(25k)`. Instants outside
//! `0 ≤ t < N − 1` are dropped, so the first kept symbol is not necessarily `k = 0`. Each stream
//! is linearly interpolated at `t` and then rotated by `exp(+j2π f_k τ / F)`.
//!
//! The rotation is needed because the sub-carrier phase is referenced to the symbol instants,
//! not to the receiver's sample grid. Without it the four data grids rotate against each other
//! in proportion to f_k as τ drifts.

use num_complex::{Complex32, Complex64};

use crate::air::{
    SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL, SUBCARRIER_HZ, SUBCARRIERS, Streams, empty_streams,
};
use crate::timing::TimingEstimate;

#[derive(Clone, Debug, Default)]
pub struct Symbols {
    /// `[sub-carrier][symbol]`, all four the same length.
    pub streams: Streams,
    /// Sampling instant of each symbol in matched-filter samples.
    pub instants_samples: Vec<f64>,
}

impl Symbols {
    pub fn len(&self) -> usize {
        self.instants_samples.len()
    }

    pub fn is_empty(&self) -> bool {
        self.instants_samples.is_empty()
    }
}

const TAIL_SYMBOLS_SKIPPED: usize = 2;

pub fn sample_symbols(streams: &Streams, timing: &TimingEstimate) -> Symbols {
    let len = streams.iter().map(Vec::len).min().unwrap_or(0);
    let candidates = (len / SAMPLES_PER_SYMBOL).saturating_sub(TAIL_SYMBOLS_SKIPPED);
    let mut out = Symbols {
        streams: empty_streams(),
        instants_samples: Vec::with_capacity(candidates),
    };
    for s in out.streams.iter_mut() {
        s.reserve(candidates);
    }
    let fs = SAMPLE_RATE_HZ as f64;
    for k in 0..candidates {
        let nominal = (k * SAMPLES_PER_SYMBOL) as f64;
        let tau = timing.tau_at(nominal);
        let t = nominal + tau;
        if !(t >= 0.0 && t < (len - 1) as f64) {
            continue;
        }
        let i0 = t.floor() as usize;
        let frac = t - i0 as f64;
        for sub in 0..SUBCARRIERS {
            let a = streams[sub][i0];
            let b = streams[sub][i0 + 1];
            let v = Complex64::new(a.re as f64, a.im as f64) * (1.0 - frac)
                + Complex64::new(b.re as f64, b.im as f64) * frac;
            let rot =
                Complex64::from_polar(1.0, std::f64::consts::TAU * SUBCARRIER_HZ[sub] * tau / fs);
            let v = v * rot;
            out.streams[sub].push(Complex32::new(v.re as f32, v.im as f32));
        }
        out.instants_samples.push(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estimate(tau: f64) -> TimingEstimate {
        TimingEstimate {
            centers_samples: vec![2500.0, 7500.0],
            tau_samples: vec![tau, tau],
        }
    }

    #[test]
    fn sampler_interpolates_and_rotates_by_the_subcarrier_frequency() {
        let len = 1000;
        let streams: Streams =
            std::array::from_fn(|_| (0..len).map(|n| Complex32::new(n as f32, 0.0)).collect());
        let syms = sample_symbols(&streams, &estimate(0.5));
        assert_eq!(syms.len(), len / SAMPLES_PER_SYMBOL - TAIL_SYMBOLS_SKIPPED);
        assert_eq!(syms.instants_samples[1], 25.5);
        for (sub, f_hz) in SUBCARRIER_HZ.iter().enumerate() {
            let want = Complex64::from_polar(
                25.5,
                std::f64::consts::TAU * f_hz * 0.5 / SAMPLE_RATE_HZ as f64,
            );
            let got = syms.streams[sub][1];
            assert!(
                (got.re as f64 - want.re).abs() < 1e-4 && (got.im as f64 - want.im).abs() < 1e-4
            );
        }
    }

    #[test]
    fn sampler_drops_instants_before_the_first_sample() {
        let streams: Streams = std::array::from_fn(|_| vec![Complex32::new(1.0, 0.0); 500]);
        let syms = sample_symbols(&streams, &estimate(-1.5));
        assert_eq!(
            syms.len(),
            500 / SAMPLES_PER_SYMBOL - TAIL_SYMBOLS_SKIPPED - 1
        );
        assert_eq!(syms.instants_samples[0], 23.5);
    }
}
