//! Two-sided Welch power spectral density, SciPy `signal.welch` defaults for complex input.
//!
//! 1. Segments of `nperseg` samples, 50 % overlap (`noverlap = nperseg / 2`), only whole
//!    segments. A record shorter than `nperseg` is one segment of its own length.
//! 2. Each segment has its mean removed (`detrend="constant"`) and is multiplied by a periodic
//!    Hann window.
//! 3. `|FFT|²·scale` with `scale = 1 / (fs·Σw²)` (`scaling="density"`), averaged over segments.
//! 4. Bins are returned in ascending frequency, `−fs/2 … +fs/2 − fs/n` (the `fftshift` order).

use std::f64::consts::TAU;

use num_complex::{Complex32, Complex64};
use rustfft::FftPlanner;

#[derive(Clone, Debug, PartialEq)]
pub struct Psd {
    pub freqs_hz: Vec<f64>,
    /// Power spectral density per bin (units²/Hz).
    pub density: Vec<f64>,
}

impl Psd {
    pub fn bin_hz(&self) -> f64 {
        match self.freqs_hz.as_slice() {
            [a, b, ..] => b - a,
            _ => 0.0,
        }
    }
}

/// Periodic Hann window (`scipy.signal.get_window("hann", n)`).
pub fn hann_periodic(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / n as f64).cos())
        .collect()
}

pub fn welch_psd(x: &[Complex32], fs_hz: f64, nperseg: usize) -> Psd {
    let nperseg = nperseg.min(x.len()).max(1);
    let step = nperseg - nperseg / 2;
    let window = hann_periodic(nperseg);
    let win_energy: f64 = window.iter().map(|w| w * w).sum();
    let scale = 1.0 / (fs_hz * win_energy);
    let fft = FftPlanner::<f64>::new().plan_fft_forward(nperseg);
    let mut buf = vec![Complex64::new(0.0, 0.0); nperseg];
    let mut acc = vec![0.0f64; nperseg];
    let segments = if x.len() < nperseg {
        0
    } else {
        (x.len() - nperseg) / step + 1
    };
    for s in 0..segments {
        let seg = &x[s * step..s * step + nperseg];
        let mean = seg.iter().fold(Complex64::new(0.0, 0.0), |a, v| {
            a + Complex64::new(v.re as f64, v.im as f64)
        }) / nperseg as f64;
        for ((b, v), w) in buf.iter_mut().zip(seg).zip(&window) {
            *b = (Complex64::new(v.re as f64, v.im as f64) - mean) * w;
        }
        fft.process(&mut buf);
        for (a, b) in acc.iter_mut().zip(&buf) {
            *a += b.norm_sqr();
        }
    }
    let norm = scale / segments.max(1) as f64;
    let half = nperseg / 2;
    let shift = nperseg - half;
    let mut density = Vec::with_capacity(nperseg);
    let mut freqs_hz = Vec::with_capacity(nperseg);
    let bin = fs_hz / nperseg as f64;
    for i in 0..nperseg {
        let k = (i + half) % nperseg;
        density.push(acc[k] * norm);
        let signed = if k >= shift {
            k as f64 - nperseg as f64
        } else {
            k as f64
        };
        freqs_hz.push(signed * bin);
    }
    Psd { freqs_hz, density }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welch_places_a_tone_in_its_bin_with_scipy_frequency_order() {
        let fs = 1000.0;
        let x: Vec<Complex32> = (0..4096)
            .map(|n| Complex32::from_polar(1.0, (TAU * 125.0 * n as f64 / fs) as f32))
            .collect();
        let psd = welch_psd(&x, fs, 256);
        assert_eq!(psd.freqs_hz.len(), 256);
        assert_eq!(psd.freqs_hz[0], -500.0);
        assert_eq!(psd.freqs_hz[128], 0.0);
        let peak = (0..256)
            .max_by(|&a, &b| psd.density[a].total_cmp(&psd.density[b]))
            .unwrap();
        assert_eq!(psd.freqs_hz[peak], 125.0);
        // Integrated density equals the tone power (Parseval with density scaling).
        let total: f64 = psd.density.iter().sum::<f64>() * psd.bin_hz();
        assert!((total - 1.0).abs() < 0.02, "{total}");
    }

    #[test]
    fn welch_matches_scipy_on_a_small_record() {
        // scipy.signal.welch(x, 8.0, nperseg=8, return_onesided=False) with
        // x = exp(0.7j*n) + 0.3*n/20 for n in 0..20, fftshifted.
        let x: Vec<Complex32> = (0..20)
            .map(|n| {
                Complex32::from_polar(1.0, 0.7 * n as f32)
                    + Complex32::new(0.3 * n as f32 / 20.0, 0.0)
            })
            .collect();
        let psd = welch_psd(&x, 8.0, 8);
        let want = [
            6.166_991_949_669_707e-6,
            3.668_178_133_889_602e-7,
            2.015_653_808_327_262_5e-5,
            0.001_353_417_856_421_006_1,
            0.146_221_725_929_303_08,
            0.584_709_585_302_792_9,
            0.117_362_960_255_086_68,
            1.361_599_674_461_178_5e-4,
        ];
        for (g, w) in psd.density.iter().zip(want) {
            // The input is built in f32 here and in f64 in SciPy, worth about 3e-8 per bin.
            assert!((g - w).abs() < 1e-7, "{:?}", psd.density);
        }
    }
}
