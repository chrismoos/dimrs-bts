//! Assembling one downlink full-outbound slot (STD-32 Table 4.2.6.7-1).
//!
//! A slot is 60 symbol positions on 4 sub-carriers. 12 sync cells and 28 pilots hold the known
//! symbols of [`KnownSymbols`], 4 cells hold the color code twice, and the remaining 196 data
//! cells hold two real symbols each: the 56 SI-TU symbols of the SDB and the 336 NTU symbols of
//! the slot's channel. Every data cell is written on both axes, so the assembled slot has no
//! cell left at the origin.
//!
//! Positions 49 and 57 of sub-carriers 1 and 2 are set per slot from its SDB type by an
//! [`InnerPilotPolicy`], so a caller that fills in [`SlotPayload`] gets the default form with no
//! further work. [`SlotAssembler::assemble_with`] overrides the choice for one slot, and
//! [`SlotAssembler::from_reference`] transmits one fixed reference whatever the slot type.

use num_complex::Complex32;

use dimrs_coding::Slot;
use dimrs_coding::maps::{
    COLOR_CODE_CELLS, NTU_CELLS, SITU_CELLS, color_code_levels, write_real_symbols,
};
use dimrs_phy::{InnerPilots, KnownSymbols, SLOT_SYMBOLS, SUBCARRIERS};

use crate::inner_pilot_policy::InnerPilotPolicy;
use crate::slot_payload::{SlotPayload, SlotRealSymbols};

#[derive(Clone, Copy, Debug)]
enum InnerPilotSource {
    Policy(InnerPilotPolicy),
    AsGiven,
}

#[derive(Clone, Debug)]
pub struct SlotAssembler {
    base: KnownSymbols,
    /// `base` as transmitted values, zero on every data cell.
    base_lattice: Slot,
    inner_pilots: InnerPilotSource,
}

impl SlotAssembler {
    pub fn new() -> Self {
        Self::with_policy(InnerPilotPolicy::default())
    }

    pub fn with_policy(policy: InnerPilotPolicy) -> Self {
        Self::from_parts(KnownSymbols::std32(), InnerPilotSource::Policy(policy))
    }

    /// Assembler that transmits `reference` on the cells it knows, on every slot whatever its
    /// type. A cell the reference does not know and the slot map does not assign to a channel is
    /// transmitted as zero.
    pub fn from_reference(reference: &KnownSymbols) -> Self {
        Self::from_parts(reference.clone(), InnerPilotSource::AsGiven)
    }

    fn from_parts(base: KnownSymbols, inner_pilots: InnerPilotSource) -> Self {
        Self {
            base_lattice: lattice(&base),
            base,
            inner_pilots,
        }
    }

    pub fn policy(&self) -> Option<&InnerPilotPolicy> {
        match &self.inner_pilots {
            InnerPilotSource::Policy(p) => Some(p),
            InnerPilotSource::AsGiven => None,
        }
    }

    /// The sync and pilot set a receiver equalizes the slot of `rs` against.
    pub fn reference(&self, rs: &SlotRealSymbols) -> KnownSymbols {
        match self.inner_pilots_of(rs) {
            Some(inner) => self.base.clone().with_inner_pilots(inner),
            None => self.base.clone(),
        }
    }

    pub fn assemble(&self, rs: &SlotRealSymbols) -> Slot {
        match self.inner_pilots_of(rs) {
            Some(inner) => self.assemble_with(rs, inner),
            None => write_payload(self.base_lattice, rs),
        }
    }

    /// One slot holding `rs` with `inner` at positions 49 and 57 of sub-carriers 1 and 2,
    /// whatever the policy would have chosen.
    pub fn assemble_with(&self, rs: &SlotRealSymbols, inner: InnerPilots) -> Slot {
        write_payload(lattice(&self.base.clone().with_inner_pilots(inner)), rs)
    }

    pub fn assemble_payload(&self, payload: &SlotPayload) -> Slot {
        self.assemble(&payload.encode())
    }

    fn inner_pilots_of(&self, rs: &SlotRealSymbols) -> Option<InnerPilots> {
        match &self.inner_pilots {
            InnerPilotSource::Policy(p) => {
                Some(p.inner_pilots(rs.sdb_type, rs.steal_code, rs.color_code))
            }
            InnerPilotSource::AsGiven => None,
        }
    }
}

impl Default for SlotAssembler {
    fn default() -> Self {
        Self::new()
    }
}

fn lattice(reference: &KnownSymbols) -> Slot {
    std::array::from_fn(|sub| {
        std::array::from_fn(|pos| match reference.value(sub, pos) {
            Some(v) => Complex32::new(v.re as f32, v.im as f32),
            None => Complex32::new(0.0, 0.0),
        })
    })
}

fn write_payload(mut slot: Slot, rs: &SlotRealSymbols) -> Slot {
    write_real_symbols(&mut slot, &SITU_CELLS, &rs.situ.map(f32::from));
    write_real_symbols(&mut slot, &NTU_CELLS, &rs.ntu.map(f32::from));
    write_real_symbols(
        &mut slot,
        &COLOR_CODE_CELLS,
        &color_code_levels(rs.color_code).map(f32::from),
    );
    slot
}

pub fn silent_slot() -> Slot {
    [[Complex32::new(0.0, 0.0); SLOT_SYMBOLS]; SUBCARRIERS]
}

#[cfg(test)]
mod tests {
    use dimrs_coding::maps::{CellKind, SLOT_MAP, StealCode, color_code_copies, real_symbols};
    use dimrs_coding::sdb::SdbBits;
    use dimrs_coding::{ColorCode, SlotNumber};
    use dimrs_l2::SdbType;

    use super::*;
    use crate::inner_pilot_policy::InnerPilotForm;
    use crate::slot_payload::NtuPayload;

    fn real_symbol_set(sdb_type: SdbType) -> SlotRealSymbols {
        SlotRealSymbols {
            color_code: ColorCode::new(12).unwrap(),
            sdb_type,
            steal_code: StealCode::NoSteal,
            situ: std::array::from_fn(|i| [-3i8, -1, 1, 3][i % 4]),
            ntu: std::array::from_fn(|i| [1i8, 3, -3, -1][i % 4]),
        }
    }

    #[test]
    fn assembled_slot_reads_back_every_real_symbol() {
        let rs = real_symbol_set(SdbType::Bcch);
        let slot = SlotAssembler::new().assemble(&rs);
        assert_eq!(real_symbols(&slot, &SITU_CELLS), rs.situ.map(f32::from));
        assert_eq!(real_symbols(&slot, &NTU_CELLS), rs.ntu.map(f32::from));
        assert_eq!(
            color_code_copies(&real_symbols(&slot, &COLOR_CODE_CELLS)),
            [rs.color_code; 2]
        );
    }

    #[test]
    fn sync_and_pilot_cells_hold_the_reference_values() {
        let assembler = SlotAssembler::new();
        for sdb_type in [SdbType::Bcch, SdbType::Unassigned, SdbType::TchSingleUser] {
            let rs = real_symbol_set(sdb_type);
            let slot = assembler.assemble(&rs);
            let reference = assembler.reference(&rs);
            for (sub, row) in slot.iter().enumerate() {
                for (pos, &got) in row.iter().enumerate() {
                    let Some(want) = reference.value(sub, pos) else {
                        continue;
                    };
                    assert!(
                        (f64::from(got.re) - want.re).abs() < 1e-5
                            && (f64::from(got.im) - want.im).abs() < 1e-5,
                        "{sdb_type:?} sub {sub} pos {pos}: {got} vs {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_cell_is_left_at_the_origin() {
        let slot = SlotAssembler::new().assemble(&real_symbol_set(SdbType::Bcch));
        for (sub, row) in slot.iter().enumerate() {
            for (pos, cell) in row.iter().enumerate() {
                assert!(cell.norm_sqr() > 0.5, "sub {sub} pos {pos} empty");
            }
        }
    }

    #[test]
    fn the_default_policy_puts_code_copies_in_an_unassigned_slot_and_pilots_in_a_bcch_slot() {
        let assembler = SlotAssembler::new();
        let unassigned = assembler.assemble(&real_symbol_set(SdbType::Unassigned));
        assert_eq!(unassigned[1][49], Complex32::new(-3.0, -3.0));
        assert_eq!(unassigned[2][49], Complex32::new(-3.0, -3.0));
        assert_eq!(unassigned[1][57], Complex32::new(3.0, 3.0));
        assert_eq!(unassigned[2][57], Complex32::new(-3.0, -3.0));

        let bcch = assembler.assemble(&real_symbol_set(SdbType::Bcch));
        let std32 = SlotAssembler::from_reference(&KnownSymbols::std32())
            .assemble(&real_symbol_set(SdbType::Bcch));
        for sub in [1, 2] {
            for pos in [49, 57] {
                assert_eq!(bcch[sub][pos], std32[sub][pos], "sub {sub} pos {pos}");
            }
        }
    }

    #[test]
    fn the_slots_steal_code_reaches_the_copy_at_position_49() {
        let rs = SlotRealSymbols {
            steal_code: StealCode::StolenLast,
            ..real_symbol_set(SdbType::TchSingleUser)
        };
        let slot = SlotAssembler::new().assemble(&rs);
        assert_eq!(slot[1][49], Complex32::new(3.0, -3.0));
        assert_eq!(slot[2][49], Complex32::new(-3.0, 3.0));
        assert_eq!(slot[1][57], Complex32::new(3.0, 3.0));
        assert_eq!(slot[2][57], Complex32::new(-3.0, -3.0));
    }

    #[test]
    fn an_all_std32_policy_leaves_the_inner_pilots_alone_in_every_slot_type() {
        let assembler = SlotAssembler::with_policy(InnerPilotPolicy::all_std32());
        assert_eq!(
            assembler.policy().map(|p| p.form(SdbType::Unassigned)),
            Some(InnerPilotForm::Std32)
        );
        let slot = assembler.assemble(&real_symbol_set(SdbType::Unassigned));
        let std32 = SlotAssembler::from_reference(&KnownSymbols::std32())
            .assemble(&real_symbol_set(SdbType::Unassigned));
        assert_eq!(slot, std32);
    }

    #[test]
    fn assemble_with_overrides_the_policy_for_one_slot() {
        let assembler = SlotAssembler::new();
        let rs = real_symbol_set(SdbType::Unassigned);
        let slot = assembler.assemble_with(&rs, InnerPilots::Std32);
        let bcch = assembler.assemble(&real_symbol_set(SdbType::Bcch));
        for sub in [1, 2] {
            for pos in [49, 57] {
                assert_eq!(slot[sub][pos], bcch[sub][pos], "sub {sub} pos {pos}");
            }
        }
    }

    #[test]
    fn an_unknown_reference_cell_transmits_nothing() {
        let a = SlotAssembler::from_reference(&KnownSymbols::std32().without(0, 5));
        let slot = a.assemble(&real_symbol_set(SdbType::Unassigned));
        assert_eq!(slot[0][5], Complex32::new(0.0, 0.0));
        assert_eq!(SLOT_MAP[5][0], CellKind::Pilot);
        assert!(a.policy().is_none());
    }

    #[test]
    fn payload_assembly_matches_encoding_then_assembling() {
        let payload = SlotPayload {
            sn: SlotNumber::new(99).unwrap(),
            color_code: ColorCode::new(4).unwrap(),
            sdb: SdbBits::from_uint(0b1_0001 << 32),
            steal_code: StealCode::NoSteal,
            ntu: NtuPayload::RealSymbols(std::array::from_fn(|i| [3i8, -1][i % 2])),
        };
        let a = SlotAssembler::new();
        assert_eq!(a.assemble_payload(&payload), a.assemble(&payload.encode()));
    }

    #[test]
    fn a_silent_slot_has_no_energy() {
        assert!(
            silent_slot()
                .iter()
                .flatten()
                .all(|v| *v == Complex32::new(0.0, 0.0))
        );
    }
}
