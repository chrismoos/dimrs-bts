//! Slot alignment and the slot tensor.
//!
//! 1. `u = s / |s|`, and `d(k, i) = u(k, i + 60)·conj(u(k, i))`: sync and pilot positions repeat
//!    every slot, so their lag-60 products are coherent.
//! 2. Lag-60 coherence map: `d` is cut into windows of 10 slots (whole windows only). For each
//!    window and position mod 60, take `|mean|` over the 10 slots, then average over windows,
//!    giving `c[4][60]`.
//! 3. Lattice mask: sync at positions 0–2 on every sub-carrier, outer pilots at `5 + 8i` on
//!    sub-carriers 0 and 3, inner pilots at `9 + 8i` on 1 and 2 (`i = 0..6`).
//! 4. `score(o)` is the mean of `c[k][(p + o) mod 60]` over the mask, and the slot start is the
//!    first `o` with the highest score.
//!
//! The slot tensor takes every complete slot from the start and multiplies slot `n` of
//! sub-carrier k by `exp(+j2π f_k·(60 / 4000)·n)`, which undoes the per-slot sub-carrier phase
//! restart: sub-carriers 0 and 2 turn by −90° per slot, 1 and 3 by +90°.

use num_complex::{Complex32, Complex64};

use crate::PhyError;
use crate::air::{SLOT_SYMBOLS, SUBCARRIER_HZ, SUBCARRIERS, SYMBOL_RATE_HZ, Slot, Streams};

pub const COHERENCE_WINDOW_SLOTS: usize = 10;

pub const SYNC_SYMBOLS: usize = 3;

pub const OUTER_PILOT_FIRST: usize = 5;

pub const INNER_PILOT_FIRST: usize = 9;

pub const PILOT_SPACING: usize = 8;

const UNIT_PHASOR_EPS: f64 = 1e-12;

pub fn lattice_mask() -> [[bool; SLOT_SYMBOLS]; SUBCARRIERS] {
    let mut m = [[false; SLOT_SYMBOLS]; SUBCARRIERS];
    for (k, row) in m.iter_mut().enumerate() {
        row[..SYNC_SYMBOLS].fill(true);
        let first = if k == 0 || k == 3 {
            OUTER_PILOT_FIRST
        } else {
            INNER_PILOT_FIRST
        };
        for p in (first..SLOT_SYMBOLS).step_by(PILOT_SPACING) {
            row[p] = true;
        }
    }
    m
}

/// Lag-60 coherence map `c[k][p]`, or `None` when there is not one whole window
/// (`10·60 + 60` symbols).
pub fn lag_coherence_map(symbols: &Streams) -> Option<[[f64; SLOT_SYMBOLS]; SUBCARRIERS]> {
    let len = symbols.iter().map(Vec::len).min()?;
    let window = COHERENCE_WINDOW_SLOTS * SLOT_SYMBOLS;
    let windows = len.checked_sub(SLOT_SYMBOLS)? / window;
    if windows == 0 {
        return None;
    }
    let unit = |v: Complex32| {
        let v = Complex64::new(v.re as f64, v.im as f64);
        v / (v.norm() + UNIT_PHASOR_EPS)
    };
    let mut map = [[0.0; SLOT_SYMBOLS]; SUBCARRIERS];
    for (k, row) in map.iter_mut().enumerate() {
        let s = &symbols[k];
        for (p, cell) in row.iter_mut().enumerate() {
            let mut total = 0.0;
            for w in 0..windows {
                let mut acc = Complex64::new(0.0, 0.0);
                for j in 0..COHERENCE_WINDOW_SLOTS {
                    let i = w * window + j * SLOT_SYMBOLS + p;
                    acc += unit(s[i + SLOT_SYMBOLS]) * unit(s[i]).conj();
                }
                total += (acc / COHERENCE_WINDOW_SLOTS as f64).norm();
            }
            *cell = total / windows as f64;
        }
    }
    Some(map)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SlotAlignment {
    pub start: usize,
    pub scores: [f64; SLOT_SYMBOLS],
}

pub fn find_slot_start(symbols: &Streams) -> Result<SlotAlignment, PhyError> {
    let have = symbols.iter().map(Vec::len).min().unwrap_or(0);
    let map = lag_coherence_map(symbols).ok_or(PhyError::RecordTooShort {
        stage: "slot sync",
        have,
        need: (COHERENCE_WINDOW_SLOTS + 1) * SLOT_SYMBOLS,
        unit: "symbols",
    })?;
    let mask = lattice_mask();
    let cells = mask.iter().flatten().filter(|&&m| m).count() as f64;
    let mut scores = [0.0; SLOT_SYMBOLS];
    for (o, score) in scores.iter_mut().enumerate() {
        let mut sum = 0.0;
        for k in 0..SUBCARRIERS {
            for p in 0..SLOT_SYMBOLS {
                if mask[k][p] {
                    sum += map[k][(p + o) % SLOT_SYMBOLS];
                }
            }
        }
        *score = sum / cells;
    }
    let mut start = 0;
    for (o, &s) in scores.iter().enumerate() {
        if s > scores[start] {
            start = o;
        }
    }
    Ok(SlotAlignment { start, scores })
}

/// Per-slot rotation `exp(+j2π f_k·(60 / 4000)·n)` of slot `n`, sub-carrier `k`.
pub fn slot_rotation(slot_index: usize, sub: usize) -> Complex32 {
    let cycles_per_slot = SUBCARRIER_HZ[sub] * SLOT_SYMBOLS as f64 / SYMBOL_RATE_HZ as f64;
    let turns = (cycles_per_slot * slot_index as f64).rem_euclid(1.0);
    let r = Complex64::from_polar(1.0, std::f64::consts::TAU * turns);
    Complex32::new(r.re as f32, r.im as f32)
}

pub fn slot_tensor(symbols: &Streams, start: usize, out: &mut Vec<Slot>) {
    out.clear();
    let len = symbols.iter().map(Vec::len).min().unwrap_or(0);
    let slots = len.saturating_sub(start) / SLOT_SYMBOLS;
    out.reserve(slots);
    for n in 0..slots {
        let mut slot = [[Complex32::new(0.0, 0.0); SLOT_SYMBOLS]; SUBCARRIERS];
        for (k, row) in slot.iter_mut().enumerate() {
            let rot = slot_rotation(n, k);
            let base = start + n * SLOT_SYMBOLS;
            for (p, v) in row.iter_mut().enumerate() {
                *v = symbols[k][base + p] * rot;
            }
        }
        out.push(slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::air::empty_streams;

    #[test]
    fn lattice_mask_has_forty_cells_in_the_std32_positions() {
        let m = lattice_mask();
        assert_eq!(m.iter().flatten().filter(|&&b| b).count(), 40);
        assert!(m[0][5] && m[0][53] && !m[0][9] && m[3][13]);
        assert!(m[1][9] && m[1][57] && !m[1][5] && m[2][49]);
        assert!((0..4).all(|k| m[k][0] && m[k][1] && m[k][2] && !m[k][3]));
    }

    #[test]
    fn slot_rotation_is_a_quarter_turn_per_slot() {
        let j = Complex32::new(0.0, 1.0);
        for (sub, step) in [(0, -j), (1, j), (2, -j), (3, j)] {
            let mut want = Complex32::new(1.0, 0.0);
            for n in 0..9 {
                assert!(
                    (slot_rotation(n, sub) - want).norm() < 1e-6,
                    "sub {sub} slot {n}"
                );
                want *= step;
            }
        }
    }

    /// Symbols with constant values on the lattice and pseudo-random QPSK elsewhere, with the
    /// first slot starting at `start`.
    fn lattice_symbols(slots: usize, start: usize) -> Streams {
        let mask = lattice_mask();
        let mut state = 0x2545_f491u32;
        let mut s = empty_streams();
        for k in 0..SUBCARRIERS {
            for i in 0..slots * SLOT_SYMBOLS {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let p = (i + SLOT_SYMBOLS - start) % SLOT_SYMBOLS;
                let v = if mask[k][p] {
                    Complex32::from_polar(1.0, (k * 7 + p) as f32)
                } else {
                    Complex32::from_polar(
                        1.0,
                        (state % 4) as f32 * std::f32::consts::FRAC_PI_2 + 0.3,
                    )
                };
                s[k].push(v);
            }
        }
        s
    }

    #[test]
    fn slot_sync_finds_the_lattice_offset() {
        for start in [0usize, 15, 53] {
            let syms = lattice_symbols(25, start);
            let a = find_slot_start(&syms).unwrap();
            assert_eq!(a.start, start);
            assert!(a.scores[start] > 0.99, "{}", a.scores[start]);
        }
    }

    #[test]
    fn slot_sync_needs_one_window_plus_one_slot() {
        let syms = lattice_symbols(10, 0);
        assert!(matches!(
            find_slot_start(&syms),
            Err(PhyError::RecordTooShort { .. })
        ));
        assert!(lag_coherence_map(&lattice_symbols(11, 0)).is_some());
    }

    #[test]
    fn slot_tensor_takes_whole_slots_from_the_start() {
        let syms = lattice_symbols(5, 0);
        let mut slots = Vec::new();
        slot_tensor(&syms, 15, &mut slots);
        assert_eq!(slots.len(), 4);
        assert_eq!(slots[0][2][7], syms[2][22]);
        let rotated = syms[1][15 + 60 + 4] * Complex32::new(0.0, 1.0);
        assert!((slots[1][1][4] - rotated).norm() < 1e-6);
    }
}
