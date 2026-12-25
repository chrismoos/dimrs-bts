//! Known symbols of a downlink slot: STD-32 sync (Table 3.3-3A) and downlink pilots
//! (Table 3.3-3B).
//!
//! Every value is `√18·e^{jmπ/16}`, on the circle through the 16QAM corners. Sync occupies
//! positions 0–2 of every sub-carrier. Pilots sit every 8 symbols from position 5 on sub-carriers
//! 0 and 3 and from position 9 on 1 and 2, alternating between two phases (first, third, … pilot
//! and second, fourth, … pilot).
//!
//! **Positions 49 and 57 on sub-carriers 1 and 2** are not always pilots on US iDEN.
//! In some slots they hold QPSK copies, at the corner
//! amplitude, of the steal code (49: SC0..SC3, X then Y of sub 1 then sub 2) and of the color code
//! (57: CC0..CC3 in the same order). [`InnerPilots`] selects the variant per slot.
//! [`KnownSymbols::without`] removes single cells when the variant is not known per slot.

use num_complex::Complex64;

use dimrs_coding::maps::{CellKind, SLOT_MAP, StealCode, color_code_levels};
use dimrs_coding::{ColorCode, Slot, SlotNoiseVar};

use crate::air::{SLOT_SYMBOLS, SUBCARRIERS};

/// Radius of the sync and pilot circle, `√18` (the 16QAM corner amplitude).
pub const REFERENCE_RADIUS: f64 = 4.242_640_687_119_285;

pub const REFERENCE_PHASE_STEP: f64 = std::f64::consts::PI / 16.0;

/// Sync phases at positions 0, 1, 2 in multiples of π/16, per sub-carrier (Table 3.3-3A).
pub const SYNC_PHASE_STEPS: [[u8; 3]; SUBCARRIERS] =
    [[3, 3, 19], [7, 27, 31], [25, 5, 1], [29, 29, 13]];

/// Downlink pilot phases in multiples of π/16 per sub-carrier: the first, third, fifth and seventh
/// pilot, then the second, fourth and sixth (Table 3.3-3B).
pub const PILOT_PHASE_STEPS: [[u8; 2]; SUBCARRIERS] = [[29, 13], [20, 4], [1, 17], [2, 18]];

const PILOT_SPACING: usize = 8;

pub const INNER_SUBCARRIERS: [usize; 2] = [1, 2];

pub const STEAL_COPY_POSITION: usize = 49;

pub const COLOR_COPY_POSITION: usize = 57;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InnerPilots {
    Std32,
    /// QPSK copies of a steal code at 49 and of the color code at 57 (US iDEN).
    CodeCopies {
        steal_code: StealCode,
        color_code: ColorCode,
    },
    /// The four cells are not used as references.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KnownSymbols {
    values: [[Complex64; SLOT_SYMBOLS]; SUBCARRIERS],
    known: [[bool; SLOT_SYMBOLS]; SUBCARRIERS],
}

pub fn reference_value(phase_steps: u8) -> Complex64 {
    Complex64::from_polar(
        REFERENCE_RADIUS,
        f64::from(phase_steps) * REFERENCE_PHASE_STEP,
    )
}

pub fn is_sync_or_pilot(sub: usize, pos: usize) -> bool {
    matches!(SLOT_MAP[pos][sub], CellKind::Sync | CellKind::Pilot)
}

fn code_copy(x: i8, y: i8) -> Complex64 {
    Complex64::new(f64::from(x), f64::from(y))
}

fn std32_value(sub: usize, pos: usize) -> Complex64 {
    if pos < SYNC_PHASE_STEPS[sub].len() {
        return reference_value(SYNC_PHASE_STEPS[sub][pos]);
    }
    let first = SLOT_MAP
        .iter()
        .position(|row| row[sub] == CellKind::Pilot)
        .expect("every sub-carrier has pilots");
    let parity = (pos - first) / PILOT_SPACING % 2;
    reference_value(PILOT_PHASE_STEPS[sub][parity])
}

impl KnownSymbols {
    pub fn std32() -> Self {
        Self::from_lattice_fn(std32_value)
    }

    pub fn std32_with(inner: InnerPilots) -> Self {
        Self::std32().with_inner_pilots(inner)
    }

    /// The same reference with positions 49 and 57 of sub-carriers 1 and 2 set by `inner`, which
    /// replaces whatever those four cells held.
    pub fn with_inner_pilots(mut self, inner: InnerPilots) -> Self {
        for (i, sub) in INNER_SUBCARRIERS.into_iter().enumerate() {
            match inner {
                InnerPilots::Std32 => {
                    let steal = std32_value(sub, STEAL_COPY_POSITION);
                    let color = std32_value(sub, COLOR_COPY_POSITION);
                    self.set(sub, STEAL_COPY_POSITION, steal);
                    self.set(sub, COLOR_COPY_POSITION, color);
                }
                InnerPilots::Unknown => {
                    self.known[sub][STEAL_COPY_POSITION] = false;
                    self.known[sub][COLOR_COPY_POSITION] = false;
                }
                InnerPilots::CodeCopies {
                    steal_code,
                    color_code,
                } => {
                    let sc = steal_code.levels();
                    let cc = color_code_levels(color_code);
                    self.set(
                        sub,
                        STEAL_COPY_POSITION,
                        code_copy(sc[2 * i], sc[2 * i + 1]),
                    );
                    self.set(
                        sub,
                        COLOR_COPY_POSITION,
                        code_copy(cc[2 * i], cc[2 * i + 1]),
                    );
                }
            }
        }
        self
    }

    fn set(&mut self, sub: usize, pos: usize, value: Complex64) {
        self.values[sub][pos] = value;
        self.known[sub][pos] = true;
    }

    /// Reference with every sync and pilot cell known and its value from `value(sub, pos)`,
    /// scaled to the reference radius. Used for systems with a sync and pilot set that differs from
    /// STD-32 (a blind template mapped into the STD-32 frame).
    pub fn from_lattice_fn(value: impl Fn(usize, usize) -> Complex64) -> Self {
        let mut values = [[Complex64::new(0.0, 0.0); SLOT_SYMBOLS]; SUBCARRIERS];
        let mut known = [[false; SLOT_SYMBOLS]; SUBCARRIERS];
        for sub in 0..SUBCARRIERS {
            for pos in 0..SLOT_SYMBOLS {
                if is_sync_or_pilot(sub, pos) {
                    let v = value(sub, pos);
                    values[sub][pos] = v * (REFERENCE_RADIUS / v.norm());
                    known[sub][pos] = true;
                }
            }
        }
        Self { values, known }
    }

    pub fn without(mut self, sub: usize, pos: usize) -> Self {
        self.known[sub][pos] = false;
        self
    }

    pub fn is_known(&self, sub: usize, pos: usize) -> bool {
        self.known[sub][pos]
    }

    /// Known value at `(sub, pos)`, `None` for an unknown cell.
    pub fn value(&self, sub: usize, pos: usize) -> Option<Complex64> {
        self.known[sub][pos].then_some(self.values[sub][pos])
    }

    pub fn known_cells(&self) -> usize {
        self.known.iter().flatten().filter(|&&k| k).count()
    }

    pub fn is_known_on_all_subcarriers(&self, pos: usize) -> bool {
        (0..SUBCARRIERS).all(|sub| self.known[sub][pos])
    }
}

/// Slot reference per slot index. A single [`KnownSymbols`] applies to every slot, a slice gives
/// one per slot.
pub trait ReferenceSchedule {
    fn reference(&self, slot: usize) -> &KnownSymbols;
}

impl ReferenceSchedule for KnownSymbols {
    fn reference(&self, _slot: usize) -> &KnownSymbols {
        self
    }
}

impl ReferenceSchedule for [KnownSymbols] {
    fn reference(&self, slot: usize) -> &KnownSymbols {
        &self[slot]
    }
}

impl ReferenceSchedule for Vec<KnownSymbols> {
    fn reference(&self, slot: usize) -> &KnownSymbols {
        &self[slot]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviatingCell {
    pub sub: usize,
    pub pos: usize,
    /// Phase of the 1/nvar-weighted mean relative to the reference value, degrees.
    pub offset_deg: f64,
}

/// Known cells of `reference` with a 1/nvar-weighted mean over `slots` that is more than
/// `max_deviation_deg` from the reference value.
/// `slots` holds equalized symbols in the STD-32 frame with their noise variances.
pub fn deviating_cells<'a>(
    slots: impl IntoIterator<Item = (&'a Slot, &'a SlotNoiseVar)>,
    reference: &KnownSymbols,
    max_deviation_deg: f64,
) -> Vec<DeviatingCell> {
    let mut num = [[Complex64::new(0.0, 0.0); SLOT_SYMBOLS]; SUBCARRIERS];
    let mut den = [[0.0f64; SLOT_SYMBOLS]; SUBCARRIERS];
    for (eq, nvar) in slots {
        for sub in 0..SUBCARRIERS {
            for pos in 0..SLOT_SYMBOLS {
                let w = 1.0 / f64::from(nvar[sub][pos]);
                let v = eq[sub][pos];
                num[sub][pos] += Complex64::new(f64::from(v.re), f64::from(v.im)) * w;
                den[sub][pos] += w;
            }
        }
    }
    let mut out = Vec::new();
    for sub in 0..SUBCARRIERS {
        for pos in 0..SLOT_SYMBOLS {
            let Some(r) = reference.value(sub, pos) else {
                continue;
            };
            let mean = num[sub][pos] / den[sub][pos];
            let offset_deg = (mean / r).arg().to_degrees();
            if offset_deg.abs() > max_deviation_deg {
                out.push(DeviatingCell {
                    sub,
                    pos,
                    offset_deg,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn std32_reference_has_forty_cells_with_the_table_values() {
        let r = KnownSymbols::std32();
        assert_eq!(r.known_cells(), 40);
        // Values to four decimals. The tolerance covers the m = 2 and m = 18 entries, which are
        // about 1e-3 off √18·e^{jmπ/16}.
        let close = |a: Complex64, re: f64, im: f64| (a - Complex64::new(re, im)).norm() < 2e-3;
        assert!(close(r.value(0, 0).unwrap(), 3.5277, 2.3571));
        assert!(close(r.value(1, 1).unwrap(), 2.3571, -3.5277));
        assert!(close(r.value(2, 0).unwrap(), 0.8277, -4.1611));
        assert!(close(r.value(3, 2).unwrap(), -3.5277, 2.3571));
        assert!(close(r.value(0, 5).unwrap(), 3.5277, -2.3571));
        assert!(close(r.value(0, 13).unwrap(), -3.5277, 2.3571));
        assert!(close(r.value(1, 9).unwrap(), -3.0, -3.0));
        assert!(close(r.value(1, 49).unwrap(), 3.0, 3.0));
        assert!(close(r.value(1, 57).unwrap(), -3.0, -3.0));
        assert!(close(r.value(2, 57).unwrap(), 4.1611, 0.8277));
        assert!(close(r.value(3, 53).unwrap(), 3.9206, 1.6240));
        assert_eq!(r.value(0, 9), None);
        assert_eq!(r.value(1, 5), None);
    }

    #[test]
    fn code_copies_put_no_steal_at_49_and_the_color_code_at_57() {
        let r = KnownSymbols::std32_with(InnerPilots::CodeCopies {
            steal_code: StealCode::NoSteal,
            color_code: ColorCode::new(12).unwrap(),
        });
        assert_eq!(r.value(1, 49), Some(Complex64::new(-3.0, -3.0)));
        assert_eq!(r.value(2, 49), Some(Complex64::new(-3.0, -3.0)));
        assert_eq!(r.value(1, 57), Some(Complex64::new(3.0, 3.0)));
        assert_eq!(r.value(2, 57), Some(Complex64::new(-3.0, -3.0)));
        assert_eq!(r.value(0, 53), KnownSymbols::std32().value(0, 53));
        assert_eq!(r.known_cells(), 40);
    }

    #[test]
    fn setting_std32_inner_pilots_restores_the_table_values() {
        let copies = KnownSymbols::std32_with(InnerPilots::CodeCopies {
            steal_code: StealCode::StolenLast,
            color_code: ColorCode::new(7).unwrap(),
        });
        assert_eq!(
            copies
                .with_inner_pilots(InnerPilots::Unknown)
                .with_inner_pilots(InnerPilots::Std32),
            KnownSymbols::std32()
        );
    }

    #[test]
    fn unknown_inner_pilots_drop_four_cells() {
        let r = KnownSymbols::std32_with(InnerPilots::Unknown);
        assert_eq!(r.known_cells(), 36);
        assert!(!r.is_known(1, 49) && !r.is_known(2, 57) && r.is_known(1, 41));
    }

    #[test]
    fn only_sync_is_known_on_all_subcarriers() {
        let r = KnownSymbols::std32();
        let all: Vec<usize> = (0..SLOT_SYMBOLS)
            .filter(|&p| r.is_known_on_all_subcarriers(p))
            .collect();
        assert_eq!(all, [0, 1, 2]);
    }

    #[test]
    fn deviating_cells_finds_a_rotated_pilot() {
        let r = KnownSymbols::std32();
        let mut slot = [[num_complex::Complex32::new(1.0, 0.0); SLOT_SYMBOLS]; SUBCARRIERS];
        for (sub, row) in slot.iter_mut().enumerate() {
            for (pos, cell) in row.iter_mut().enumerate() {
                if let Some(v) = r.value(sub, pos) {
                    *cell = num_complex::Complex32::new(v.re as f32, v.im as f32);
                }
            }
        }
        slot[2][49] *= num_complex::Complex32::new(0.0, 1.0);
        let nvar = [[0.1f32; SLOT_SYMBOLS]; SUBCARRIERS];
        let dev = deviating_cells([(&slot, &nvar)], &r, 15.0);
        assert_eq!(dev.len(), 1);
        assert_eq!((dev[0].sub, dev[0].pos), (2, 49));
        assert!((dev[0].offset_deg - 90.0).abs() < 1e-4);
    }
}
