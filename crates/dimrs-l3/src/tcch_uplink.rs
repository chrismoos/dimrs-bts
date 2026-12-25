//! STD-32 Tables 4.5.2.1-2/-22/-49 define uplink TCCH access and private update bodies.
//! Tables 4.5.3.5-2/-3 assign their PD/type pairs. Remaining bytes retain no assumed padding meaning.

use serde::Serialize;

use crate::{Header, L3Error, ProtocolDiscriminator, encode, header::HEADER_OCTETS, ie::Reader};

const PRIVATE_UPDATE: u8 = 0x20;
const ASSIGNMENT_ACCESS: u8 = 0x29;
const HANDOVER_ACCESS: u8 = 0x2A;
const RESERVED_TYPE_BIT: u8 = 0x80;
const FIELD_MAX: u32 = 0x00FF_FFFF;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "message", rename_all = "snake_case")]
#[non_exhaustive]
pub enum TcchUplinkBody {
    PrivateCallUpdateRequest { individual_id: u32 },
    AssignmentAccess { random_reference: u32 },
    HandoverAccess { random_reference: u32 },
}

impl TcchUplinkBody {
    pub fn name(&self) -> &'static str {
        match self {
            Self::PrivateCallUpdateRequest { .. } => "Private Call Update Request",
            Self::AssignmentAccess { .. } => "Assignment Access",
            Self::HandoverAccess { .. } => "Handover Access",
        }
    }

    fn profile(&self) -> (ProtocolDiscriminator, u8) {
        match self {
            Self::PrivateCallUpdateRequest { .. } => {
                (ProtocolDiscriminator::RadioResource2, PRIVATE_UPDATE)
            }
            Self::AssignmentAccess { .. } => {
                (ProtocolDiscriminator::RadioResource, ASSIGNMENT_ACCESS)
            }
            Self::HandoverAccess { .. } => (ProtocolDiscriminator::RadioResource, HANDOVER_ACCESS),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TcchUplinkPdu {
    pub header: Header,
    #[serde(flatten)]
    pub body: TcchUplinkBody,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

impl TcchUplinkPdu {
    pub fn new(body: TcchUplinkBody) -> Self {
        let (pd, message_type) = body.profile();
        Self {
            header: Header {
                pd,
                ti: 0,
                ns: false,
                message_type,
            },
            body,
            trailing: Vec::new(),
        }
    }

    pub fn parse(raw: &[u8]) -> Result<Option<Self>, L3Error> {
        let header = Header::parse(raw)?;
        if raw[1] & RESERVED_TYPE_BIT != 0 {
            return Ok(None);
        }
        let mut reader = Reader::new(&raw[HEADER_OCTETS..]);
        let body = match (header.pd, header.message_type) {
            (ProtocolDiscriminator::RadioResource2, PRIVATE_UPDATE) => {
                TcchUplinkBody::PrivateCallUpdateRequest {
                    individual_id: reader.u24()?,
                }
            }
            (ProtocolDiscriminator::RadioResource, ASSIGNMENT_ACCESS) => {
                TcchUplinkBody::AssignmentAccess {
                    random_reference: reader.u24()?,
                }
            }
            (ProtocolDiscriminator::RadioResource, HANDOVER_ACCESS) => {
                TcchUplinkBody::HandoverAccess {
                    random_reference: reader.u24()?,
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(Self {
            header,
            body,
            trailing: reader.rest().to_vec(),
        }))
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.trailing.is_empty()
    }

    /// New TCCH transmissions use unused TI and N(S) fields zero. Replay can preserve received bits.
    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        if self.body.profile() != (self.header.pd, self.header.message_type) {
            return Err(L3Error::NotEncodable {
                field: "uplink TCCH message profile",
                value: u32::from(self.header.message_type),
            });
        }
        encode::fits(
            "uplink TCCH transaction identifier",
            u32::from(self.header.ti),
            encode::NIBBLE_MAX,
        )?;
        let value = match self.body {
            TcchUplinkBody::PrivateCallUpdateRequest { individual_id } => individual_id,
            TcchUplinkBody::AssignmentAccess { random_reference }
            | TcchUplinkBody::HandoverAccess { random_reference } => random_reference,
        };
        let value = encode::fits("uplink TCCH 24-bit value", value, FIELD_MAX)?.to_be_bytes();
        let mut raw = self.header.octets().to_vec();
        raw.extend(&value[1..]);
        raw.extend(&self.trailing);
        Ok(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tcch_update_and_access_messages_preserve_all_header_fields_and_uninterpreted_tails() {
        for (pd, kind, name) in [
            (7, 0x20, "Private Call Update Request"),
            (6, 0x29, "Assignment Access"),
            (6, 0x2A, "Handover Access"),
        ] {
            for ti in 0..16 {
                for ns in [false, true] {
                    for tail in [vec![], vec![0; 6], vec![0x17, 5, 0xF4, 1, 2, 3, 4]] {
                        let mut raw = vec![
                            (ti << 4) | pd,
                            kind | if ns { 0x40 } else { 0 },
                            0x12,
                            0x34,
                            0x56,
                        ];
                        raw.extend(&tail);
                        let parsed = TcchUplinkPdu::parse(&raw).unwrap().unwrap();
                        assert_eq!(parsed.body.name(), name);
                        assert_eq!(parsed.trailing, tail);
                        assert_eq!(parsed.has_undecoded_elements(), !tail.is_empty());
                        assert_eq!(parsed.encode().unwrap(), raw);
                    }
                }
            }
        }
    }

    #[test]
    fn tcch_constructors_select_the_standard_profile_and_zero_unused_header_fields() {
        for (body, raw) in [
            (
                TcchUplinkBody::PrivateCallUpdateRequest {
                    individual_id: 0x123456,
                },
                [7, 0x20, 0x12, 0x34, 0x56],
            ),
            (
                TcchUplinkBody::AssignmentAccess {
                    random_reference: 0x123456,
                },
                [6, 0x29, 0x12, 0x34, 0x56],
            ),
            (
                TcchUplinkBody::HandoverAccess {
                    random_reference: 0x123456,
                },
                [6, 0x2A, 0x12, 0x34, 0x56],
            ),
        ] {
            assert_eq!(TcchUplinkPdu::new(body).encode().unwrap(), raw);
        }
    }

    #[test]
    fn tcch_mandatory_fields_namespaces_and_encoder_bounds_are_checked() {
        for prefix in [vec![7, 0x20], vec![6, 0x29], vec![6, 0x2A]] {
            for count in 0..3 {
                let mut raw = prefix.clone();
                raw.extend(vec![0; count]);
                assert!(TcchUplinkPdu::parse(&raw).is_err());
            }
        }
        for raw in [
            vec![6, 0x20, 0, 0, 1],
            vec![7, 0x29, 0, 0, 1],
            vec![7, 0x16, 0, 0, 1],
            vec![7, 0xA0, 0, 0, 1],
            vec![7, 0xE0, 0, 0, 1],
            vec![3, 0x20, 0, 0, 1],
        ] {
            assert!(TcchUplinkPdu::parse(&raw).unwrap().is_none());
        }
        let parsed = TcchUplinkPdu::parse(&[7, 0x20, 0, 0, 1]).unwrap().unwrap();
        let mut invalid = parsed.clone();
        invalid.header.ti = 16;
        assert!(invalid.encode().is_err());
        invalid = parsed.clone();
        invalid.header.message_type = 0xA0;
        assert!(invalid.encode().is_err());
        invalid = parsed.clone();
        invalid.header.pd = ProtocolDiscriminator::RadioResource;
        assert!(invalid.encode().is_err());
        invalid = parsed;
        invalid.body = TcchUplinkBody::PrivateCallUpdateRequest {
            individual_id: 0x01000000,
        };
        assert!(invalid.encode().is_err());
    }
}
