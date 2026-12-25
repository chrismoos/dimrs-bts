//! Stateful FIR filters with real taps, for real and complex samples.
//!
//! Block form: the retained history (`len − 1` samples) and the new block sit contiguously in a
//! split real/imaginary staging buffer, so every output is one contiguous SIMD dot product (see
//! `simd`). Mirrored taps fold to `half[i]·(x[i] + x[len − 1 − i])`, which halves the multiplies.
//! Output `n` is the causal convolution `Σ_i h[i]·x[n − i]` with zero history before the first
//! sample. The staging buffers grow to the largest block seen and are reused afterwards, so the
//! steady state does not allocate.

use num_complex::Complex32;

use crate::simd::{dot, dot_re_im, folded_dot_re_im};

#[derive(Clone, Debug)]
enum Kernel {
    /// Taps reversed, so output `j` is `dot(reversed, window[j..j + len])`.
    General {
        reversed: Vec<f32>,
    },
    Folded {
        half: Vec<f32>,
        center: Option<f32>,
    },
}

impl Kernel {
    fn new(taps: &[f64], allow_fold: bool) -> Self {
        assert!(!taps.is_empty(), "FIR needs at least one tap");
        let taps: Vec<f32> = taps.iter().map(|&t| t as f32).collect();
        let len = taps.len();
        let mirrored = (0..len / 2).all(|i| taps[i] == taps[len - 1 - i]);
        if allow_fold && mirrored && len >= 2 {
            Kernel::Folded {
                half: taps[..len / 2].to_vec(),
                center: (len % 2 == 1).then(|| taps[len / 2]),
            }
        } else {
            Kernel::General {
                reversed: taps.iter().rev().copied().collect(),
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct ComplexFir {
    kernel: Kernel,
    len: usize,
    stage_re: Vec<f32>,
    stage_im: Vec<f32>,
}

impl ComplexFir {
    pub fn new(taps: &[f64]) -> Self {
        Self::build(taps, true)
    }

    pub fn unfolded(taps: &[f64]) -> Self {
        Self::build(taps, false)
    }

    fn build(taps: &[f64], allow_fold: bool) -> Self {
        let len = taps.len();
        Self {
            kernel: Kernel::new(taps, allow_fold),
            len,
            stage_re: vec![0.0; len - 1],
            stage_im: vec![0.0; len - 1],
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn is_folded(&self) -> bool {
        matches!(self.kernel, Kernel::Folded { .. })
    }

    pub fn reset(&mut self) {
        self.stage_re.clear();
        self.stage_im.clear();
        self.stage_re.resize(self.len - 1, 0.0);
        self.stage_im.resize(self.len - 1, 0.0);
    }

    /// Filter `input` and append exactly `input.len()` outputs to `out` (not cleared).
    pub fn process_into(&mut self, input: &[Complex32], out: &mut Vec<Complex32>) {
        if input.is_empty() {
            return;
        }
        for x in input {
            self.stage_re.push(x.re);
            self.stage_im.push(x.im);
        }
        out.reserve(input.len());
        let len = self.len;
        match &self.kernel {
            Kernel::General { reversed } => {
                for j in 0..input.len() {
                    let (re, im) = dot_re_im(
                        reversed,
                        &self.stage_re[j..j + len],
                        &self.stage_im[j..j + len],
                    );
                    out.push(Complex32::new(re, im));
                }
            }
            Kernel::Folded { half, center } => {
                let mid = len / 2;
                for j in 0..input.len() {
                    let re = &self.stage_re[j..j + len];
                    let im = &self.stage_im[j..j + len];
                    let (mut acc_re, mut acc_im) = folded_dot_re_im(half, re, im, len - 1);
                    if let Some(c) = center {
                        acc_re += re[mid] * c;
                        acc_im += im[mid] * c;
                    }
                    out.push(Complex32::new(acc_re, acc_im));
                }
            }
        }
        let keep_from = self.stage_re.len() - (len - 1);
        self.stage_re.copy_within(keep_from.., 0);
        self.stage_im.copy_within(keep_from.., 0);
        self.stage_re.truncate(len - 1);
        self.stage_im.truncate(len - 1);
    }
}

#[derive(Clone, Debug)]
pub struct RealFir {
    reversed: Vec<f32>,
    stage: Vec<f32>,
}

impl RealFir {
    pub fn new(taps: &[f64]) -> Self {
        assert!(!taps.is_empty(), "FIR needs at least one tap");
        Self {
            reversed: taps.iter().rev().map(|&t| t as f32).collect(),
            stage: vec![0.0; taps.len() - 1],
        }
    }

    pub fn len(&self) -> usize {
        self.reversed.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn reset(&mut self) {
        self.stage.clear();
        self.stage.resize(self.reversed.len() - 1, 0.0);
    }

    /// Filter `input` and append exactly `input.len()` outputs to `out` (not cleared).
    pub fn process_into(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if input.is_empty() {
            return;
        }
        let len = self.reversed.len();
        self.stage.extend_from_slice(input);
        out.reserve(input.len());
        for j in 0..input.len() {
            out.push(dot(&self.reversed, &self.stage[j..j + len]));
        }
        let keep_from = self.stage.len() - (len - 1);
        self.stage.copy_within(keep_from.., 0);
        self.stage.truncate(len - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direct(taps: &[f64], x: &[Complex32]) -> Vec<Complex32> {
        (0..x.len())
            .map(|n| {
                let mut acc = Complex32::new(0.0, 0.0);
                for (i, &h) in taps.iter().enumerate() {
                    if n >= i {
                        acc += x[n - i] * h as f32;
                    }
                }
                acc
            })
            .collect()
    }

    fn signal(n: usize) -> Vec<Complex32> {
        (0..n)
            .map(|i| {
                Complex32::new(
                    (i as f32 * 0.37).sin() * 1.7,
                    (i as f32 * 0.11).cos() - 0.25,
                )
            })
            .collect()
    }

    fn assert_close(got: &[Complex32], want: &[Complex32]) {
        assert_eq!(got.len(), want.len());
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            assert!(
                (g - w).norm() <= 1e-5 * (1.0 + w.norm()),
                "sample {i}: {g} vs {w}"
            );
        }
    }

    #[test]
    fn real_fir_preserves_state_across_blocks() {
        let mut one = RealFir::new(&[0.25, 0.5, 0.25]);
        let mut split = RealFir::new(&[0.25, 0.5, 0.25]);
        let mut all = Vec::new();
        one.process_into(&[1.0, 2.0, 3.0, 4.0], &mut all);
        let mut pieces = Vec::new();
        split.process_into(&[1.0, 2.0], &mut pieces);
        split.process_into(&[3.0, 4.0], &mut pieces);
        assert_eq!(all, pieces);
        assert_eq!(all, vec![0.25, 1.0, 2.0, 3.0]);
    }

    #[test]
    fn complex_fir_folded_and_general_match_direct_convolution_across_splits() {
        let x = signal(700);
        let odd: Vec<f64> = (0..41)
            .map(|i| (-(i as f64 - 20.0).powi(2) / 60.0).exp())
            .collect();
        let even: Vec<f64> = (0..40)
            .map(|i| (-(i as f64 - 19.5).powi(2) / 60.0).exp())
            .collect();
        let skew: Vec<f64> = (0..23).map(|i| (i as f64 * 0.37).sin()).collect();
        for taps in [odd, even, skew] {
            let want = direct(&taps, &x);
            for split in [1usize, 7, 40, 41, 256, 700] {
                for mut fir in [ComplexFir::new(&taps), ComplexFir::unfolded(&taps)] {
                    let mut got = Vec::new();
                    for chunk in x.chunks(split) {
                        fir.process_into(chunk, &mut got);
                    }
                    assert_close(&got, &want);
                }
            }
        }
    }

    #[test]
    fn complex_fir_folds_only_mirrored_taps() {
        assert!(ComplexFir::new(&[1.0, 2.0, 1.0]).is_folded());
        assert!(!ComplexFir::new(&[1.0, 2.0, 3.0]).is_folded());
        assert!(!ComplexFir::unfolded(&[1.0, 2.0, 1.0]).is_folded());
    }

    #[test]
    fn complex_fir_reset_clears_history() {
        let taps = [0.5, 0.5];
        let mut fir = ComplexFir::new(&taps);
        let mut out = Vec::new();
        fir.process_into(&[Complex32::new(2.0, 0.0)], &mut out);
        fir.reset();
        out.clear();
        fir.process_into(&[Complex32::new(0.0, 0.0)], &mut out);
        assert_eq!(out, vec![Complex32::new(0.0, 0.0)]);
    }
}
