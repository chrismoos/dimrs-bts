//! CCCH partial IDs. STD-32 leaves the algorithm to Layer 3, so this is the rule that US iDEN uses.
//!
//! Each CCCH PDU holds one Layer 3 message, zero padded to 11 octets, with no segment header.
//! The CCCH SDB includes one partial ID per PTU so a mobile can skip PTUs not addressed to it:
//! `(24-bit group or individual ID) mod 251 + 4`, range 4..254, with the fixed values below.

use crate::sdb::{CcchSdb, PcchInterleaves, Sdb, SdbPayload};

/// Partial ID of a null PDU. It is 0 exactly when the PTU is null.
pub const PARTIAL_ID_NULL: u8 = 0;
pub const PARTIAL_ID_IMMEDIATE_ASSIGNMENT: u8 = 2;
/// Partial ID of an Immediate Assignment Reject.
///
/// STD-32 does not specify it, and the cell has no mobile ID to derive a
/// partial ID from, because a Channel Request identifies its sender only by a Random Reference.
/// A mobile waiting for an answer to a Channel Request has to decode the Immediate Assignment
/// PTUs, so the Reject rides the same value.
pub const PARTIAL_ID_IMMEDIATE_ASSIGNMENT_REJECT: u8 = PARTIAL_ID_IMMEDIATE_ASSIGNMENT;
pub const PARTIAL_ID_PAGE_REQUEST: u8 = 3;

const PARTIAL_ID_MODULUS: u32 = 251;
const PARTIAL_ID_BASE: u32 = 4;
const ID_MASK: u32 = 0x00FF_FFFF;

/// Bits above 24 are ignored.
pub fn partial_id(id: u32) -> u8 {
    ((id & ID_MASK) % PARTIAL_ID_MODULUS + PARTIAL_ID_BASE) as u8
}

pub const CCCH_UNIT_OCTETS: usize = dimrs_coding::ptu::PTU_PDU_OCTETS;
/// Protocol units in a control slot (STD-32 §4.2.4.2 (2)).
pub const UNITS_PER_SLOT: usize = dimrs_coding::interleave::DL_PTUS_PER_NTU;

/// The constructors are the only way to build one, so the octets and the partial ID its slot
/// descriptor announces always agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CcchUnit {
    octets: [u8; CCCH_UNIT_OCTETS],
    partial_id: u8,
}

impl CcchUnit {
    /// A caller holding a decoded Layer 3 message gets the partial ID from
    /// `dimrs_l3::CcchMessage::partial_id`, which applies the same rule as the constructors below.
    pub const fn new(octets: [u8; CCCH_UNIT_OCTETS], partial_id: u8) -> Self {
        Self { octets, partial_id }
    }

    pub const fn null() -> Self {
        Self::new([0; CCCH_UNIT_OCTETS], PARTIAL_ID_NULL)
    }

    pub fn addressed(octets: [u8; CCCH_UNIT_OCTETS], id: u32) -> Self {
        Self::new(octets, partial_id(id))
    }

    pub fn immediate_assignment(octets: [u8; CCCH_UNIT_OCTETS]) -> Self {
        Self::new(octets, PARTIAL_ID_IMMEDIATE_ASSIGNMENT)
    }

    /// Uses the Immediate Assignment's partial ID. See
    /// [`PARTIAL_ID_IMMEDIATE_ASSIGNMENT_REJECT`].
    pub fn immediate_assignment_reject(octets: [u8; CCCH_UNIT_OCTETS]) -> Self {
        Self::new(octets, PARTIAL_ID_IMMEDIATE_ASSIGNMENT_REJECT)
    }

    pub fn page_request(octets: [u8; CCCH_UNIT_OCTETS]) -> Self {
        Self::new(octets, PARTIAL_ID_PAGE_REQUEST)
    }

    pub fn octets(&self) -> &[u8; CCCH_UNIT_OCTETS] {
        &self.octets
    }

    pub fn partial_id(&self) -> u8 {
        self.partial_id
    }

    pub fn is_null(&self) -> bool {
        self.partial_id == PARTIAL_ID_NULL
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CcchSlot {
    units: [CcchUnit; UNITS_PER_SLOT],
}

impl Default for CcchSlot {
    fn default() -> Self {
        Self {
            units: [CcchUnit::null(); UNITS_PER_SLOT],
        }
    }
}

impl CcchSlot {
    pub fn new() -> Self {
        Self::default()
    }

    pub const fn from_units(units: [CcchUnit; UNITS_PER_SLOT]) -> Self {
        Self { units }
    }

    pub fn units(&self) -> &[CcchUnit; UNITS_PER_SLOT] {
        &self.units
    }

    /// Returns `unit` when all three units are taken.
    #[must_use = "a rejected unit has to be scheduled in a later slot"]
    pub fn place(&mut self, unit: CcchUnit) -> Option<CcchUnit> {
        match self.units.iter_mut().find(|u| u.is_null()) {
            Some(free) => {
                *free = unit;
                None
            }
            None => Some(unit),
        }
    }

    pub fn pdus(&self) -> [[u8; CCCH_UNIT_OCTETS]; UNITS_PER_SLOT] {
        self.units.map(|u| u.octets)
    }

    /// Placed in bits 13–36 of the slot's $2 SDB.
    pub fn partial_ids(&self) -> [u8; UNITS_PER_SLOT] {
        self.units.map(|u| u.partial_id)
    }

    /// `c` is the C bit, set when the carrier holds the PCCH.
    pub fn sdb(&self, c: bool, interleaves: PcchInterleaves) -> Sdb {
        Sdb {
            c,
            payload: SdbPayload::Ccch(CcchSdb {
                interleaves,
                partial_ids: self.partial_ids(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_ids_are_the_id_modulo_251_plus_4() {
        assert_eq!(partial_id(0x12_3456), 47);
        assert_eq!(partial_id(0x65_4321), 136);
        assert_eq!(partial_id(0x00_0064), 104);
        assert_eq!(partial_id(0x00_00FA), 254);
    }

    #[test]
    fn a_slot_fills_three_units_then_rejects_the_fourth() {
        let unit = |fill| CcchUnit::addressed([fill; CCCH_UNIT_OCTETS], 0x12_3456);
        let mut slot = CcchSlot::new();
        assert_eq!(slot.partial_ids(), [0, 0, 0]);
        assert_eq!(
            slot.place(CcchUnit::page_request([1; CCCH_UNIT_OCTETS])),
            None
        );
        assert_eq!(slot.place(unit(2)), None);
        assert_eq!(
            slot.place(CcchUnit::immediate_assignment([3; CCCH_UNIT_OCTETS])),
            None
        );
        assert_eq!(slot.place(unit(4)), Some(unit(4)));
        assert_eq!(slot.partial_ids(), [3, 47, 2]);
        assert_eq!(slot.pdus()[1], [2; CCCH_UNIT_OCTETS]);
    }

    #[test]
    fn a_slot_descriptor_carries_the_partial_ids() {
        let interleaves = PcchInterleaves {
            pcch_interleave: 6,
            bcch_interleave: 4,
        };
        let mut slot = CcchSlot::new();
        assert_eq!(
            slot.place(CcchUnit::immediate_assignment([0; CCCH_UNIT_OCTETS])),
            None
        );
        let sdb = slot.sdb(true, interleaves);
        let bits = sdb.to_descrambled().unwrap();
        assert_eq!(Sdb::from_descrambled(&bits), sdb);
        assert_eq!(bits.uint(13, 8), 2);
    }
}
