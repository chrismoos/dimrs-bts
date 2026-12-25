//! Gaussian filter of complex records with nearest-value edges, equal to SciPy's
//! `ndimage.gaussian_filter1d(..., mode="nearest")` (truncate 4σ) applied to the real and
//! imaginary parts separately.
//!
//! The record is extended by `radius` copies of its first and last value, then correlated with
//! the normalized kernel of [`gaussian_kernel`]. Since the kernel is real and symmetric,
//! correlation equals convolution, and filtering `a + jb` filters `a` and `b` independently.
//!
//! Short kernels run directly. Kernels longer than [`DIRECT_MAX_TAPS`] run by FFT overlap-save
//! in f64: frames of `N` extended samples overlap by `taps − 1`, and frame `o` yields the outputs
//! `o .. o + N − taps + 1` from bins `taps − 1 .. N` of the circular convolution. The FFT form
//! differs from the direct sum by rounding only (about 1e-15 of the record's scale).

use std::sync::Arc;

use num_complex::Complex64;
use rustfft::{Fft, FftPlanner};

use crate::smooth::gaussian_kernel;

/// Longest kernel filtered directly. The direct sum costs `taps` multiply-adds per output and
/// overlap-save about `4·log2(N)` per output, so short kernels stay direct.
pub const DIRECT_MAX_TAPS: usize = 64;

/// The overlap-save FFT is the smallest power of two at least this many kernel lengths, so that
/// at least three quarters of each frame is valid output.
const FFT_KERNEL_MULTIPLE: usize = 4;

struct OverlapSave {
    fft_len: usize,
    kernel_freq: Vec<Complex64>,
    forward: Arc<dyn Fft<f64>>,
    inverse: Arc<dyn Fft<f64>>,
    frame: Vec<Complex64>,
    scratch: Vec<Complex64>,
}

pub struct GaussianFilter {
    kernel: Vec<f64>,
    radius: usize,
    overlap_save: Option<OverlapSave>,
}

impl GaussianFilter {
    pub fn new(sigma: f64) -> Self {
        let kernel = gaussian_kernel(sigma);
        let radius = kernel.len() / 2;
        let overlap_save = (kernel.len() > DIRECT_MAX_TAPS).then(|| {
            let fft_len = (FFT_KERNEL_MULTIPLE * kernel.len()).next_power_of_two();
            let mut planner = FftPlanner::<f64>::new();
            let forward = planner.plan_fft_forward(fft_len);
            let inverse = planner.plan_fft_inverse(fft_len);
            let scratch_len = forward
                .get_inplace_scratch_len()
                .max(inverse.get_inplace_scratch_len());
            let mut scratch = vec![Complex64::new(0.0, 0.0); scratch_len];
            let gain = 1.0 / fft_len as f64;
            let mut kernel_freq = vec![Complex64::new(0.0, 0.0); fft_len];
            for (dst, &k) in kernel_freq.iter_mut().zip(&kernel) {
                *dst = Complex64::new(k * gain, 0.0);
            }
            forward.process_with_scratch(&mut kernel_freq, &mut scratch);
            OverlapSave {
                fft_len,
                kernel_freq,
                forward,
                inverse,
                frame: vec![Complex64::new(0.0, 0.0); fft_len],
                scratch,
            }
        });
        Self {
            kernel,
            radius,
            overlap_save,
        }
    }

    pub fn kernel(&self) -> &[f64] {
        &self.kernel
    }

    /// Filters `x` into `out` (cleared, then `x.len()` values).
    pub fn apply(&mut self, x: &[Complex64], out: &mut Vec<Complex64>) {
        out.clear();
        if x.is_empty() {
            return;
        }
        match &mut self.overlap_save {
            None => direct(&self.kernel, self.radius, x, out),
            Some(os) => os.apply(self.radius, self.kernel.len(), x, out),
        }
    }

    pub fn apply_real_pair(
        &mut self,
        a: &[f64],
        b: &[f64],
        packed: &mut Vec<Complex64>,
        filtered: &mut Vec<Complex64>,
    ) {
        assert_eq!(a.len(), b.len(), "paired records differ in length");
        packed.clear();
        packed.extend(a.iter().zip(b).map(|(&re, &im)| Complex64::new(re, im)));
        self.apply(packed, filtered);
    }
}

/// Input sample `i` of the record extended by nearest values, `i` counted from `radius` before
/// sample 0.
fn extended(x: &[Complex64], radius: usize, i: usize) -> Complex64 {
    x[i.saturating_sub(radius).min(x.len() - 1)]
}

fn direct(kernel: &[f64], radius: usize, x: &[Complex64], out: &mut Vec<Complex64>) {
    out.reserve(x.len());
    for i in 0..x.len() {
        let mut acc = Complex64::new(0.0, 0.0);
        for (t, &w) in kernel.iter().enumerate() {
            acc += extended(x, radius, i + t) * w;
        }
        out.push(acc);
    }
}

impl OverlapSave {
    fn apply(&mut self, radius: usize, taps: usize, x: &[Complex64], out: &mut Vec<Complex64>) {
        let valid = self.fft_len - taps + 1;
        out.reserve(x.len());
        let mut start = 0;
        while start < x.len() {
            for (m, v) in self.frame.iter_mut().enumerate() {
                *v = extended(x, radius, start + m);
            }
            self.forward
                .process_with_scratch(&mut self.frame, &mut self.scratch);
            for (v, k) in self.frame.iter_mut().zip(&self.kernel_freq) {
                *v *= k;
            }
            self.inverse
                .process_with_scratch(&mut self.frame, &mut self.scratch);
            let take = valid.min(x.len() - start);
            out.extend_from_slice(&self.frame[taps - 1..taps - 1 + take]);
            start += take;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::smooth::gaussian_filter_nearest;

    fn record(n: usize) -> Vec<Complex64> {
        let mut state = 0x9e37_79b9_u32;
        (0..n)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let a = (state % 1000) as f64 / 100.0 - 5.0;
                Complex64::new(a, (a * 1.7).sin())
            })
            .collect()
    }

    fn assert_matches_real_filters(sigma: f64, x: &[Complex64]) {
        let mut out = Vec::new();
        GaussianFilter::new(sigma).apply(x, &mut out);
        let re: Vec<f64> = x.iter().map(|v| v.re).collect();
        let im: Vec<f64> = x.iter().map(|v| v.im).collect();
        let (mut want_re, mut want_im) = (Vec::new(), Vec::new());
        gaussian_filter_nearest(&re, sigma, &mut want_re);
        gaussian_filter_nearest(&im, sigma, &mut want_im);
        assert_eq!(out.len(), x.len());
        for i in 0..x.len() {
            let err = (out[i] - Complex64::new(want_re[i], want_im[i])).norm();
            assert!(err < 1e-12, "sigma {sigma} n {} i {i}: err {err}", x.len());
        }
    }

    #[test]
    fn direct_and_overlap_save_match_the_scipy_equivalent_filter() {
        for sigma in [1.0, 2.5, 30.0] {
            for n in [1, 7, 500, 5000] {
                assert_matches_real_filters(sigma, &record(n));
            }
        }
    }

    #[test]
    fn real_pair_packing_filters_both_records() {
        let x = record(3000);
        let a: Vec<f64> = x.iter().map(|v| v.re).collect();
        let b: Vec<f64> = x.iter().map(|v| v.im * 3.0).collect();
        let mut f = GaussianFilter::new(40.0);
        let (mut packed, mut out) = (Vec::new(), Vec::new());
        f.apply_real_pair(&a, &b, &mut packed, &mut out);
        let mut want = Vec::new();
        gaussian_filter_nearest(&b, 40.0, &mut want);
        for (o, w) in out.iter().zip(&want) {
            assert!((o.im - w).abs() < 1e-12);
        }
    }
}
