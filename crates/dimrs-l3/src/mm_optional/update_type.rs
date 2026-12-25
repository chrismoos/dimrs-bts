//! STD-32 Tables 4.5.3.6-56/-61/-62 define the optional location updating type.

use serde::Serialize;

use super::LOCATION_UPDATING_TYPE_SELECTOR;
use crate::registration::LocationUpdateType;
use crate::{L3Error, encode};

const IEI_MASK: u8 = 0xF0;
const TYPE_MASK: u8 = 0x03;
const SPARE_SHIFT: u32 = 2;
const SPARE_MASK: u8 = 0x03;
const NORMAL: u8 = 0;
const PERIODIC: u8 = 1;
const IMSI_ATTACH: u8 = 2;
const RESERVED: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LocationUpdatingType {
    pub update_type: LocationUpdateType,
    pub spare_bits: u8,
}

impl LocationUpdatingType {
    pub fn parse(octet: u8) -> Result<Self, L3Error> {
        if octet & IEI_MASK != LOCATION_UPDATING_TYPE_SELECTOR {
            return Err(L3Error::NotEncodable {
                field: "location updating type IEI",
                value: u32::from(octet),
            });
        }
        Ok(Self {
            update_type: match octet & TYPE_MASK {
                NORMAL => LocationUpdateType::Normal,
                PERIODIC => LocationUpdateType::Periodic,
                IMSI_ATTACH => LocationUpdateType::ImsiAttach,
                _ => LocationUpdateType::Reserved,
            },
            spare_bits: (octet >> SPARE_SHIFT) & SPARE_MASK,
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.update_type == LocationUpdateType::Reserved
    }

    pub fn octet(&self) -> Result<u8, L3Error> {
        encode::fits(
            "location updating type spare bits",
            u32::from(self.spare_bits),
            u32::from(SPARE_MASK),
        )?;
        let value = match self.update_type {
            LocationUpdateType::Normal => NORMAL,
            LocationUpdateType::Periodic => PERIODIC,
            LocationUpdateType::ImsiAttach => IMSI_ATTACH,
            LocationUpdateType::Reserved => RESERVED,
        };
        Ok(LOCATION_UPDATING_TYPE_SELECTOR | self.spare_bits << SPARE_SHIFT | value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mm_optional::{self, MmOptionalIe};

    #[test]
    fn every_location_type_and_ignored_spare_combination_round_trips() {
        for octet in 0xE0..=0xEF {
            let parsed = LocationUpdatingType::parse(octet).unwrap();
            let expected = [
                LocationUpdateType::Normal,
                LocationUpdateType::Periodic,
                LocationUpdateType::ImsiAttach,
                LocationUpdateType::Reserved,
            ][usize::from(octet & 3)];
            assert_eq!(parsed.update_type, expected);
            assert_eq!(parsed.spare_bits, (octet >> 2) & 3);
            assert_eq!(parsed.octet().unwrap(), octet);
            assert_eq!(parsed.has_undecoded_elements(), octet & 3 == 3);
            let wire = [0x81, octet, 0xC2, 0x44, 0xE1, 0x15, 1, 2, 3];
            let elements = mm_optional::parse(&wire).unwrap();
            assert!(matches!(&elements[0], MmOptionalIe::Opaque { octets } if octets == &[0x81]));
            assert_eq!(elements[1], MmOptionalIe::LocationUpdatingType(parsed));
            assert!(matches!(&elements[2], MmOptionalIe::IdentityType { .. }));
            assert!(matches!(
                &elements[3],
                MmOptionalIe::RejectCause { value: 0xE1 }
            ));
            assert_eq!(elements.len(), 5);
            assert_eq!(
                elements
                    .iter()
                    .flat_map(|value| value.encode().unwrap())
                    .collect::<Vec<_>>(),
                wire
            );
        }
    }

    #[test]
    fn location_type_does_not_claim_other_prefixes_or_enter_opaque_payloads() {
        for octet in 0..=u8::MAX {
            assert_eq!(
                LocationUpdatingType::parse(octet).is_ok(),
                octet & 0xF0 == 0xE0
            );
        }
        let wire = [0x53, 3, 0xE1, 0xC2, 0x81, 0xE2];
        let parsed = mm_optional::parse(&wire).unwrap();
        assert!(matches!(&parsed[0], MmOptionalIe::Opaque { octets } if octets == &wire[..5]));
        assert_eq!(parsed.len(), 2);
        assert!(matches!(&parsed[1], MmOptionalIe::LocationUpdatingType(_)));
        assert_eq!(
            parsed
                .iter()
                .flat_map(|value| value.encode().unwrap())
                .collect::<Vec<_>>(),
            wire
        );
        let invalid = LocationUpdatingType {
            update_type: LocationUpdateType::Normal,
            spare_bits: 4,
        };
        assert!(invalid.octet().is_err());
    }
}
