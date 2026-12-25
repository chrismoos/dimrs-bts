//! STD-32 Tables 4.5.2.1-40/-41/-48 define private-call paging and origination bodies.
//! Tables 4.5.2.1-35/-36/-37/-42/-43 define completion, EOT and proceeding bodies.
//! Table 4.5.3.5-3 assigns their RR2 message types.

use serde::Serialize;

use crate::dispatch_control::{FLEET_MEMBER_OCTETS, FleetMemberId};
use crate::{L3Error, ProtocolDiscriminator, encode, header::HEADER_OCTETS, ie::Reader};

pub const PROCEEDING_ORIGINATOR: u8 = 0x19;
pub const PROCEEDING_TARGET: u8 = 0x1D;
pub const END_OF_TRANSMISSION: u8 = 0x1F;
pub const COMPLETE_ORIGINATOR: u8 = 0x21;
pub const COMPLETE_TARGET: u8 = 0x22;
pub const REQUEST: u8 = 0x18;
pub const PAGING_REQUEST: u8 = 0x1B;
pub const PAGING_RESPONSE: u8 = 0x1C;
const INDIVIDUAL_ID_MAX: u32 = 0x00FF_FFFF;
const INDIVIDUAL_ID_OCTETS: usize = 3;
const ADDRESS_END: usize = HEADER_OCTETS + INDIVIDUAL_ID_OCTETS;
const FLEET_END: usize = ADDRESS_END + FLEET_MEMBER_OCTETS;
const COMPLETE_BODY_END: usize = ADDRESS_END + 1;
pub const PROCEEDING_TRAILING_OCTETS: usize = crate::ccch::CCCH_PDU_OCTETS - ADDRESS_END;
pub const COMPLETE_TRAILING_OCTETS: usize = crate::ccch::CCCH_PDU_OCTETS - COMPLETE_BODY_END;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PrivateCallRequest {
    pub originator_id: u32,
    pub target: FleetMemberId,
}

impl PrivateCallRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            originator_id: reader.u24()?,
            target: FleetMemberId::read(reader)?,
        })
    }

    pub fn encode(&self) -> Result<[u8; crate::rach::RACH_PDU_OCTETS], L3Error> {
        encode_addresses(REQUEST, self.originator_id, self.target)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PrivateCallPaging {
    pub target_id: u32,
    pub originator: FleetMemberId,
}

impl PrivateCallPaging {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            target_id: reader.u24()?,
            originator: FleetMemberId::read(reader)?,
        })
    }

    pub fn encode_request(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        encode_addresses(PAGING_REQUEST, self.target_id, self.originator)
    }

    pub fn encode_response(&self) -> Result<[u8; crate::rach::RACH_PDU_OCTETS], L3Error> {
        encode_addresses(PAGING_RESPONSE, self.target_id, self.originator)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PrivateCallProceeding {
    pub individual_id: u32,
    pub trailing: crate::octet_string::OctetString<PROCEEDING_TRAILING_OCTETS>,
}

impl PrivateCallProceeding {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            individual_id: reader.u24()?,
            trailing: crate::octet_string::OctetString::new(reader.rest()),
        })
    }

    pub fn encode_originator(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        self.encode(PROCEEDING_ORIGINATOR)
    }

    pub fn encode_target(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        self.encode(PROCEEDING_TARGET)
    }

    fn encode(&self, message_type: u8) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        let id = encode::fits(
            "private-call individual ID",
            self.individual_id,
            INDIVIDUAL_ID_MAX,
        )?
        .to_be_bytes();
        let mut out = [0; crate::ccch::CCCH_PDU_OCTETS];
        out[0] = ProtocolDiscriminator::RadioResource2.wire();
        out[1] = message_type;
        out[HEADER_OCTETS..ADDRESS_END].copy_from_slice(&id[1..]);
        out[ADDRESS_END..ADDRESS_END + self.trailing.as_slice().len()]
            .copy_from_slice(self.trailing.as_slice());
        Ok(out)
    }
}

pub fn encode_end_of_transmission() -> [u8; HEADER_OCTETS] {
    [
        ProtocolDiscriminator::RadioResource2.wire(),
        END_OF_TRANSMISSION,
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PrivateCallComplete {
    pub individual_id: u32,
    pub rr_cause: u8,
    pub trailing: crate::octet_string::OctetString<COMPLETE_TRAILING_OCTETS>,
}

impl PrivateCallComplete {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            individual_id: reader.u24()?,
            rr_cause: reader.u8()?,
            trailing: crate::octet_string::OctetString::new(reader.rest()),
        })
    }

    pub fn encode_originator(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        self.encode(COMPLETE_ORIGINATOR)
    }

    pub fn encode_target(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        self.encode(COMPLETE_TARGET)
    }

    fn encode(&self, message_type: u8) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        let id = encode::fits(
            "private-call individual ID",
            self.individual_id,
            INDIVIDUAL_ID_MAX,
        )?
        .to_be_bytes();
        let mut out = [0; crate::ccch::CCCH_PDU_OCTETS];
        out[0] = ProtocolDiscriminator::RadioResource2.wire();
        out[1] = message_type;
        out[HEADER_OCTETS..ADDRESS_END].copy_from_slice(&id[1..]);
        out[ADDRESS_END] = self.rr_cause;
        out[COMPLETE_BODY_END..COMPLETE_BODY_END + self.trailing.as_slice().len()]
            .copy_from_slice(self.trailing.as_slice());
        Ok(out)
    }
}

fn encode_addresses(
    message_type: u8,
    individual_id: u32,
    fleet: FleetMemberId,
) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
    let id = encode::fits(
        "private-call individual ID",
        individual_id,
        INDIVIDUAL_ID_MAX,
    )?
    .to_be_bytes();
    let mut out = [0; crate::ccch::CCCH_PDU_OCTETS];
    out[0] = ProtocolDiscriminator::RadioResource2.wire();
    out[1] = message_type;
    out[HEADER_OCTETS..ADDRESS_END].copy_from_slice(&id[1..]);
    out[ADDRESS_END..FLEET_END].copy_from_slice(&fleet.octets()?);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CcchMessage, RachMessage};

    const REQUEST_BYTES: [u8; 11] = [7, 0x18, 0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF, 0x98, 0x76, 0];

    #[test]
    fn private_addresses_preserve_endpoint_roles_and_big_endian_fields() {
        let request = PrivateCallRequest {
            originator_id: 0x123456,
            target: FleetMemberId {
                fleet_member_id: 0xABCDEF,
                extension: 0x9876,
            },
        };
        assert_eq!(request.encode().unwrap(), REQUEST_BYTES);
        assert_eq!(
            RachMessage::parse(&REQUEST_BYTES).unwrap(),
            RachMessage::PrivateCallRequest(request)
        );
        let page = PrivateCallPaging {
            target_id: request.originator_id,
            originator: request.target,
        };
        let mut bytes = REQUEST_BYTES;
        bytes[1] = 0x1B;
        assert_eq!(page.encode_request().unwrap(), bytes);
        let parsed = CcchMessage::parse(&bytes).unwrap();
        assert_eq!(parsed, CcchMessage::PrivateCallPagingRequest(page));
        assert_eq!(parsed.partial_id(), None);
        bytes[1] = 0x1C;
        assert_eq!(page.encode_response().unwrap(), bytes);
        assert_eq!(
            RachMessage::parse(&bytes).unwrap(),
            RachMessage::PrivateCallPagingResponse(page)
        );
    }

    #[test]
    fn private_messages_reject_truncation_and_keep_extensions_opaque() {
        for kind in [0x18, 0x1B, 0x1C] {
            let mut bytes = REQUEST_BYTES;
            bytes[1] = kind;
            for length in 2..10 {
                if kind == 0x1B {
                    assert!(CcchMessage::parse(&bytes[..length]).is_err());
                } else {
                    assert!(RachMessage::parse(&bytes[..length]).is_err());
                }
            }
            bytes[10] = 0x55;
            if kind == 0x1B {
                let CcchMessage::Other { body, .. } = CcchMessage::parse(&bytes).unwrap() else {
                    panic!("extension accepted")
                };
                assert_eq!(body.as_slice(), &bytes[2..]);
            } else {
                let RachMessage::Other { body, .. } = RachMessage::parse(&bytes).unwrap() else {
                    panic!("extension accepted")
                };
                assert_eq!(body.as_slice(), &bytes[2..]);
            }
        }
    }

    #[test]
    fn reserved_header_bits_do_not_alias_private_messages() {
        for kind in [0x18, 0x1B, 0x1C] {
            for (header, message_type) in [(0x17, kind), (7, kind | 0x80)] {
                let mut bytes = REQUEST_BYTES;
                bytes[0] = header;
                bytes[1] = message_type;
                if kind == 0x1B {
                    assert!(matches!(
                        CcchMessage::parse(&bytes).unwrap(),
                        CcchMessage::Other { .. }
                    ));
                } else {
                    assert!(matches!(
                        RachMessage::parse(&bytes).unwrap(),
                        RachMessage::Other { .. }
                    ));
                }
            }
        }
    }

    #[test]
    fn private_address_encoders_reject_overflow() {
        let fleet = FleetMemberId {
            fleet_member_id: 0x01000000,
            extension: 0,
        };
        assert!(
            PrivateCallRequest {
                originator_id: 1,
                target: fleet
            }
            .encode()
            .is_err()
        );
        let fleet = FleetMemberId {
            fleet_member_id: 1,
            extension: 0,
        };
        assert!(
            PrivateCallRequest {
                originator_id: 0x01000000,
                target: fleet
            }
            .encode()
            .is_err()
        );
        let page = PrivateCallPaging {
            target_id: 0x01000000,
            originator: fleet,
        };
        assert!(page.encode_request().is_err());
        assert!(page.encode_response().is_err());
    }
    #[test]
    fn private_completion_wire_bytes_preserve_endpoint_role_cause_and_opaque_tail() {
        for kind in [0x21, 0x22] {
            let raw = [7, kind, 0x12, 0x34, 0x56, 0x80, 0, 0xAB, 0xCD, 0xEF, 0xFF];
            let complete = PrivateCallComplete {
                individual_id: 0x123456,
                rr_cause: 0x80,
                trailing: crate::octet_string::OctetString::new(&raw[6..]),
            };
            let message = if kind == 0x21 {
                CcchMessage::PrivateCallCompleteOriginator(complete)
            } else {
                CcchMessage::PrivateCallCompleteTarget(complete)
            };
            assert_eq!(CcchMessage::parse(&raw).unwrap(), message);
            assert_eq!(message.encode().unwrap().unwrap(), raw);
            assert_eq!(
                message.message_key(),
                Some((ProtocolDiscriminator::RadioResource2, kind))
            );
            assert_eq!(message.partial_id(), None);
            assert!(matches!(
                RachMessage::parse(&raw).unwrap(),
                RachMessage::Other { .. }
            ));
        }
    }

    #[test]
    fn private_completion_cause_codes_stay_numeric_and_ids_enforce_twenty_four_bits() {
        for cause in 0..=u8::MAX {
            let complete = PrivateCallComplete {
                individual_id: INDIVIDUAL_ID_MAX,
                rr_cause: cause,
                trailing: crate::octet_string::OctetString::new(&[]),
            };
            for raw in [
                complete.encode_originator().unwrap(),
                complete.encode_target().unwrap(),
            ] {
                let parsed = CcchMessage::parse(&raw).unwrap();
                let (CcchMessage::PrivateCallCompleteOriginator(value)
                | CcchMessage::PrivateCallCompleteTarget(value)) = parsed
                else {
                    panic!("private completion")
                };
                assert_eq!(value.rr_cause, cause);
                assert_eq!(value.individual_id, INDIVIDUAL_ID_MAX);
                assert_eq!(value.trailing.as_slice(), &[0; 5]);
                assert_eq!(parsed.encode().unwrap().unwrap(), raw);
            }
        }
        let invalid = PrivateCallComplete {
            individual_id: INDIVIDUAL_ID_MAX + 1,
            rr_cause: 0,
            trailing: crate::octet_string::OctetString::new(&[]),
        };
        assert!(invalid.encode_originator().is_err());
        assert!(invalid.encode_target().is_err());
    }

    #[test]
    fn private_completion_rejects_truncation_oversize_and_reserved_header_aliases() {
        for kind in [0x21, 0x22] {
            let raw = [7, kind, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
            for length in 1..6 {
                assert!(CcchMessage::parse(&raw[..length]).is_err());
            }
            for length in 6..=11 {
                let parsed = CcchMessage::parse(&raw[..length]).unwrap();
                assert_eq!(parsed.encode().unwrap().unwrap(), raw);
            }
            let mut oversized = raw.to_vec();
            oversized.push(0);
            assert!(CcchMessage::parse(&oversized).is_err());
            for (at, mask) in [(0, 0x10), (1, 0x40), (1, 0x80)] {
                let mut alias = raw;
                alias[at] |= mask;
                assert!(matches!(
                    CcchMessage::parse(&alias).unwrap(),
                    CcchMessage::Other { .. }
                ));
            }
        }
    }
    #[test]
    fn private_proceeding_fixtures_preserve_endpoint_roles_and_all_trailing_bytes() {
        for kind in [0x19, 0x1D] {
            for tail in [[0; 6], [0xAA, 0, 0xBB, 0, 0xCC, 0xFF]] {
                let mut raw = [7, kind, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
                raw[5..].copy_from_slice(&tail);
                let proceeding = PrivateCallProceeding {
                    individual_id: 0x123456,
                    trailing: crate::octet_string::OctetString::new(&tail),
                };
                let message = if kind == 0x19 {
                    CcchMessage::PrivateCallProceedingOriginator(proceeding)
                } else {
                    CcchMessage::PrivateCallProceedingTarget(proceeding)
                };
                assert_eq!(CcchMessage::parse(&raw).unwrap(), message);
                assert_eq!(message.encode().unwrap().unwrap(), raw);
                assert_eq!(
                    message.message_key(),
                    Some((ProtocolDiscriminator::RadioResource2, kind))
                );
                assert_eq!(message.partial_id(), None);
                assert!(matches!(
                    RachMessage::parse(&raw).unwrap(),
                    RachMessage::Other { .. }
                ));
            }
        }
    }

    #[test]
    fn private_proceeding_validates_ids_lengths_and_reserved_headers() {
        for id in [0, INDIVIDUAL_ID_MAX, INDIVIDUAL_ID_MAX + 1] {
            let proceeding = PrivateCallProceeding {
                individual_id: id,
                trailing: crate::octet_string::OctetString::new(&[]),
            };
            assert_eq!(
                proceeding.encode_originator().is_ok(),
                id <= INDIVIDUAL_ID_MAX
            );
            assert_eq!(proceeding.encode_target().is_ok(), id <= INDIVIDUAL_ID_MAX);
        }
        for kind in [0x19, 0x1D] {
            let raw = [7, kind, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
            for length in 1..5 {
                assert!(CcchMessage::parse(&raw[..length]).is_err());
            }
            for length in 5..=11 {
                assert_eq!(
                    CcchMessage::parse(&raw[..length])
                        .unwrap()
                        .encode()
                        .unwrap()
                        .unwrap(),
                    raw
                );
            }
            let mut oversized = raw.to_vec();
            oversized.push(0);
            assert!(CcchMessage::parse(&oversized).is_err());
            for (at, bits) in [(0, 0x10), (1, 0x40), (1, 0x80)] {
                let mut alias = raw;
                alias[at] |= bits;
                assert!(matches!(
                    CcchMessage::parse(&alias).unwrap(),
                    CcchMessage::Other { .. }
                ));
            }
        }
    }

    #[test]
    fn private_eot_has_only_the_header_and_does_not_consume_unknown_extensions() {
        use crate::{DcchL3Body, DcchL3Message};
        let raw = encode_end_of_transmission();
        assert_eq!(raw, [7, 0x1F]);
        let parsed = DcchL3Message::parse(&raw).unwrap();
        assert!(matches!(
            parsed.body,
            DcchL3Body::PrivateCallEndOfTransmission
        ));
        assert_eq!(parsed.body.name(), "Private Call End of Transmission");
        for bytes in [
            vec![7, 0x1F, 0],
            vec![7, 0x1F, 0x80],
            vec![7, 0x5F],
            vec![7, 0x9F],
            vec![0x17, 0x1F],
        ] {
            assert!(matches!(
                DcchL3Message::parse(&bytes).unwrap().body,
                DcchL3Body::Unknown { .. }
            ));
        }
        assert!(matches!(
            CcchMessage::parse(&raw).unwrap(),
            CcchMessage::Other { .. }
        ));
        assert!(matches!(
            RachMessage::parse(&raw).unwrap(),
            RachMessage::Other { .. }
        ));
    }
}
