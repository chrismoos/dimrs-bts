//! Downlink slot cell map (STD-32 Table 4.2.6.7-1) and real-symbol extraction.
//!
//! A slot is 60 symbol positions on 4 sub-carriers, 240 complex cells: 12 sync, 28 pilots, 28
//! SI-TU cells (D0..D55), 4 color-code cells (CC0..CC7) and 168 NTU cells (T0..T335). A real
//! symbol (RS) is the real part (X) or the imaginary part (Y) of a data cell. Every data cell holds
//! an even index on X and the next index on Y.
//!
//! - Rows 6 and 7 of the table and row 38 ("T191 T191") are ambiguous in the standard text.
//! - NTU rows 12 + 8m … 19 + 8m (m = 0..5) repeat rows 12–19 with every index + 56m. Row 11 holds
//!   CC0–CC3 and T0–T3, row 59 holds T332–T335 and CC4–CC7.
//! - The SI-TU D index is already the coded order. The §4.2.4 SICH interleave formula breaks the
//!   CRC on US iDEN.
//! - The steal code SC0..SC3 occupies NTU RS T0, T1, T334, T335 (Table 4.2.4.2-3).
//!
//! Extraction reads RS from an equalized slot in the STD-32 frame. The noise variance per RS is
//! half the per-complex-cell variance.

use num_complex::Complex32;

use crate::ColorCode;

pub const SLOT_POSITIONS: usize = 60;
/// Sub-carriers, k = 0..3 at −6750, −2250, +2250, +6750 Hz.
pub const SUBCARRIERS: usize = 4;
pub const SITU_RS: usize = 56;
pub const NTU_RS: usize = 336;
pub const COLOR_CODE_RS: usize = 8;
pub const STEAL_CODE_RS: usize = 4;

/// Complex symbols of one slot, `[sub][pos]`, in the STD-32 sub-carrier order.
pub type Slot = Symbols<SLOT_POSITIONS>;
/// Noise variance per complex cell of one slot, `[sub][pos]`. The variance of each real symbol is
/// half of it.
pub type SlotNoiseVar = NoiseVar<SLOT_POSITIONS>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell {
    /// Symbol position 0..59.
    pub pos: u8,
    /// Sub-carrier 0..3.
    pub sub: u8,
    pub axis: Axis,
}

/// What a complex cell of the downlink slot holds. Data variants hold the X index, the Y index
/// is one higher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellKind {
    Sync,
    Pilot,
    SiTu { x: u8 },
    ColorCode { x: u8 },
    Ntu { x: u16 },
}

pub const SLOT_MAP: [[CellKind; SUBCARRIERS]; SLOT_POSITIONS] = build_slot_map();

pub const SITU_CELLS: [Cell; SITU_RS] = situ_cells();
pub const NTU_CELLS: [Cell; NTU_RS] = ntu_cells();
pub const COLOR_CODE_CELLS: [Cell; COLOR_CODE_RS] = color_code_cells();
/// NTU RS indices of the steal code SC0..SC3 (Table 4.2.4.2-3).
pub const STEAL_CODE_NTU_INDEX: [usize; STEAL_CODE_RS] = [0, 1, 334, 335];
pub const STEAL_CODE_CELLS: [Cell; STEAL_CODE_RS] = [
    NTU_CELLS[STEAL_CODE_NTU_INDEX[0]],
    NTU_CELLS[STEAL_CODE_NTU_INDEX[1]],
    NTU_CELLS[STEAL_CODE_NTU_INDEX[2]],
    NTU_CELLS[STEAL_CODE_NTU_INDEX[3]],
];

const SYNC_POSITIONS: usize = 3;
const PILOT_PERIOD: usize = 8;
/// First pilot position on sub 0 and 3, and on sub 1 and 2.
const PILOT_FIRST_OUTER: usize = 5;
const PILOT_FIRST_INNER: usize = 9;
const PILOTS_PER_SUB: usize = 7;

const SITU_FIRST_ROW: usize = 3;
/// Table 4.2.6.7-1 rows 3–10: X index of the SI-TU cell per sub-carrier, `None` for a pilot.
const SITU_ROWS: [[Option<u8>; SUBCARRIERS]; 8] = [
    [Some(0), Some(2), Some(4), Some(6)],
    [Some(8), Some(10), Some(12), Some(14)],
    [None, Some(18), Some(20), None],
    [Some(16), Some(26), Some(28), Some(22)],
    [Some(24), Some(34), Some(36), Some(30)],
    [Some(32), Some(42), Some(44), Some(38)],
    [Some(40), None, None, Some(46)],
    [Some(48), Some(50), Some(52), Some(54)],
];

const CC_FIRST_ROW: usize = 11;
const CC_LAST_ROW: usize = 59;
const NTU_FIRST_BLOCK_ROW: usize = 12;
const NTU_INDICES_PER_BLOCK: u16 = 56;
/// Table 4.2.6.7-1 rows 12–19: X index of the NTU cell per sub-carrier, `None` for a pilot.
const NTU_BLOCK_ROWS: [[Option<u16>; SUBCARRIERS]; 8] = [
    [Some(4), Some(6), Some(8), Some(10)],
    [None, Some(14), Some(16), None],
    [Some(12), Some(22), Some(24), Some(18)],
    [Some(20), Some(30), Some(32), Some(26)],
    [Some(28), Some(38), Some(40), Some(34)],
    [Some(36), None, None, Some(42)],
    [Some(44), Some(46), Some(48), Some(50)],
    [Some(52), Some(54), Some(56), Some(58)],
];

const fn is_pilot(pos: usize, sub: usize) -> bool {
    let first = if sub == 0 || sub == 3 {
        PILOT_FIRST_OUTER
    } else {
        PILOT_FIRST_INNER
    };
    pos >= first
        && (pos - first).is_multiple_of(PILOT_PERIOD)
        && (pos - first) / PILOT_PERIOD < PILOTS_PER_SUB
}

const fn build_slot_map() -> [[CellKind; SUBCARRIERS]; SLOT_POSITIONS] {
    let mut map = [[CellKind::Sync; SUBCARRIERS]; SLOT_POSITIONS];
    let mut pos = 0;
    while pos < SLOT_POSITIONS {
        let mut sub = 0;
        while sub < SUBCARRIERS {
            map[pos][sub] = cell_kind(pos, sub);
            sub += 1;
        }
        pos += 1;
    }
    map
}

const fn cell_kind(pos: usize, sub: usize) -> CellKind {
    if pos < SYNC_POSITIONS {
        return CellKind::Sync;
    }
    if is_pilot(pos, sub) {
        return CellKind::Pilot;
    }
    if pos < CC_FIRST_ROW {
        return match SITU_ROWS[pos - SITU_FIRST_ROW][sub] {
            Some(x) => CellKind::SiTu { x },
            None => CellKind::Pilot,
        };
    }
    if pos == CC_FIRST_ROW {
        return match sub {
            0 | 1 => CellKind::ColorCode { x: 2 * sub as u8 },
            _ => CellKind::Ntu {
                x: 2 * (sub as u16 - 2),
            },
        };
    }
    if pos == CC_LAST_ROW && sub >= 2 {
        return CellKind::ColorCode {
            x: 4 + 2 * (sub as u8 - 2),
        };
    }
    let rel = pos - NTU_FIRST_BLOCK_ROW;
    let block = (rel / NTU_BLOCK_ROWS.len()) as u16;
    match NTU_BLOCK_ROWS[rel % NTU_BLOCK_ROWS.len()][sub] {
        Some(x) => CellKind::Ntu {
            x: x + NTU_INDICES_PER_BLOCK * block,
        },
        None => CellKind::Pilot,
    }
}

#[derive(Clone, Copy)]
enum DataKind {
    SiTu,
    ColorCode,
    Ntu,
}

const fn collect_cells<const N: usize>(kind: DataKind) -> [Cell; N] {
    let mut cells = [Cell {
        pos: 0,
        sub: 0,
        axis: Axis::X,
    }; N];
    let mut filled = 0;
    let mut pos = 0;
    while pos < SLOT_POSITIONS {
        let mut sub = 0;
        while sub < SUBCARRIERS {
            let x = match (kind, SLOT_MAP[pos][sub]) {
                (DataKind::SiTu, CellKind::SiTu { x }) => Some(x as usize),
                (DataKind::ColorCode, CellKind::ColorCode { x }) => Some(x as usize),
                (DataKind::Ntu, CellKind::Ntu { x }) => Some(x as usize),
                _ => None,
            };
            if let Some(x) = x {
                cells[x] = Cell {
                    pos: pos as u8,
                    sub: sub as u8,
                    axis: Axis::X,
                };
                cells[x + 1] = Cell {
                    pos: pos as u8,
                    sub: sub as u8,
                    axis: Axis::Y,
                };
                filled += 2;
            }
            sub += 1;
        }
        pos += 1;
    }
    assert!(filled == N, "slot map does not cover every RS index");
    cells
}

const fn situ_cells() -> [Cell; SITU_RS] {
    collect_cells(DataKind::SiTu)
}

const fn ntu_cells() -> [Cell; NTU_RS] {
    collect_cells(DataKind::Ntu)
}

const fn color_code_cells() -> [Cell; COLOR_CODE_RS] {
    collect_cells(DataKind::ColorCode)
}

/// Symbols of one burst or slot, `[sub][pos]`. `P` is 60 for a downlink [`Slot`], 20 or 53 for
/// an uplink burst (`uplink_map`).
pub type Symbols<const P: usize> = [[Complex32; P]; SUBCARRIERS];
pub type NoiseVar<const P: usize> = [[f32; P]; SUBCARRIERS];

pub fn real_symbol<const P: usize>(symbols: &Symbols<P>, cell: Cell) -> f32 {
    let z = symbols[cell.sub as usize][cell.pos as usize];
    match cell.axis {
        Axis::X => z.re,
        Axis::Y => z.im,
    }
}

pub fn real_symbols<const P: usize, const N: usize>(
    symbols: &Symbols<P>,
    cells: &[Cell; N],
) -> [f32; N] {
    std::array::from_fn(|i| real_symbol(symbols, cells[i]))
}

/// Per-RS noise variances of `cells`: half the complex-cell variance.
pub fn real_symbol_vars<const P: usize, const N: usize>(
    nvar: &NoiseVar<P>,
    cells: &[Cell; N],
) -> [f32; N] {
    std::array::from_fn(|i| nvar[cells[i].sub as usize][cells[i].pos as usize] / 2.0)
}

/// Writes `values` into the RS of `cells`, leaving the other part of each cell untouched.
pub fn write_real_symbols<const P: usize, const N: usize>(
    symbols: &mut Symbols<P>,
    cells: &[Cell; N],
    values: &[f32; N],
) {
    for (cell, &v) in cells.iter().zip(values) {
        let z = &mut symbols[cell.sub as usize][cell.pos as usize];
        match cell.axis {
            Axis::X => z.re = v,
            Axis::Y => z.im = v,
        }
    }
}

/// RS level of a color-code bit 1 (−3 is bit 0).
pub const CODE_LEVEL_ONE: i8 = 3;

/// Color-code RS levels CC0..CC7: the code twice, MSB first, −3 = 0 and +3 = 1 (§4.2.6.6).
pub fn color_code_levels(cc: ColorCode) -> [i8; COLOR_CODE_RS] {
    std::array::from_fn(|i| {
        let bit = (cc.get() >> (3 - i % 4)) & 1;
        if bit == 1 {
            CODE_LEVEL_ONE
        } else {
            -CODE_LEVEL_ONE
        }
    })
}

pub fn color_code_copies(rs: &[f32; COLOR_CODE_RS]) -> [ColorCode; 2] {
    std::array::from_fn(|copy| {
        let cc = rs[4 * copy..4 * copy + 4]
            .iter()
            .fold(0u8, |acc, &r| (acc << 1) | u8::from(r > 0.0));
        ColorCode::new(cc).expect("4 sign bits are below 16")
    })
}

/// Steal code SC0..SC3 (Table 4.2.4.2-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StealCode {
    NoSteal,
    /// 83 RS stolen from this NTU, more NTUs of the same PTU follow.
    StolenMoreFollow,
    /// 83 RS stolen, last NTU of the PTU.
    StolenLast,
}

impl StealCode {
    pub const ALL: [Self; 3] = [Self::NoSteal, Self::StolenMoreFollow, Self::StolenLast];

    pub const fn levels(self) -> [i8; STEAL_CODE_RS] {
        match self {
            Self::NoSteal => [-3, -3, -3, -3],
            Self::StolenMoreFollow => [-3, 3, 3, -3],
            Self::StolenLast => [3, -3, -3, 3],
        }
    }

    /// The code nearest to `rs` in squared Euclidean distance. Ties go to the earlier variant of
    /// [`Self::ALL`].
    pub fn nearest(rs: &[f32; STEAL_CODE_RS]) -> Self {
        let distance = |code: Self| -> f32 {
            code.levels()
                .iter()
                .zip(rs)
                .map(|(&l, r)| (r - f32::from(l)) * (r - f32::from(l)))
                .sum()
        };
        let mut best = Self::NoSteal;
        for code in Self::ALL {
            if distance(code) < distance(best) {
                best = code;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_map_counts_close_at_240_cells() {
        let mut counts = [0usize; 5];
        for row in &SLOT_MAP {
            for kind in row {
                counts[match kind {
                    CellKind::Sync => 0,
                    CellKind::Pilot => 1,
                    CellKind::SiTu { .. } => 2,
                    CellKind::ColorCode { .. } => 3,
                    CellKind::Ntu { .. } => 4,
                }] += 1;
            }
        }
        assert_eq!(counts, [12, 28, 28, 4, 168]);
    }

    #[test]
    fn every_data_rs_has_a_distinct_cell() {
        let mut seen = std::collections::HashSet::new();
        for c in SITU_CELLS.iter().chain(&NTU_CELLS).chain(&COLOR_CODE_CELLS) {
            assert!(seen.insert(*c), "{c:?} used twice");
        }
        assert_eq!(seen.len(), SITU_RS + NTU_RS + COLOR_CODE_RS);
    }

    #[test]
    fn ambiguous_rows_match_the_expected_layout() {
        assert_eq!(SLOT_MAP[6][3], CellKind::SiTu { x: 22 });
        assert_eq!(SLOT_MAP[7][0], CellKind::SiTu { x: 24 });
        assert_eq!(SLOT_MAP[38][1], CellKind::Ntu { x: 190 });
        assert_eq!(SLOT_MAP[38][2], CellKind::Ntu { x: 192 });
        assert_eq!(SLOT_MAP[59][1], CellKind::Ntu { x: 334 });
        assert_eq!(SLOT_MAP[59][3], CellKind::ColorCode { x: 6 });
    }

    #[test]
    fn steal_code_cells_sit_at_rows_11_and_59() {
        assert_eq!(
            STEAL_CODE_CELLS.map(|c| (c.pos, c.sub, c.axis)),
            [
                (11, 2, Axis::X),
                (11, 2, Axis::Y),
                (59, 1, Axis::X),
                (59, 1, Axis::Y)
            ]
        );
    }

    #[test]
    fn write_then_read_round_trips() {
        let mut slot = [[Complex32::new(0.0, 0.0); SLOT_POSITIONS]; SUBCARRIERS];
        let values: [f32; NTU_RS] = std::array::from_fn(|i| i as f32);
        write_real_symbols(&mut slot, &NTU_CELLS, &values);
        assert_eq!(real_symbols(&slot, &NTU_CELLS), values);
    }

    #[test]
    fn color_code_levels_decode_to_both_copies() {
        let cc = ColorCode::new(12).unwrap();
        let levels = color_code_levels(cc);
        assert_eq!(levels, [3, 3, -3, -3, 3, 3, -3, -3]);
        assert_eq!(color_code_copies(&levels.map(f32::from)), [cc, cc]);
    }

    #[test]
    fn steal_code_nearest_recovers_each_code_under_noise() {
        for code in StealCode::ALL {
            let noisy = code.levels().map(|l| f32::from(l) * 0.6 + 0.4);
            assert_eq!(StealCode::nearest(&noisy), code);
        }
    }
}
