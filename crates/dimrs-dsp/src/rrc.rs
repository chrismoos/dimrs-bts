//! Root-raised-cosine pulse design.
//!
//! Taps sit at `t_i = i / sps` symbols for `i = −span·sps ..= span·sps` (`2·span·sps + 1` taps),
//! with the closed form
//!
//! - `t = 0`: `1 − α + 4α/π`
//! - `|4αt| = 1`: `(α/√2)·[(1 + 2/π)·sin(π/(4α)) + (1 − 2/π)·cos(π/(4α))]`
//! - otherwise: `[sin(πt(1 − α)) + 4αt·cos(πt(1 + α))] / [πt·(1 − (4αt)²)]`
//!
//! normalized to unit energy (`Σ h² = 1`), so a matched pair has unit gain at the symbol peak.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

const SINGULAR_EPS: f64 = 1e-9;

/// Unit-energy RRC taps with roll-off `alpha`, `sps` samples per symbol, `span_symbols` either
/// side of the center.
pub fn rrc_taps(alpha: f64, sps: usize, span_symbols: usize) -> Vec<f64> {
    assert!(
        alpha > 0.0 && alpha <= 1.0,
        "RRC roll-off must be in (0, 1]"
    );
    assert!(sps > 0, "RRC needs at least one sample per symbol");
    let half = (span_symbols * sps) as i64;
    let mut h: Vec<f64> = (-half..=half)
        .map(|i| rrc_value(alpha, i as f64 / sps as f64))
        .collect();
    let energy: f64 = h.iter().map(|v| v * v).sum();
    let norm = energy.sqrt();
    for v in &mut h {
        *v /= norm;
    }
    h
}

/// Unnormalized RRC impulse response at `t` symbols.
pub fn rrc_value(alpha: f64, t: f64) -> f64 {
    if t.abs() < 1e-12 {
        return 1.0 - alpha + 4.0 * alpha / PI;
    }
    if ((4.0 * alpha * t).abs() - 1.0).abs() < SINGULAR_EPS {
        let q = PI / (4.0 * alpha);
        return alpha * FRAC_1_SQRT_2 * ((1.0 + 2.0 / PI) * q.sin() + (1.0 - 2.0 / PI) * q.cos());
    }
    let x = 4.0 * alpha * t;
    ((PI * t * (1.0 - alpha)).sin() + x * (PI * t * (1.0 + alpha)).cos()) / (PI * t * (1.0 - x * x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rrc_taps_are_symmetric_unit_energy_and_match_the_reference_values() {
        let h = rrc_taps(0.2, 25, 8);
        assert_eq!(h.len(), 401);
        for i in 0..200 {
            assert_eq!(h[i], h[400 - i]);
        }
        let energy: f64 = h.iter().map(|v| v * v).sum();
        assert!((energy - 1.0).abs() < 1e-12);
        let want = [
            (200, 0.210_942_345_898_807_84),
            (225, -0.010_509_874_375_495_2),
            (231, -0.039_495_267_349_320_12),
            (0, -0.000_583_277_876_086_766_3),
        ];
        for (i, v) in want {
            assert!((h[i] - v).abs() < 1e-15, "tap {i}: {} vs {v}", h[i]);
        }
    }

    #[test]
    fn matched_rrc_pair_is_nyquist() {
        let h = rrc_taps(0.2, 25, 8);
        let n = h.len();
        let conv = |lag: usize| -> f64 { (0..n - lag).map(|i| h[i] * h[i + lag]).sum() };
        assert!((conv(0) - 1.0).abs() < 1e-12);
        for k in 1..6 {
            assert!(
                conv(25 * k).abs() < 1e-3,
                "ISI at {k} symbols: {}",
                conv(25 * k)
            );
        }
    }
}
