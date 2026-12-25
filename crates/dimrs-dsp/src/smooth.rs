//! Centered smoothers: a zero-padded box sum (NumPy `np.convolve(x, ones(w), "same")`) and a
//! Gaussian filter with nearest-value edges (SciPy `ndimage.gaussian_filter1d`, `mode="nearest"`,
//! `truncate=4.0`).

use std::ops::AddAssign;

/// Gaussian kernel radius in units of σ (SciPy's default `truncate`).
pub const GAUSSIAN_TRUNCATE_SIGMAS: f64 = 4.0;

/// Centered box sum of width `width`, zero outside the record: `out[i] = Σ x[j]` for
/// `j = i − width/2 ..= i − width/2 + width − 1` (integer `width/2`), summed directly so long
/// records accumulate no running-sum error. The output has the input length. Equal to NumPy's
/// `"same"` mode whenever `width ≤ x.len()`.
pub fn box_sum_same<T>(x: &[T], width: usize, out: &mut Vec<T>)
where
    T: Copy + Default + AddAssign,
{
    out.clear();
    let n = x.len();
    let width = width.max(1);
    let left = width / 2;
    out.reserve(n);
    for i in 0..n {
        let lo = i.saturating_sub(left);
        let hi = (i + width - left).min(n);
        let mut acc = T::default();
        for v in &x[lo..hi] {
            acc += *v;
        }
        out.push(acc);
    }
}

/// Normalized Gaussian kernel of standard deviation `sigma` samples, radius
/// `int(4σ + 0.5)`, index 0 at offset −radius.
pub fn gaussian_kernel(sigma: f64) -> Vec<f64> {
    let radius = (GAUSSIAN_TRUNCATE_SIGMAS * sigma + 0.5) as i64;
    let mut k: Vec<f64> = (-radius..=radius)
        .map(|x| (-0.5 * (x as f64 / sigma).powi(2)).exp())
        .collect();
    let sum: f64 = k.iter().sum();
    for v in &mut k {
        *v /= sum;
    }
    k
}

/// Gaussian filter with nearest-value edge extension. `out` is cleared and gets `x.len()`
/// values.
pub fn gaussian_filter_nearest(x: &[f64], sigma: f64, out: &mut Vec<f64>) {
    gaussian_filter_nearest_with(x, &gaussian_kernel(sigma), out);
}

/// As [`gaussian_filter_nearest`], with a kernel from [`gaussian_kernel`] built once by the
/// caller.
pub fn gaussian_filter_nearest_with(x: &[f64], kernel: &[f64], out: &mut Vec<f64>) {
    out.clear();
    if x.is_empty() {
        return;
    }
    let radius = (kernel.len() / 2) as i64;
    let last = x.len() as i64 - 1;
    out.reserve(x.len());
    for i in 0..x.len() as i64 {
        let mut acc = 0.0;
        for (k, w) in kernel.iter().enumerate() {
            let j = (i + k as i64 - radius).clamp(0, last);
            acc += w * x[j as usize];
        }
        out.push(acc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_sum_matches_numpy_same_for_odd_and_even_widths() {
        let x = [1.0, 10.0, 100.0, 1000.0, 10000.0, 100000.0];
        let mut out = Vec::new();
        box_sum_same(&x, 4, &mut out);
        assert_eq!(out, vec![11.0, 111.0, 1111.0, 11110.0, 111100.0, 111000.0]);
        box_sum_same(&x, 3, &mut out);
        assert_eq!(out, vec![11.0, 111.0, 1110.0, 11100.0, 111000.0, 110000.0]);
        box_sum_same(&x, 1, &mut out);
        assert_eq!(out, x.to_vec());
    }

    #[test]
    fn gaussian_filter_matches_scipy_nearest_mode() {
        let mut out = Vec::new();
        gaussian_filter_nearest(&[0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 5.0, 0.0], 1.0, &mut out);
        let want = [
            0.053_991_127_420_704_41,
            0.241_971_445_656_600_73,
            0.399_612_622_479_171_45,
            0.264_130_753_756_757_04,
            0.323_946_764_524_226_44,
            1.214_289_089_903_034_7,
            1.994_851_177_405_103_6,
            1.209_857_228_283_003_6,
        ];
        for (g, w) in out.iter().zip(want) {
            assert!((g - w).abs() < 1e-14, "{out:?}");
        }
        // Radius 8 on a three-sample record extends the edges many times over.
        gaussian_filter_nearest(&[3.0, 0.0, 1.0], 2.0, &mut out);
        let want = [
            2.023_438_888_979_955,
            1.601_050_704_270_510_2,
            1.272_418_075_480_883_8,
        ];
        for (g, w) in out.iter().zip(want) {
            assert!((g - w).abs() < 1e-14, "{out:?}");
        }
    }
}
