//! STD-32 Table 4.5.3.6-47 packs three two-bit classes and two spare bits.
//! Sections 4.3.11.3, 4.3.12.4 and 4.3.13.5 define their code meanings.

use serde::Serialize;

use super::NeighborCell;
use crate::{L3Error, encode};

const CLASS_MASK: u8 = 0x03;
const RESELECTION_SHIFT: u32 = 6;
const HANDOVER_SHIFT: u32 = 4;
const RECONNECTION_SHIFT: u32 = 2;
const NOT_POSSIBLE: u8 = 0;
const CLASS_1: u8 = 1;
const CLASS_2: u8 = 2;
const CLASS_3: u8 = 3;
const RECONNECTION_POSSIBLE: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NeighborPriority {
    NotPossible,
    Class1,
    Class2,
    Class3,
}

impl NeighborPriority {
    fn from_bits(value: u8) -> Self {
        match value {
            NOT_POSSIBLE => Self::NotPossible,
            CLASS_1 => Self::Class1,
            CLASS_2 => Self::Class2,
            _ => Self::Class3,
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Self::NotPossible => NOT_POSSIBLE,
            Self::Class1 => CLASS_1,
            Self::Class2 => CLASS_2,
            Self::Class3 => CLASS_3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReconnectionClass {
    NotPossible,
    Possible,
    Other(u8),
}

impl ReconnectionClass {
    pub fn from_wire(value: u8) -> Self {
        match value {
            NOT_POSSIBLE => Self::NotPossible,
            RECONNECTION_POSSIBLE => Self::Possible,
            other => Self::Other(other),
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Self::NotPossible => NOT_POSSIBLE,
            Self::Possible => RECONNECTION_POSSIBLE,
            Self::Other(value) => value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct NeighborCellClassification {
    pub reselection: NeighborPriority,
    pub handover: NeighborPriority,
    pub reconnection: ReconnectionClass,
    pub spare_bits: u8,
}

impl NeighborCellClassification {
    pub fn from_octet(value: u8) -> Self {
        Self {
            reselection: NeighborPriority::from_bits((value >> RESELECTION_SHIFT) & CLASS_MASK),
            handover: NeighborPriority::from_bits((value >> HANDOVER_SHIFT) & CLASS_MASK),
            reconnection: ReconnectionClass::from_wire((value >> RECONNECTION_SHIFT) & CLASS_MASK),
            spare_bits: value & CLASS_MASK,
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        matches!(self.reconnection, ReconnectionClass::Other(_))
    }

    pub fn octet(&self) -> Result<u8, L3Error> {
        let reconnection = self.reconnection.wire();
        encode::fits(
            "neighbor reconnection class",
            u32::from(reconnection),
            u32::from(CLASS_MASK),
        )?;
        encode::fits(
            "neighbor class spare bits",
            u32::from(self.spare_bits),
            u32::from(CLASS_MASK),
        )?;
        if ReconnectionClass::from_wire(reconnection) != self.reconnection {
            return Err(L3Error::NotEncodable {
                field: "neighbor reconnection class variant",
                value: u32::from(reconnection),
            });
        }
        Ok(self.reselection.wire() << RESELECTION_SHIFT
            | self.handover.wire() << HANDOVER_SHIFT
            | reconnection << RECONNECTION_SHIFT
            | self.spare_bits)
    }
}

#[derive(Serialize)]
pub(super) struct NeighborCellDetails {
    classes: u8,
    color_code: u8,
    carrier: u16,
    classification: NeighborCellClassification,
}

impl From<NeighborCell> for NeighborCellDetails {
    fn from(cell: NeighborCell) -> Self {
        Self {
            classes: cell.classes,
            color_code: cell.color_code,
            carrier: cell.carrier,
            classification: cell.classification(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ie::Reader;
    use crate::optional_ie::{OptionalIe, read_optional_ies};

    #[test]
    fn neighbor_class_bit_positions_and_known_meanings_follow_the_standard() {
        assert_eq!(
            NeighborCellClassification::from_octet(0xE5),
            NeighborCellClassification {
                reselection: NeighborPriority::Class3,
                handover: NeighborPriority::Class2,
                reconnection: ReconnectionClass::Possible,
                spare_bits: 1,
            }
        );
        assert_eq!(
            NeighborCellClassification::from_octet(0),
            NeighborCellClassification {
                reselection: NeighborPriority::NotPossible,
                handover: NeighborPriority::NotPossible,
                reconnection: ReconnectionClass::NotPossible,
                spare_bits: 0,
            }
        );
    }

    #[test]
    fn all_neighbor_class_bytes_round_trip_and_only_undefined_reconnection_codes_are_partial() {
        for raw in 0..=u8::MAX {
            let classification = NeighborCellClassification::from_octet(raw);
            assert_eq!(classification.octet().unwrap(), raw);
            assert_eq!(classification.has_undecoded_elements(), (raw >> 2) & 3 >= 2);
            let wire = [0x6B, 5, 0x23, 0x42, raw, 0x43, 0x14];
            let fields = read_optional_ies(&mut Reader::new(&wire)).unwrap();
            assert_eq!(
                fields[0].has_undecoded_elements(),
                classification.has_undecoded_elements()
            );
            let mut encoded = Vec::new();
            fields[0].push_to(&mut encoded).unwrap();
            assert_eq!(encoded, wire);
            let OptionalIe::NeighborCellList(list) = &fields[0] else {
                panic!("neighbors")
            };
            assert_eq!(list.cells[0].classes, raw);
            assert_eq!(list.cells[0].classification(), classification);
        }
    }

    #[test]
    fn serialized_neighbor_retains_raw_fields_and_adds_named_classes() {
        let cell = NeighborCell {
            classes: 0xE5,
            color_code: 4,
            carrier: 788,
        };
        assert_eq!(
            serde_json::to_value(cell).unwrap(),
            serde_json::json!({
                "classes": 229, "color_code": 4, "carrier": 788,
                "classification": {
                    "reselection": "class3", "handover": "class2",
                    "reconnection": "possible", "spare_bits": 1
                }
            })
        );
    }

    #[test]
    fn class_encoders_reject_oversized_spare_bits_and_noncanonical_known_classes() {
        for reconnection in [
            ReconnectionClass::Other(0),
            ReconnectionClass::Other(1),
            ReconnectionClass::Other(4),
        ] {
            let value = NeighborCellClassification {
                reselection: NeighborPriority::Class1,
                handover: NeighborPriority::Class2,
                reconnection,
                spare_bits: 0,
            };
            assert!(value.octet().is_err());
        }
        let value = NeighborCellClassification {
            reselection: NeighborPriority::Class1,
            handover: NeighborPriority::Class2,
            reconnection: ReconnectionClass::Possible,
            spare_bits: 4,
        };
        assert!(value.octet().is_err());
    }
}
