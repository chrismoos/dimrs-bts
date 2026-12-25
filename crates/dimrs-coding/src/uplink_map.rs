//! Uplink burst cell maps (STD-32 Tables 4.2.6.7-2 and 4.2.6.7-3).
//!
//! A mobile transmits one burst at a time, not a continuous slot, in one of two lengths on the
//! same four sub-carriers as the downlink:
//!
//! | Burst | Positions | Data | Use |
//! |---|---|---|---|
//! | sub-slot (Table 4.2.6.7-3) | 20 | 104 STU RS + 8 color-code RS | random access |
//! | basic slot (Table 4.2.6.7-2) | 53 | 336 NTU RS + 8 color-code RS | reserved access |
//!
//! Positions 0–2 are sync on every sub-carrier, the pilots follow Table 3.3-3D (sub-slot) or
//! Table 3.3-3C (basic slot), and every other cell holds an even RS index on X and the next
//! index on Y, as on the downlink.
//!
//! - The color code sits at position 3 on sub-carriers 0 and 1 (CC0..CC3) and at the last data
//!   position on sub-carriers 2 and 3 (CC4..CC7), the same 4-bits-twice code as §4.2.6.6.
//! - Position 9 sub-carrier 3 prints "D42 D43" in both tables and is T42 / T43. Position 37
//!   sub-carrier 0 of Table 4.2.6.7-2 prints "P26" for P16.
//! - Basic-slot positions 4 + 8m … 11 + 8m (m = 0..5) repeat positions 4–11 with every index
//!   plus 56m, position 51 holds T332–T335 and CC4–CC7, and position 52 is pilots only.
//!

use crate::maps::{Axis, Cell, SUBCARRIERS};

pub const SUBSLOT_POSITIONS: usize = 20;
pub const BASIC_SLOT_POSITIONS: usize = 53;

pub const RANDOM_ACCESS_RS: usize = 104;
pub const RESERVED_ACCESS_RS: usize = 336;
pub const UPLINK_COLOR_CODE_RS: usize = crate::maps::COLOR_CODE_RS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UplinkCell {
    /// Sync or pilot: no real symbols.
    Reference,
    Data {
        x: u16,
    },
    ColorCode {
        x: u8,
    },
}

use UplinkCell::{ColorCode, Data, Reference};

const fn d(x: u16) -> UplinkCell {
    Data { x }
}

/// Table 4.2.6.7-3 positions 3–18, per sub-carrier. Positions 0–2 are sync and 19 is pilots.
const SUBSLOT_ROWS: [[UplinkCell; SUBCARRIERS]; 16] = [
    [ColorCode { x: 0 }, ColorCode { x: 2 }, d(0), d(2)],
    [d(4), d(6), d(8), d(10)],
    [Reference, d(14), d(16), Reference],
    [d(12), d(22), d(24), d(18)],
    [d(20), d(30), d(32), d(26)],
    [d(28), d(38), d(40), d(34)],
    [d(36), Reference, Reference, d(42)],
    [d(44), d(46), d(48), d(50)],
    [d(52), d(54), d(56), d(58)],
    [d(60), d(62), d(64), d(66)],
    [Reference, d(70), d(72), Reference],
    [d(68), d(78), d(80), d(74)],
    [d(76), d(86), d(88), d(82)],
    [d(84), Reference, Reference, d(90)],
    [d(92), d(94), d(96), d(98)],
    [d(100), d(102), ColorCode { x: 4 }, ColorCode { x: 6 }],
];

const SUBSLOT_FIRST_DATA_ROW: usize = 3;

/// Table 4.2.6.7-2 positions 4–11, the NTU block that repeats six times with every index plus
/// 56m. Identical to [`SUBSLOT_ROWS`] positions 4–11.
const RESERVED_BLOCK_ROWS: [[UplinkCell; SUBCARRIERS]; 8] = [
    SUBSLOT_ROWS[1],
    SUBSLOT_ROWS[2],
    SUBSLOT_ROWS[3],
    SUBSLOT_ROWS[4],
    SUBSLOT_ROWS[5],
    SUBSLOT_ROWS[6],
    SUBSLOT_ROWS[7],
    SUBSLOT_ROWS[8],
];

const RESERVED_FIRST_BLOCK_ROW: usize = 4;
const RESERVED_RS_PER_BLOCK: u16 = 56;
/// Position holding T332–T335 and CC4–CC7, which overrides the last block row.
const RESERVED_LAST_DATA_ROW: usize = 51;

const fn subslot_cell(pos: usize, sub: usize) -> UplinkCell {
    if pos < SUBSLOT_FIRST_DATA_ROW || pos >= SUBSLOT_FIRST_DATA_ROW + SUBSLOT_ROWS.len() {
        return Reference;
    }
    SUBSLOT_ROWS[pos - SUBSLOT_FIRST_DATA_ROW][sub]
}

const fn reserved_cell(pos: usize, sub: usize) -> UplinkCell {
    if pos == SUBSLOT_FIRST_DATA_ROW {
        return SUBSLOT_ROWS[0][sub];
    }
    if pos == RESERVED_LAST_DATA_ROW {
        return [d(332), d(334), ColorCode { x: 4 }, ColorCode { x: 6 }][sub];
    }
    if pos < RESERVED_FIRST_BLOCK_ROW || pos > RESERVED_LAST_DATA_ROW {
        return Reference;
    }
    let rel = pos - RESERVED_FIRST_BLOCK_ROW;
    let block = (rel / RESERVED_BLOCK_ROWS.len()) as u16;
    match RESERVED_BLOCK_ROWS[rel % RESERVED_BLOCK_ROWS.len()][sub] {
        Data { x } => d(x + RESERVED_RS_PER_BLOCK * block),
        other => other,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UplinkBurstKind {
    /// 20 positions, random access (Table 4.2.6.7-3).
    SubSlot,
    /// 53 positions, reserved access (Table 4.2.6.7-2).
    BasicSlot,
}

impl UplinkBurstKind {
    pub const fn positions(self) -> usize {
        match self {
            Self::SubSlot => SUBSLOT_POSITIONS,
            Self::BasicSlot => BASIC_SLOT_POSITIONS,
        }
    }

    pub const fn data_rs(self) -> usize {
        match self {
            Self::SubSlot => RANDOM_ACCESS_RS,
            Self::BasicSlot => RESERVED_ACCESS_RS,
        }
    }
}

const fn cell_of(kind: UplinkBurstKind, pos: usize, sub: usize) -> UplinkCell {
    match kind {
        UplinkBurstKind::SubSlot => subslot_cell(pos, sub),
        UplinkBurstKind::BasicSlot => reserved_cell(pos, sub),
    }
}

pub const fn is_reference_cell(kind: UplinkBurstKind, sub: usize, pos: usize) -> bool {
    matches!(cell_of(kind, pos, sub), Reference)
}

const fn collect<const N: usize>(kind: UplinkBurstKind, color_code: bool) -> [Cell; N] {
    let mut cells = [Cell {
        pos: 0,
        sub: 0,
        axis: Axis::X,
    }; N];
    let mut filled = 0;
    let mut pos = 0;
    while pos < kind.positions() {
        let mut sub = 0;
        while sub < SUBCARRIERS {
            let x = match (color_code, cell_of(kind, pos, sub)) {
                (false, Data { x }) => Some(x as usize),
                (true, ColorCode { x }) => Some(x as usize),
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
    assert!(
        filled == N,
        "uplink burst map does not cover every RS index"
    );
    cells
}

pub const RANDOM_ACCESS_CELLS: [Cell; RANDOM_ACCESS_RS] = collect(UplinkBurstKind::SubSlot, false);
pub const RANDOM_ACCESS_COLOR_CODE_CELLS: [Cell; UPLINK_COLOR_CODE_RS] =
    collect(UplinkBurstKind::SubSlot, true);
pub const RESERVED_ACCESS_CELLS: [Cell; RESERVED_ACCESS_RS] =
    collect(UplinkBurstKind::BasicSlot, false);
pub const RESERVED_ACCESS_COLOR_CODE_CELLS: [Cell; UPLINK_COLOR_CODE_RS] =
    collect(UplinkBurstKind::BasicSlot, true);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn reference_cells(kind: UplinkBurstKind) -> usize {
        (0..kind.positions())
            .flat_map(|pos| (0..SUBCARRIERS).map(move |sub| (sub, pos)))
            .filter(|&(sub, pos)| is_reference_cell(kind, sub, pos))
            .count()
    }

    #[test]
    fn sub_slot_map_covers_every_cell_exactly_once() {
        let mut seen = HashSet::new();
        for c in RANDOM_ACCESS_CELLS
            .iter()
            .chain(&RANDOM_ACCESS_COLOR_CODE_CELLS)
        {
            assert!(seen.insert(*c), "{c:?} used twice");
        }
        assert_eq!(seen.len(), RANDOM_ACCESS_RS + UPLINK_COLOR_CODE_RS);
        // 20 positions x 4 sub-carriers = 80 cells: 12 sync, 12 pilot, 56 data.
        assert_eq!(reference_cells(UplinkBurstKind::SubSlot), 24);
        assert_eq!(seen.len() / 2 + 24, SUBSLOT_POSITIONS * SUBCARRIERS);
    }

    #[test]
    fn basic_slot_map_covers_every_cell_exactly_once() {
        let mut seen = HashSet::new();
        for c in RESERVED_ACCESS_CELLS
            .iter()
            .chain(&RESERVED_ACCESS_COLOR_CODE_CELLS)
        {
            assert!(seen.insert(*c), "{c:?} used twice");
        }
        assert_eq!(seen.len(), RESERVED_ACCESS_RS + UPLINK_COLOR_CODE_RS);
        // 53 positions x 4 = 212 cells: 12 sync, 28 pilot, 172 data.
        assert_eq!(reference_cells(UplinkBurstKind::BasicSlot), 40);
        assert_eq!(seen.len() / 2 + 40, BASIC_SLOT_POSITIONS * SUBCARRIERS);
    }

    #[test]
    fn sub_slot_table_entries_match_the_printed_grid() {
        let cell = |pos, sub, axis| Cell { pos, sub, axis };
        // Position 9 sub-carrier 3 is T42 / T43, printed "D42 D43".
        assert_eq!(RANDOM_ACCESS_CELLS[42], cell(9, 3, Axis::X));
        assert_eq!(RANDOM_ACCESS_CELLS[43], cell(9, 3, Axis::Y));
        assert_eq!(RANDOM_ACCESS_CELLS[0], cell(3, 2, Axis::X));
        assert_eq!(RANDOM_ACCESS_CELLS[103], cell(18, 1, Axis::Y));
        assert_eq!(RANDOM_ACCESS_COLOR_CODE_CELLS[0], cell(3, 0, Axis::X));
        assert_eq!(RANDOM_ACCESS_COLOR_CODE_CELLS[3], cell(3, 1, Axis::Y));
        assert_eq!(RANDOM_ACCESS_COLOR_CODE_CELLS[4], cell(18, 2, Axis::X));
        assert_eq!(RANDOM_ACCESS_COLOR_CODE_CELLS[7], cell(18, 3, Axis::Y));
    }

    #[test]
    fn basic_slot_blocks_repeat_with_an_offset_of_56() {
        for m in 0..6u16 {
            let pos = (RESERVED_FIRST_BLOCK_ROW + 8 * m as usize) as u8;
            let x = (4 + RESERVED_RS_PER_BLOCK * m) as usize;
            assert_eq!(RESERVED_ACCESS_CELLS[x].pos, pos);
            assert_eq!(RESERVED_ACCESS_CELLS[x].sub, 0);
        }
        assert_eq!(RESERVED_ACCESS_CELLS[332].pos, 51);
        assert_eq!(RESERVED_ACCESS_CELLS[332].sub, 0);
        assert_eq!(RESERVED_ACCESS_CELLS[335].sub, 1);
        assert_eq!(RESERVED_ACCESS_COLOR_CODE_CELLS[4].pos, 51);
        // Position 52 is pilots only.
        assert!((0..SUBCARRIERS).all(|sub| is_reference_cell(UplinkBurstKind::BasicSlot, sub, 52)));
    }

    #[test]
    fn reference_cells_sit_where_the_pilot_tables_put_them() {
        let sub_slot = |sub, pos| is_reference_cell(UplinkBurstKind::SubSlot, sub, pos);
        // Table 3.3-3D: 5, 13, 19 on sub 0 and 3, and 9, 16, 19 on sub 1 and 2.
        for sub in [0, 3] {
            assert!(sub_slot(sub, 5) && sub_slot(sub, 13) && sub_slot(sub, 19));
        }
        for sub in [1, 2] {
            assert!(sub_slot(sub, 9) && sub_slot(sub, 16) && sub_slot(sub, 19));
        }
        let basic = |sub, pos| is_reference_cell(UplinkBurstKind::BasicSlot, sub, pos);
        // Table 3.3-3C: every 8th from 5 or 9, plus 52 on every sub-carrier.
        for sub in [0, 3] {
            assert!((0..6).all(|i| basic(sub, 5 + 8 * i)));
        }
        for sub in [1, 2] {
            assert!((0..6).all(|i| basic(sub, 9 + 8 * i)));
        }
        assert!((0..SUBCARRIERS).all(|sub| basic(sub, 52)));
    }
}
