//! Real-tap dot products over split real and imaginary sample arrays, with NEON and SSE paths
//! and a scalar fallback. Each kernel uses four-lane fused multiply-adds over contiguous memory,
//! then a horizontal sum and a scalar tail.
//!
//! SIMD reassociates the sums, so results differ from the scalar order in the last bits.

#[inline]
pub(crate) fn dot_re_im(taps: &[f32], re: &[f32], im: &[f32]) -> (f32, f32) {
    assert!(re.len() >= taps.len() && im.len() >= taps.len());
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is mandatory on aarch64, and both sample slices were checked above to be
        // at least as long as `taps`, which bounds every load.
        return unsafe { dot_re_im_neon(taps, re, im) };
    }
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: SSE is part of the x86_64 baseline, and both sample slices were checked above
        // to be at least as long as `taps`, which bounds every load.
        return unsafe { dot_re_im_sse(taps, re, im) };
    }
    #[allow(unreachable_code)]
    dot_re_im_scalar(taps, re, im)
}

#[inline]
pub(crate) fn dot(taps: &[f32], x: &[f32]) -> f32 {
    assert!(x.len() >= taps.len());
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is mandatory on aarch64, and `x` was checked above to be at least as long
        // as `taps`, which bounds every load.
        return unsafe { dot_neon(taps, x) };
    }
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: SSE is part of the x86_64 baseline, and `x` was checked above to be at least as
        // long as `taps`, which bounds every load.
        return unsafe { dot_sse(taps, x) };
    }
    #[allow(unreachable_code)]
    dot_scalar(taps, x)
}

/// Folded dot product for mirrored taps: `Σ half[i]·(x[i] + x[last − i])` over `half.len()`
/// elements, for the real and imaginary arrays. `last` is the index of the newest sample in the
/// window, so the window is `x[0..=last]` and `last ≥ 2·half.len() − 1`.
#[inline]
pub(crate) fn folded_dot_re_im(half: &[f32], re: &[f32], im: &[f32], last: usize) -> (f32, f32) {
    assert!(last < re.len() && last < im.len() && last + 1 >= 2 * half.len());
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: NEON is mandatory on aarch64. The front loads read indices below `half.len()`
        // and the back loads read `last − i − 3 ..= last − i` for `i + 3 < half.len()`, all of
        // which lie in `0..=last`, checked above against both slice lengths.
        return unsafe { folded_dot_re_im_neon(half, re, im, last) };
    }
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: SSE is part of the x86_64 baseline. Every load lies in `0..=last`, which was
        // checked above against both slice lengths.
        return unsafe { folded_dot_re_im_sse(half, re, im, last) };
    }
    #[allow(unreachable_code)]
    folded_dot_re_im_scalar(half, re, im, last)
}

#[inline]
pub(crate) fn dot_re_im_scalar(taps: &[f32], re: &[f32], im: &[f32]) -> (f32, f32) {
    let mut sum_re = 0.0f32;
    let mut sum_im = 0.0f32;
    for ((&coeff, &r), &i) in taps.iter().zip(re).zip(im) {
        sum_re += r * coeff;
        sum_im += i * coeff;
    }
    (sum_re, sum_im)
}

#[inline]
pub(crate) fn dot_scalar(taps: &[f32], x: &[f32]) -> f32 {
    taps.iter().zip(x).map(|(&c, &v)| c * v).sum()
}

#[inline]
pub(crate) fn folded_dot_re_im_scalar(
    half: &[f32],
    re: &[f32],
    im: &[f32],
    last: usize,
) -> (f32, f32) {
    let mut sum_re = 0.0f32;
    let mut sum_im = 0.0f32;
    for (i, &coeff) in half.iter().enumerate() {
        sum_re += (re[i] + re[last - i]) * coeff;
        sum_im += (im[i] + im[last - i]) * coeff;
    }
    (sum_re, sum_im)
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline]
unsafe fn dot_re_im_neon(taps: &[f32], re: &[f32], im: &[f32]) -> (f32, f32) {
    use std::arch::aarch64::{vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32};

    let chunks = taps.len() / 4;
    let mut acc_re = vdupq_n_f32(0.0);
    let mut acc_im = vdupq_n_f32(0.0);
    for chunk in 0..chunks {
        let i = chunk * 4;
        // SAFETY: `i + 3 < taps.len() ≤ re.len(), im.len()` (caller contract).
        let (coeff, lane_re, lane_im) = unsafe {
            (
                vld1q_f32(taps.as_ptr().add(i)),
                vld1q_f32(re.as_ptr().add(i)),
                vld1q_f32(im.as_ptr().add(i)),
            )
        };
        acc_re = vfmaq_f32(acc_re, coeff, lane_re);
        acc_im = vfmaq_f32(acc_im, coeff, lane_im);
    }
    let mut sum_re = vaddvq_f32(acc_re);
    let mut sum_im = vaddvq_f32(acc_im);
    for i in (chunks * 4)..taps.len() {
        sum_re += re[i] * taps[i];
        sum_im += im[i] * taps[i];
    }
    (sum_re, sum_im)
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline]
unsafe fn dot_neon(taps: &[f32], x: &[f32]) -> f32 {
    use std::arch::aarch64::{vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32};

    let chunks = taps.len() / 4;
    let mut acc = vdupq_n_f32(0.0);
    for chunk in 0..chunks {
        let i = chunk * 4;
        // SAFETY: `i + 3 < taps.len() ≤ x.len()` (caller contract).
        let (coeff, lane) = unsafe {
            (
                vld1q_f32(taps.as_ptr().add(i)),
                vld1q_f32(x.as_ptr().add(i)),
            )
        };
        acc = vfmaq_f32(acc, coeff, lane);
    }
    let mut sum = vaddvq_f32(acc);
    for i in (chunks * 4)..taps.len() {
        sum += x[i] * taps[i];
    }
    sum
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline]
unsafe fn folded_dot_re_im_neon(half: &[f32], re: &[f32], im: &[f32], last: usize) -> (f32, f32) {
    use std::arch::aarch64::{vaddq_f32, vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32};

    let chunks = half.len() / 4;
    let mut acc_re = vdupq_n_f32(0.0);
    let mut acc_im = vdupq_n_f32(0.0);
    for chunk in 0..chunks {
        let i = chunk * 4;
        // SAFETY: front loads read `i..i + 4 ≤ half.len()`, back loads read
        // `last − i − 3 ..= last − i`, both inside `0..=last` (caller contract).
        let (coeff, front_re, front_im, back_re, back_im) = unsafe {
            (
                vld1q_f32(half.as_ptr().add(i)),
                vld1q_f32(re.as_ptr().add(i)),
                vld1q_f32(im.as_ptr().add(i)),
                reverse_f32x4_neon(vld1q_f32(re.as_ptr().add(last - i - 3))),
                reverse_f32x4_neon(vld1q_f32(im.as_ptr().add(last - i - 3))),
            )
        };
        acc_re = vfmaq_f32(acc_re, coeff, vaddq_f32(front_re, back_re));
        acc_im = vfmaq_f32(acc_im, coeff, vaddq_f32(front_im, back_im));
    }
    let mut sum_re = vaddvq_f32(acc_re);
    let mut sum_im = vaddvq_f32(acc_im);
    for i in (chunks * 4)..half.len() {
        sum_re += (re[i] + re[last - i]) * half[i];
        sum_im += (im[i] + im[last - i]) * half[i];
    }
    (sum_re, sum_im)
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[inline]
fn reverse_f32x4_neon(v: std::arch::aarch64::float32x4_t) -> std::arch::aarch64::float32x4_t {
    use std::arch::aarch64::{vcombine_f32, vget_high_f32, vget_low_f32, vrev64q_f32};

    let swapped_pairs = vrev64q_f32(v);
    vcombine_f32(vget_high_f32(swapped_pairs), vget_low_f32(swapped_pairs))
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse")]
#[inline]
unsafe fn hsum_f32x4_sse(v: std::arch::x86_64::__m128) -> f32 {
    use std::arch::x86_64::{_mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_movehl_ps, _mm_shuffle_ps};

    let high = _mm_movehl_ps(v, v);
    let pair_sums = _mm_add_ps(v, high);
    let lane_1 = _mm_shuffle_ps::<0x55>(pair_sums, pair_sums);
    _mm_cvtss_f32(_mm_add_ss(pair_sums, lane_1))
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse")]
#[inline]
unsafe fn dot_re_im_sse(taps: &[f32], re: &[f32], im: &[f32]) -> (f32, f32) {
    use std::arch::x86_64::{_mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_setzero_ps};

    let chunks = taps.len() / 4;
    let mut acc_re = _mm_setzero_ps();
    let mut acc_im = _mm_setzero_ps();
    for chunk in 0..chunks {
        let i = chunk * 4;
        // SAFETY: `i + 3 < taps.len() ≤ re.len(), im.len()` (caller contract).
        let (coeff, lane_re, lane_im) = unsafe {
            (
                _mm_loadu_ps(taps.as_ptr().add(i)),
                _mm_loadu_ps(re.as_ptr().add(i)),
                _mm_loadu_ps(im.as_ptr().add(i)),
            )
        };
        acc_re = _mm_add_ps(acc_re, _mm_mul_ps(coeff, lane_re));
        acc_im = _mm_add_ps(acc_im, _mm_mul_ps(coeff, lane_im));
    }
    // SAFETY: SSE is enabled on this function.
    let (mut sum_re, mut sum_im) = unsafe { (hsum_f32x4_sse(acc_re), hsum_f32x4_sse(acc_im)) };
    for i in (chunks * 4)..taps.len() {
        sum_re += re[i] * taps[i];
        sum_im += im[i] * taps[i];
    }
    (sum_re, sum_im)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse")]
#[inline]
unsafe fn dot_sse(taps: &[f32], x: &[f32]) -> f32 {
    use std::arch::x86_64::{_mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_setzero_ps};

    let chunks = taps.len() / 4;
    let mut acc = _mm_setzero_ps();
    for chunk in 0..chunks {
        let i = chunk * 4;
        // SAFETY: `i + 3 < taps.len() ≤ x.len()` (caller contract).
        let (coeff, lane) = unsafe {
            (
                _mm_loadu_ps(taps.as_ptr().add(i)),
                _mm_loadu_ps(x.as_ptr().add(i)),
            )
        };
        acc = _mm_add_ps(acc, _mm_mul_ps(coeff, lane));
    }
    // SAFETY: SSE is enabled on this function.
    let mut sum = unsafe { hsum_f32x4_sse(acc) };
    for i in (chunks * 4)..taps.len() {
        sum += x[i] * taps[i];
    }
    sum
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sse")]
#[inline]
unsafe fn folded_dot_re_im_sse(half: &[f32], re: &[f32], im: &[f32], last: usize) -> (f32, f32) {
    use std::arch::x86_64::{_mm_add_ps, _mm_loadu_ps, _mm_mul_ps, _mm_setzero_ps, _mm_shuffle_ps};

    let chunks = half.len() / 4;
    let mut acc_re = _mm_setzero_ps();
    let mut acc_im = _mm_setzero_ps();
    for chunk in 0..chunks {
        let i = chunk * 4;
        // SAFETY: every load lies inside `0..=last` (caller contract).
        let (coeff, front_re, front_im, back_re, back_im) = unsafe {
            (
                _mm_loadu_ps(half.as_ptr().add(i)),
                _mm_loadu_ps(re.as_ptr().add(i)),
                _mm_loadu_ps(im.as_ptr().add(i)),
                _mm_loadu_ps(re.as_ptr().add(last - i - 3)),
                _mm_loadu_ps(im.as_ptr().add(last - i - 3)),
            )
        };
        let back_re = _mm_shuffle_ps::<0x1b>(back_re, back_re);
        let back_im = _mm_shuffle_ps::<0x1b>(back_im, back_im);
        acc_re = _mm_add_ps(acc_re, _mm_mul_ps(coeff, _mm_add_ps(front_re, back_re)));
        acc_im = _mm_add_ps(acc_im, _mm_mul_ps(coeff, _mm_add_ps(front_im, back_im)));
    }
    // SAFETY: SSE is enabled on this function.
    let (mut sum_re, mut sum_im) = unsafe { (hsum_f32x4_sse(acc_re), hsum_f32x4_sse(acc_im)) };
    for i in (chunks * 4)..half.len() {
        sum_re += (re[i] + re[last - i]) * half[i];
        sum_im += (im[i] + im[last - i]) * half[i];
    }
    (sum_re, sum_im)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize, a: f32, b: f32) -> Vec<f32> {
        (0..n).map(|i| (i as f32 * a).sin() * b + 0.1).collect()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() <= 1e-5 * (1.0 + b.abs())
    }

    #[test]
    fn simd_dot_products_match_scalar_for_every_tail_length() {
        for n in [1usize, 3, 4, 7, 8, 13, 101, 401] {
            let taps = ramp(n, 0.37, 1.0);
            let re = ramp(n + 5, 0.11, 1.5);
            let im = ramp(n + 5, 0.07, -0.8);
            let (a, b) = dot_re_im(&taps, &re, &im);
            let (c, d) = dot_re_im_scalar(&taps, &re, &im);
            assert!(close(a, c) && close(b, d), "n={n}");
            assert!(close(dot(&taps, &re), dot_scalar(&taps, &re)), "n={n}");
        }
    }

    #[test]
    fn folded_dot_matches_scalar_for_every_tail_length() {
        for half_len in [1usize, 2, 4, 5, 8, 200] {
            let half = ramp(half_len, 0.29, 1.0);
            let window = 2 * half_len + 1;
            let re = ramp(window + 3, 0.13, 1.0);
            let im = ramp(window + 3, 0.05, 2.0);
            let last = window - 1;
            let (a, b) = folded_dot_re_im(&half, &re, &im, last);
            let (c, d) = folded_dot_re_im_scalar(&half, &re, &im, last);
            assert!(close(a, c) && close(b, d), "half={half_len}");
        }
    }
}
