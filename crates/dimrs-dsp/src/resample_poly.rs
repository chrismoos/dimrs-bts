//! Polyphase rational resampler, equivalent to SciPy `signal.resample_poly` with its default
//! filter and zero padding.
//!
//! 1. The ratio `up / down` is reduced by its gcd.
//! 2. The anti-alias filter is SciPy's default design (`firwin` with a Kaiser window, β = 5.0):
//!    `half_len = 10·max(up, down)`, `2·half_len + 1` taps, cutoff `1 / max(up, down)` of
//!    Nyquist, normalized to unit DC gain and then multiplied by `up`.
//! 3. Output `m` is the filter centered on up-sampled position `c = m·down + half_len`:
//!    `y[m] = Σ_j h[c − j·up]·x[j]`, with `x` zero outside the record. This is what SciPy's
//!    `upfirdn` call with its pre-padding and trimming evaluates.
//! 4. Each output reads one polyphase row (`r = c mod up`) against the newest
//!    `ceil(len / up)` inputs, as one SIMD dot product.
//!
//! [`RationalResampler`] is the streaming form. [`resample_poly`] wraps it for a whole record
//! and returns `ceil(n·up / down)` samples, the SciPy output length.

use num_complex::Complex32;

use crate::simd::dot_re_im;

/// Kaiser β of SciPy's default `resample_poly` window.
pub const RESAMPLE_POLY_KAISER_BETA: f64 = 5.0;

/// Filter half length in units of `max(up, down)` (SciPy's choice).
const HALF_LEN_PER_RATE: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    pub up: u64,
    pub down: u64,
}

impl Ratio {
    pub fn new(up: u64, down: u64) -> Self {
        assert!(up > 0 && down > 0, "resampling ratio needs non-zero terms");
        let g = gcd(up, down);
        Self {
            up: up / g,
            down: down / g,
        }
    }

    /// Closest fraction to `num / den` with denominator at most `max_den`, as Python's
    /// `Fraction(num, den).limit_denominator(max_den)` computes it (continued-fraction
    /// convergents, ties to the convergent).
    pub fn limit_denominator(num: u64, den: u64, max_den: u64) -> Self {
        let exact = Self::new(num, den);
        if exact.down <= max_den {
            return exact;
        }
        let (mut p0, mut q0, mut p1, mut q1) = (0u64, 1u64, 1u64, 0u64);
        let (mut n, mut d) = (exact.up, exact.down);
        loop {
            let a = n / d;
            let q2 = q0 + a * q1;
            if q2 > max_den {
                break;
            }
            (p0, q0, p1, q1) = (p1, q1, p0 + a * p1, q2);
            (n, d) = (d, n - a * d);
        }
        let k = (max_den - q0) / q1;
        let bound1 = (p0 + k * p1, q0 + k * q1);
        let bound2 = (p1, q1);
        let distance = |(p, q): (u64, u64)| -> (u128, u128) {
            let lhs = p as u128 * exact.down as u128;
            let rhs = exact.up as u128 * q as u128;
            (lhs.abs_diff(rhs), q as u128 * exact.down as u128)
        };
        let (d1, s1) = distance(bound1);
        let (d2, s2) = distance(bound2);
        if d2 * s1 <= d1 * s2 {
            Self::new(bound2.0, bound2.1)
        } else {
            Self::new(bound1.0, bound1.1)
        }
    }
}

fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

pub fn bessel_i0(x: f64) -> f64 {
    let quarter_x2 = 0.25 * x * x;
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..200 {
        term *= quarter_x2 / (k as f64 * k as f64);
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

/// Symmetric Kaiser window of `len` points (SciPy `windows.kaiser(len, beta, sym=True)`).
pub fn kaiser_window(len: usize, beta: f64) -> Vec<f64> {
    if len == 1 {
        return vec![1.0];
    }
    let alpha = (len - 1) as f64 / 2.0;
    let norm = bessel_i0(beta);
    (0..len)
        .map(|n| {
            let r = (n as f64 - alpha) / alpha;
            bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / norm
        })
        .collect()
}

/// Windowed-sinc low-pass, SciPy `firwin(len, cutoff, window=("kaiser", beta))` with the
/// default `pass_zero=True, scale=True`. `cutoff` is relative to Nyquist (0..1).
pub fn kaiser_lowpass(len: usize, cutoff: f64, beta: f64) -> Vec<f64> {
    let alpha = (len - 1) as f64 / 2.0;
    let window = kaiser_window(len, beta);
    let mut h: Vec<f64> = (0..len)
        .map(|i| cutoff * sinc(cutoff * (i as f64 - alpha)) * window[i])
        .collect();
    let dc: f64 = h.iter().sum();
    for v in &mut h {
        *v /= dc;
    }
    h
}

pub fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// SciPy's default `resample_poly` filter for a reduced ratio, including the `up` gain.
pub fn resample_poly_taps(ratio: Ratio) -> Vec<f64> {
    let max_rate = ratio.up.max(ratio.down) as usize;
    let half_len = HALF_LEN_PER_RATE * max_rate;
    let mut h = kaiser_lowpass(
        2 * half_len + 1,
        1.0 / max_rate as f64,
        RESAMPLE_POLY_KAISER_BETA,
    );
    for v in &mut h {
        *v *= ratio.up as f64;
    }
    h
}

/// Output `m` is centered on up-sampled position `m·down + offset_up`, where `offset_up` is the
/// constructor's `offset_up` (half the filter length for the SciPy alignment). The zero history
/// stands for samples before the first input.
#[derive(Clone, Debug)]
pub struct RationalResampler {
    ratio: Ratio,
    /// Row `r` holds `h[r + i·up]` for `i = 0..row_len`, zero beyond the filter.
    rows: Vec<f32>,
    row_len: usize,
    /// Newest-first ring of the last `row_len` inputs, doubled so every window is contiguous.
    ring_re: Vec<f32>,
    ring_im: Vec<f32>,
    head: usize,
    inputs: u64,
    next_center_up: u64,
}

impl RationalResampler {
    pub fn new(ratio: Ratio) -> Self {
        let taps = resample_poly_taps(ratio);
        let half_len = (taps.len() - 1) as u64 / 2;
        Self::with_taps(ratio, &taps, half_len)
    }

    /// Resampler with caller-designed taps (already scaled by `up`) and output alignment.
    pub fn with_taps(ratio: Ratio, taps: &[f64], offset_up: u64) -> Self {
        assert!(!taps.is_empty(), "resampler needs at least one tap");
        let up = ratio.up as usize;
        let row_len = taps.len().div_ceil(up);
        let mut rows = vec![0.0f32; up * row_len];
        for (idx, &t) in taps.iter().enumerate() {
            rows[(idx % up) * row_len + idx / up] = t as f32;
        }
        Self {
            ratio,
            rows,
            row_len,
            ring_re: vec![0.0; 2 * row_len],
            ring_im: vec![0.0; 2 * row_len],
            head: 0,
            inputs: 0,
            next_center_up: offset_up,
        }
    }

    pub fn ratio(&self) -> Ratio {
        self.ratio
    }

    /// Input sample index (0-based) that must have arrived before the next output is ready.
    pub fn next_output_needs_input(&self) -> u64 {
        self.next_center_up / self.ratio.up
    }

    #[inline]
    fn push(&mut self, x: Complex32) {
        self.head = if self.head == 0 {
            self.row_len - 1
        } else {
            self.head - 1
        };
        self.ring_re[self.head] = x.re;
        self.ring_im[self.head] = x.im;
        self.ring_re[self.head + self.row_len] = x.re;
        self.ring_im[self.head + self.row_len] = x.im;
    }

    /// Consume `input` and append every output that became ready to `out` (not cleared).
    pub fn process_into(&mut self, input: &[Complex32], out: &mut Vec<Complex32>) {
        let up = self.ratio.up;
        out.reserve((input.len() as u64 * up / self.ratio.down + 1) as usize);
        for &x in input {
            self.push(x);
            let newest = self.inputs;
            self.inputs += 1;
            while self.next_center_up / up == newest {
                let phase = (self.next_center_up % up) as usize;
                let row = &self.rows[phase * self.row_len..(phase + 1) * self.row_len];
                let window = self.head..self.head + self.row_len;
                let (re, im) = dot_re_im(row, &self.ring_re[window.clone()], &self.ring_im[window]);
                out.push(Complex32::new(re, im));
                self.next_center_up += self.ratio.down;
            }
        }
    }
}

/// Resample a whole record by `ratio`, SciPy `resample_poly` semantics: `ceil(n·up / down)`
/// outputs, zero padding at both ends.
pub fn resample_poly(input: &[Complex32], ratio: Ratio, out: &mut Vec<Complex32>) {
    resample_poly_with(&RationalResampler::new(ratio), input, out);
}

/// As [`resample_poly`], starting from a copy of `template`, a resampler that has not consumed
/// any input. Reusing it skips the filter design.
pub fn resample_poly_with(
    template: &RationalResampler,
    input: &[Complex32],
    out: &mut Vec<Complex32>,
) {
    out.clear();
    let ratio = template.ratio;
    let n_out = (input.len() as u64 * ratio.up).div_ceil(ratio.down) as usize;
    if n_out == 0 {
        return;
    }
    let mut rs = template.clone();
    rs.process_into(input, out);
    const ZERO_CHUNK: usize = 256;
    let zeros = [Complex32::new(0.0, 0.0); ZERO_CHUNK];
    while out.len() < n_out {
        let missing_inputs = rs.next_output_needs_input() + 1 - rs.inputs;
        let chunk = (missing_inputs as usize).clamp(1, ZERO_CHUNK);
        rs.process_into(&zeros[..chunk], out);
    }
    out.truncate(n_out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_denominator_matches_python_fraction() {
        assert_eq!(
            Ratio::limit_denominator(100_000, 250_000, 2000),
            Ratio::new(2, 5)
        );
        assert_eq!(
            Ratio::limit_denominator(100_000, 200_000, 2000),
            Ratio::new(1, 2)
        );
        assert_eq!(
            Ratio::limit_denominator(100_000, 96_000, 2000),
            Ratio::new(25, 24)
        );
        assert_eq!(
            Ratio::limit_denominator(100_000, 39_062, 2000),
            Ratio::new(3113, 1216)
        );
        // Fraction(3141592653589793, 10**15).limit_denominator(1000) == 355/113
        assert_eq!(
            Ratio::limit_denominator(3_141_592_653_589_793, 1_000_000_000_000_000, 1000),
            Ratio::new(355, 113)
        );
    }

    #[test]
    fn bessel_i0_matches_reference_values() {
        // scipy.special.i0(5.0), i0(1.0)
        assert!((bessel_i0(5.0) - 27.239_871_823_604_45).abs() < 1e-11);
        assert!((bessel_i0(1.0) - 1.266_065_877_752_008_4).abs() < 1e-14);
        assert_eq!(bessel_i0(0.0), 1.0);
    }

    #[test]
    fn kaiser_lowpass_matches_scipy_firwin() {
        // scipy.signal.firwin(21, 0.5, window=("kaiser", 5.0))
        let h = kaiser_lowpass(21, 0.5, 5.0);
        assert!(h[0].abs() < 1e-15 && h[2].abs() < 1e-15);
        assert!((h[5] - 0.035_172_945_698_497_18).abs() < 1e-15, "{}", h[5]);
        assert!((h[10] - 0.499_677_643_573_639_1).abs() < 1e-15, "{}", h[10]);
        assert!((h.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn resample_poly_matches_scipy_on_a_tone() {
        // scipy.signal.resample_poly(np.exp(0.3j * np.arange(50)), 2, 5)[:3]
        let x: Vec<Complex32> = (0..50)
            .map(|n| Complex32::from_polar(1.0, 0.3 * n as f32))
            .collect();
        let mut y = Vec::new();
        resample_poly(&x, Ratio::new(2, 5), &mut y);
        assert_eq!(y.len(), 20);
        let want = [
            Complex32::new(0.700_427, 0.067_321_67),
            Complex32::new(0.809_742_1, 0.672_037),
            Complex32::new(0.030_953_61, 1.001_804),
        ];
        for (g, w) in y.iter().zip(want) {
            assert!((g - w).norm() < 1e-5, "{g} vs {w}");
        }
    }

    fn direct_resample(x: &[Complex32], ratio: Ratio) -> Vec<Complex32> {
        let h = resample_poly_taps(ratio);
        let half_len = (h.len() as i64 - 1) / 2;
        let n_out = (x.len() as u64 * ratio.up).div_ceil(ratio.down) as i64;
        (0..n_out)
            .map(|m| {
                let c = m * ratio.down as i64 + half_len;
                let mut acc = num_complex::Complex64::new(0.0, 0.0);
                for (j, xj) in x.iter().enumerate() {
                    let k = c - j as i64 * ratio.up as i64;
                    if k >= 0 && (k as usize) < h.len() {
                        acc +=
                            num_complex::Complex64::new(xj.re as f64, xj.im as f64) * h[k as usize];
                    }
                }
                Complex32::new(acc.re as f32, acc.im as f32)
            })
            .collect()
    }

    #[test]
    fn resample_poly_matches_direct_upfirdn_definition() {
        let x: Vec<Complex32> = (0..997)
            .map(|i| Complex32::new((i as f32 * 0.05).sin(), (i as f32 * 0.013).cos()))
            .collect();
        for ratio in [
            Ratio::new(2, 5),
            Ratio::new(1, 2),
            Ratio::new(25, 24),
            Ratio::new(3, 1),
        ] {
            let want = direct_resample(&x, ratio);
            let mut got = Vec::new();
            resample_poly(&x, ratio, &mut got);
            assert_eq!(got.len(), want.len(), "{ratio:?}");
            for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                assert!((g - w).norm() < 1e-5, "{ratio:?} sample {i}: {g} vs {w}");
            }
        }
    }

    #[test]
    fn streaming_resampler_is_independent_of_block_split() {
        let x: Vec<Complex32> = (0..2000)
            .map(|i| Complex32::new((i as f32 * 0.02).sin(), 0.3))
            .collect();
        let ratio = Ratio::new(2, 5);
        let mut whole = RationalResampler::new(ratio);
        let mut a = Vec::new();
        whole.process_into(&x, &mut a);
        let mut split = RationalResampler::new(ratio);
        let mut b = Vec::new();
        for chunk in x.chunks(37) {
            split.process_into(chunk, &mut b);
        }
        assert_eq!(a, b);
    }
}
