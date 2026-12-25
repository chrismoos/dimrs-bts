//! STD-32 §4.5.3.6(1)(C) places tagged optional IEs after mandatory message fields.
//! Undefined untagged Option fields must be consumed separately before using this parser.

use serde::Serialize;

use super::{OptionalIe, read_optional_ies};
use crate::{L3Error, ie::Reader};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RrOptionalFields {
    pub ies: Vec<OptionalIe>,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

impl RrOptionalFields {
    pub fn from_octets(octets: &[u8]) -> Self {
        let mut reader = Reader::new(octets);
        match read_optional_ies(&mut reader) {
            Ok(ies) => Self {
                ies,
                trailing: reader.rest().to_vec(),
            },
            Err(_) => Self {
                ies: Vec::new(),
                trailing: octets.to_vec(),
            },
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.trailing.is_empty() || self.ies.iter().any(OptionalIe::has_undecoded_elements)
    }

    pub fn octets(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = Vec::new();
        for (index, ie) in self.ies.iter().enumerate() {
            if matches!(ie, OptionalIe::OpaqueTail { .. })
                && (index + 1 != self.ies.len() || !self.trailing.is_empty())
            {
                return Err(L3Error::NotEncodable {
                    field: "opaque RR tail position",
                    value: u32::try_from(index).unwrap_or(u32::MAX),
                });
            }
            ie.push_to(&mut out)?;
        }
        out.extend(&self.trailing);
        if Self::from_octets(&out) != *self {
            return Err(L3Error::NotEncodable {
                field: "RR optional field boundary",
                value: out.len() as u32,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_rr_tail_preserves_repeated_fields_order_and_common_identity_without_inference() {
        let raw = [
            0x17, 5, 0xF4, 0x12, 0x34, 0x56, 0x78, 0x72, 9, 0x74, 0xA1, 0x75, 1, 0x75, 2,
        ];
        let fields = RrOptionalFields::from_octets(&raw);
        assert_eq!(fields.ies.len(), 5);
        assert!(fields.trailing.is_empty());
        assert!(!fields.has_undecoded_elements());
        assert_eq!(fields.octets().unwrap(), raw);
    }

    #[test]
    fn malformed_unknown_and_ambiguous_tails_remain_partial_and_exact() {
        for raw in [
            vec![0x74],
            vec![0x72, 9, 0x74],
            vec![0x65, 1, 0],
            vec![0x7E, 2, 1],
            vec![0x7E, 1, 0],
            vec![0x71, 0],
            vec![0x74, 0xF0],
            vec![0],
            vec![0, 0x72, 9],
            vec![0x6F, 0, 0x6D, 0xA1, 0x1C, 0x31, 5],
            vec![0x70, 0, 0x6D, 0xA1, 0x1C, 0x31, 5],
        ] {
            let fields = RrOptionalFields::from_octets(&raw);
            assert!(fields.has_undecoded_elements());
            assert_eq!(fields.octets().unwrap(), raw);
        }
    }

    #[test]
    fn encoders_reject_fields_after_opaque_tail_or_unread_terminator() {
        for ies in [
            vec![
                OptionalIe::OpaqueTail { octets: vec![0x70] },
                OptionalIe::ServiceAreaId { value: 9 },
            ],
            vec![OptionalIe::Unknown {
                iei: 0,
                value: vec![],
            }],
        ] {
            assert!(
                RrOptionalFields {
                    ies,
                    trailing: Vec::new()
                }
                .octets()
                .is_err()
            );
        }
        assert!(
            RrOptionalFields {
                ies: vec![OptionalIe::OpaqueTail { octets: vec![0x6F] }],
                trailing: vec![0],
            }
            .octets()
            .is_err()
        );
    }
}
