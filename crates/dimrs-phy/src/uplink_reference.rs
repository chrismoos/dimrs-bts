//! Known symbols of an uplink burst: STD-32 sync
//! (Table 3.3-3A, the same set as the downlink) and the uplink pilots of a sub-slot
//! (Table 3.3-3D) or a basic slot (Table 3.3-3C).
//!
//! Every value is `√18·e^{jmπ/16}`, the same corner-point circle as the downlink. Sync occupies
//! positions 0–2 of every sub-carrier. A sub-slot has three pilots per sub-carrier and a basic
//! slot seven, at the positions the burst map marks as reference cells.
//!
//! A mobile burst has no per-slot coordinate rotation. STD-32 §3.3 (4) applies the
//! `e^{±jπi/2}` conversion to continuous base-station transmission only, so each burst is phase
//! zero at its own first sync symbol and one constant per sub-carrier absorbs the rest.

use num_complex::{Complex32, Complex64};

use dimrs_coding::uplink_map::{
    BASIC_SLOT_POSITIONS, SUBSLOT_POSITIONS, UplinkBurstKind, is_reference_cell,
};

use crate::air::SUBCARRIERS;
use crate::reference::{SYNC_PHASE_STEPS, reference_value};

/// Phase of the sub-carrier 2, position 16 pilot of a sub-slot, in multiples of π/16.
///
/// STD-32 Table 3.3-3D prints 9 there, which is the value of sub-carrier 1 in the same row.
/// Handsets send 25, exactly π away.
pub const SUBSLOT_PILOT_SUB2_POSITION16_STEPS: u8 = 25;

/// Sub-slot pilots as `(position, phase in multiples of π/16)` per sub-carrier (Table 3.3-3D).
pub const SUBSLOT_PILOTS: [[(usize, u8); 3]; SUBCARRIERS] = [
    [(5, 31), (13, 15), (19, 29)],
    [(9, 13), (16, 9), (19, 23)],
    [(9, 26), (16, SUBSLOT_PILOT_SUB2_POSITION16_STEPS), (19, 1)],
    [(5, 9), (13, 25), (19, 7)],
];

/// Basic-slot pilots as `(position, phase in multiples of π/16)` per sub-carrier
/// (Table 3.3-3C).
pub const BASIC_SLOT_PILOTS: [[(usize, u8); 7]; SUBCARRIERS] = [
    [
        (5, 31),
        (13, 15),
        (21, 31),
        (29, 15),
        (37, 31),
        (45, 15),
        (52, 19),
    ],
    [
        (9, 13),
        (17, 29),
        (25, 13),
        (33, 29),
        (41, 13),
        (49, 29),
        (52, 9),
    ],
    [
        (9, 26),
        (17, 10),
        (25, 26),
        (33, 10),
        (41, 26),
        (49, 10),
        (52, 15),
    ],
    [
        (5, 9),
        (13, 25),
        (21, 9),
        (29, 25),
        (37, 9),
        (45, 25),
        (52, 17),
    ],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UplinkReference<const N: usize> {
    kind: UplinkBurstKind,
    values: [[Complex64; N]; SUBCARRIERS],
    known: [[bool; N]; SUBCARRIERS],
}

impl UplinkReference<SUBSLOT_POSITIONS> {
    pub fn sub_slot() -> Self {
        Self::build(UplinkBurstKind::SubSlot, |sub, pos| {
            SUBSLOT_PILOTS[sub]
                .iter()
                .find(|&&(p, _)| p == pos)
                .map(|&(_, steps)| steps)
        })
    }
}

impl UplinkReference<BASIC_SLOT_POSITIONS> {
    pub fn basic_slot() -> Self {
        Self::build(UplinkBurstKind::BasicSlot, |sub, pos| {
            BASIC_SLOT_PILOTS[sub]
                .iter()
                .find(|&&(p, _)| p == pos)
                .map(|&(_, steps)| steps)
        })
    }
}

impl<const N: usize> UplinkReference<N> {
    fn build(kind: UplinkBurstKind, pilot_steps: impl Fn(usize, usize) -> Option<u8>) -> Self {
        let mut values = [[Complex64::new(0.0, 0.0); N]; SUBCARRIERS];
        let mut known = [[false; N]; SUBCARRIERS];
        for sub in 0..SUBCARRIERS {
            for pos in 0..N {
                if !is_reference_cell(kind, sub, pos) {
                    continue;
                }
                let steps = match SYNC_PHASE_STEPS[sub].get(pos) {
                    Some(&steps) => steps,
                    None => pilot_steps(sub, pos)
                        .expect("every reference cell past sync is in the pilot table"),
                };
                values[sub][pos] = reference_value(steps);
                known[sub][pos] = true;
            }
        }
        Self {
            kind,
            values,
            known,
        }
    }

    pub fn kind(&self) -> UplinkBurstKind {
        self.kind
    }

    pub const fn positions(&self) -> usize {
        N
    }

    /// Known value at `(sub, pos)`, `None` for a data or color-code cell.
    pub fn value(&self, sub: usize, pos: usize) -> Option<Complex64> {
        self.known[sub][pos].then_some(self.values[sub][pos])
    }

    pub fn is_known(&self, sub: usize, pos: usize) -> bool {
        self.known[sub][pos]
    }

    /// Number of known cells: 24 for a sub-slot, 40 for a basic slot.
    pub fn known_cells(&self) -> usize {
        self.known.iter().flatten().filter(|&&k| k).count()
    }

    pub fn known_cells_of(&self, sub: usize) -> impl Iterator<Item = (usize, Complex64)> + '_ {
        (0..N).filter_map(move |pos| self.value(sub, pos).map(|v| (pos, v)))
    }

    /// Zeros in the data and color-code cells.
    pub fn symbols(&self) -> [[Complex32; N]; SUBCARRIERS] {
        std::array::from_fn(|sub| {
            std::array::from_fn(|pos| {
                let v = self.values[sub][pos];
                Complex32::new(v.re as f32, v.im as f32)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reference::REFERENCE_RADIUS;

    #[test]
    fn sub_slot_reference_covers_sync_and_three_pilots_per_subcarrier() {
        let r = UplinkReference::sub_slot();
        assert_eq!(r.known_cells(), 24);
        for sub in 0..SUBCARRIERS {
            assert_eq!(r.known_cells_of(sub).count(), 6);
            for pos in 0..3 {
                assert!(r.is_known(sub, pos));
            }
        }
        assert!(r.value(0, 4).is_none());
    }

    #[test]
    fn basic_slot_reference_covers_sync_and_seven_pilots_per_subcarrier() {
        let r = UplinkReference::basic_slot();
        assert_eq!(r.known_cells(), 40);
        for sub in 0..SUBCARRIERS {
            assert_eq!(r.known_cells_of(sub).count(), 10);
        }
        assert_eq!(r.value(0, 52), Some(reference_value(19)));
    }

    #[test]
    fn every_known_value_sits_on_the_corner_circle() {
        let r = UplinkReference::sub_slot();
        for sub in 0..SUBCARRIERS {
            for (_, v) in r.known_cells_of(sub) {
                assert!((v.norm() - REFERENCE_RADIUS).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn sub_carrier_2_position_16_is_pi_from_the_printed_value() {
        let r = UplinkReference::sub_slot();
        let measured = r.value(2, 16).unwrap();
        assert_eq!(measured, reference_value(25));
        let printed = reference_value(9);
        assert!((measured + printed).norm() < 1e-12, "{measured} {printed}");
        // The printed value is sub-carrier 1's in the same row.
        assert_eq!(r.value(1, 16), Some(printed));
    }

    #[test]
    fn the_uplink_uses_the_downlink_sync_set() {
        let r = UplinkReference::sub_slot();
        let dl = crate::reference::KnownSymbols::std32();
        for sub in 0..SUBCARRIERS {
            for pos in 0..3 {
                let (a, b) = (r.value(sub, pos).unwrap(), dl.value(sub, pos).unwrap());
                assert!((a - b).norm() < 1e-12, "sub {sub} pos {pos}: {a} {b}");
            }
        }
    }
}
