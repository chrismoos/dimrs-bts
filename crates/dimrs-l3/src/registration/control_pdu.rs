//! STD-32 Tables 4.5.2.2-3/-4 and GSM 04.08 §§9.2.10, 9.2.13–14 define fixed control fields.
//! US registration type octets retain bit 8. Unknown extensions are not interpreted as tagged IEs.

use serde::Serialize;

use super::{
    HEADER_OCTETS, IDENTITY_REQUEST, LOCATION_UPDATE_ACCEPT, LOCATION_UPDATE_REJECT, MM_PD,
    MM_SEQUENCE_BIT, NIBBLE_BITS, NIBBLE_MASK, REGISTRATION_REJECT, RegistrationControl,
    STD_REGISTRATION_COMPLETE, STD_REGISTRATION_REQUIRED, TMSI_REALLOCATION_COMPLETE,
    US_REGISTRATION_COMPLETE, US_REGISTRATION_REJECT,
};
use crate::{L3Error, encode, ie::Reader};

const ONE_VALUE_OCTET: usize = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RegistrationControlPdu {
    /// Header octet 0 bits 8–5, retained without imposing GSM skip-indicator semantics on iDEN.
    pub header_upper_nibble: u8,
    pub message_type_octet: u8,
    #[serde(flatten)]
    pub control: RegistrationControl,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub unparsed_extensions: Vec<u8>,
}

impl RegistrationControlPdu {
    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(raw);
        let [first, kind] = reader.array()?;
        if first & NIBBLE_MASK != MM_PD {
            return Err(L3Error::NotEncodable {
                field: "registration control protocol discriminator",
                value: u32::from(first),
            });
        }
        let base_kind = kind & !MM_SEQUENCE_BIT;
        let (control, unparsed_extensions) = if base_kind == LOCATION_UPDATE_ACCEPT {
            (RegistrationControl::parse(raw)?, Vec::new())
        } else {
            let length = match base_kind {
                IDENTITY_REQUEST
                | LOCATION_UPDATE_REJECT
                | REGISTRATION_REJECT
                | US_REGISTRATION_REJECT => ONE_VALUE_OCTET,
                STD_REGISTRATION_REQUIRED
                | STD_REGISTRATION_COMPLETE
                | US_REGISTRATION_COMPLETE
                | TMSI_REALLOCATION_COMPLETE => 0,
                _ => {
                    return Err(L3Error::NotEncodable {
                        field: "registration control message type",
                        value: u32::from(kind),
                    });
                }
            };
            reader.take(length)?;
            (
                RegistrationControl::parse(&raw[..HEADER_OCTETS + length])?,
                reader.rest().to_vec(),
            )
        };
        Ok(Self {
            header_upper_nibble: first >> NIBBLE_BITS,
            message_type_octet: kind,
            control,
            unparsed_extensions,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        encode::fits(
            "registration header upper nibble",
            u32::from(self.header_upper_nibble),
            encode::NIBBLE_MAX,
        )?;
        let mut raw = self.control.encode(self.message_type_octet)?;
        raw[0] = (self.header_upper_nibble << NIBBLE_BITS) | MM_PD;
        raw.extend(&self.unparsed_extensions);
        if Self::parse(&raw)? != *self {
            return Err(L3Error::NotEncodable {
                field: "registration control extension boundary",
                value: self.unparsed_extensions.len() as u32,
            });
        }
        Ok(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_control_retains_every_header_nibble_sequence_and_us_type_marker() {
        for prefix in [
            vec![5, 0x18, 1],
            vec![5, 0x04, 3],
            vec![5, 0x33, 3],
            vec![5, 0x83, 3],
            vec![5, 0x32],
            vec![5, 0x82],
            vec![5, 0x1B],
            vec![5, 0x34],
        ] {
            for upper in 0..16 {
                for sequence in [false, true] {
                    for tail in [vec![], vec![0, 0x17, 5, 0xF4, 1, 2, 3, 4]] {
                        let mut raw = prefix.clone();
                        raw[0] = (upper << 4) | 5;
                        if sequence {
                            raw[1] |= 0x40;
                        }
                        raw.extend(&tail);
                        let parsed = RegistrationControlPdu::parse(&raw).unwrap();
                        assert_eq!(parsed.unparsed_extensions, tail);
                        assert_eq!(parsed.encode().unwrap(), raw);
                        assert_eq!(RegistrationControl::parse(&raw).is_ok(), tail.is_empty());
                    }
                }
            }
        }
    }

    #[test]
    fn location_accept_extensions_keep_the_existing_control_boundary() {
        let raw = [
            0xA5, 0x42, 0x13, 0xF6, 0x10, 0, 50, 0x17, 5, 0xF4, 0x70, 0, 0, 1, 0xA1,
        ];
        let parsed = RegistrationControlPdu::parse(&raw).unwrap();
        assert!(parsed.unparsed_extensions.is_empty());
        assert_eq!(parsed.encode().unwrap(), raw);
        let mut invalid = parsed.clone();
        invalid.unparsed_extensions.push(0xA2);
        assert!(invalid.encode().is_err());
        invalid = parsed;
        invalid.header_upper_nibble = 16;
        assert!(invalid.encode().is_err());
    }

    #[test]
    fn wrong_namespaces_truncations_and_reserved_aliases_are_not_reinterpreted() {
        for raw in [
            vec![],
            vec![5],
            vec![5, 0x18],
            vec![5, 0x33],
            vec![5, 0x83],
            vec![5, 0x02],
            vec![6, 0x34],
            vec![5, 0x94, 0],
            vec![5, 0xB4],
            vec![5, 0xF4],
        ] {
            assert!(RegistrationControlPdu::parse(&raw).is_err());
        }
    }
}
