//! NumPy-compatible piecewise-linear interpolation and phase unwrapping.

use std::f64::consts::{PI, TAU};

/// `np.interp(x, xp, fp)` for one point: linear between the bracketing knots, held at
/// `fp[0]` left of `xp[0]` and `fp[last]` right of the last knot. `xp` must be increasing and
/// non-empty.
pub fn interp(x: f64, xp: &[f64], fp: &[f64]) -> f64 {
    assert!(
        !xp.is_empty() && xp.len() == fp.len(),
        "interp needs matching knots"
    );
    let last = xp.len() - 1;
    if x <= xp[0] {
        return fp[0];
    }
    if x >= xp[last] {
        return fp[last];
    }
    let j = xp.partition_point(|&v| v <= x) - 1;
    let slope = (fp[j + 1] - fp[j]) / (xp[j + 1] - xp[j]);
    slope * (x - xp[j]) + fp[j]
}

/// `np.unwrap(phase)` in place: add multiples of 2π so consecutive differences lie in
/// `[−π, π]`, with a difference of exactly −π after reduction mapped to +π when it was positive.
pub fn unwrap_in_place(phase: &mut [f64]) {
    let mut correction = 0.0;
    let mut prev_raw = match phase.first() {
        Some(&p) => p,
        None => return,
    };
    for p in phase.iter_mut().skip(1) {
        let raw = *p;
        let dd = raw - prev_raw;
        let mut ddmod = (dd + PI).rem_euclid(TAU) - PI;
        if ddmod == -PI && dd > 0.0 {
            ddmod = PI;
        }
        if dd.abs() >= PI {
            correction += ddmod - dd;
        }
        prev_raw = raw;
        *p = raw + correction;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interp_holds_ends_and_interpolates_inside() {
        let xp = [0.0, 10.0, 20.0];
        let fp = [1.0, 3.0, -1.0];
        assert_eq!(interp(-5.0, &xp, &fp), 1.0);
        assert_eq!(interp(25.0, &xp, &fp), -1.0);
        assert_eq!(interp(5.0, &xp, &fp), 2.0);
        assert_eq!(interp(10.0, &xp, &fp), 3.0);
        assert_eq!(interp(15.0, &xp, &fp), 1.0);
    }

    #[test]
    fn unwrap_matches_numpy() {
        // np.unwrap([0, 3, -3, 0.5, -2.9, 3.1])
        let mut p = [0.0, 3.0, -3.0, 0.5, -2.9, 3.1];
        unwrap_in_place(&mut p);
        let want = [
            0.0,
            3.0,
            3.283_185_307_179_586,
            0.5,
            3.383_185_307_179_586_3,
            3.1,
        ];
        for (g, w) in p.iter().zip(want) {
            assert!((g - w).abs() < 1e-12, "{p:?}");
        }
    }
}
