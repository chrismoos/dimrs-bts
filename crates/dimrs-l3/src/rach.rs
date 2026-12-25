//! Random-access channel messages.
//!
//! A random-access burst holds one 11-octet PDU, the uplink counterpart of a CCCH PDU. The
//! Channel Request uses (Table 4.5.2.1-5):
//!
//! | Octet | Field |
//! |---|---|
//! | 0 | protocol discriminator $6 and TI |
//! | 1 | N(S) and message type $39 |
//! | 2 | Setup Reason (Table 4.5.3.6-38) |
//! | 3–5 | Random Reference |
//! | 6–10 | zero |
//!
//! The mobile keeps the Random Reference across retransmissions and expects it back in the
//! Immediate Assignment, together with the Request Reference naming the slot and sub-slot it used
//! (§4.4.2).
//!
//! [`is_channel_request`] is the accept test of the uplink slot-number search: the scrambler is
//! seeded from the downlink slot number, so a wrong slot number randomizes all 88 bits and the
//! message stops being well formed.

use serde::Serialize;

use crate::L3Error;
use crate::ccch::RANDOM_REFERENCE_MAX;
use crate::encode;
use crate::header::{HEADER_OCTETS, Header, ProtocolDiscriminator};
use crate::octet_string::OctetString;

pub const RACH_PDU_OCTETS: usize = 11;
pub const RACH_BODY_OCTETS: usize = RACH_PDU_OCTETS - HEADER_OCTETS;

pub const RR_CHANNEL_REQUEST: u8 = 0x39;
const RR_ASSIGNMENT_ACCESS: u8 = 0x29;
const RR2_GROUP_CALL_REQUEST: u8 = 0x10;
const RR2_GROUP_CALL_FLOOR_REQUEST: u8 = 0x16;
const GROUP_MODIFIER_IEI: u8 = 0x55;
const RR2_GROUP_CALL_INCOMING_RESPONSE: u8 = 0x12;
const ASSIGNMENT_REFERENCE_START: usize = HEADER_OCTETS;
const INDIVIDUAL_ID_MAX: u32 = 0x00FF_FFFF;
pub const RR_DEREGISTRATION_REQUEST: u8 = crate::deactivation::REQUEST;
const DEREGISTRATION_PADDING_START: usize = HEADER_OCTETS + 3;

/// Octets of a Channel Request after the Random Reference, zero on air.
const CHANNEL_REQUEST_PADDING_OCTETS: usize = 5;

/// Why the mobile is asking for a channel (Table 4.5.3.6-38). Values the table leaves undefined
/// keep their wire code in [`SetupReason::Other`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupReason {
    /// $00.
    LocationUpdate,
    /// $04.
    IncomingResponse,
    /// $05.
    EmergencyCall,
    /// $06.
    CallReestablishment,
    /// $07.
    CircuitSwitchedOrigination,
    /// $80.
    Registration,
    Other(u8),
}

const SETUP_REASON_LOCATION_UPDATE: u8 = 0x00;
const SETUP_REASON_INCOMING_RESPONSE: u8 = 0x04;
const SETUP_REASON_EMERGENCY_CALL: u8 = 0x05;
const SETUP_REASON_CALL_REESTABLISHMENT: u8 = 0x06;
const SETUP_REASON_CS_ORIGINATION: u8 = 0x07;
const SETUP_REASON_REGISTRATION: u8 = 0x80;

impl SetupReason {
    /// Every reason Table 4.5.3.6-38 defines.
    pub const ALL: [Self; 6] = [
        Self::LocationUpdate,
        Self::IncomingResponse,
        Self::EmergencyCall,
        Self::CallReestablishment,
        Self::CircuitSwitchedOrigination,
        Self::Registration,
    ];

    pub fn from_octet(octet: u8) -> Self {
        match octet {
            SETUP_REASON_LOCATION_UPDATE => Self::LocationUpdate,
            SETUP_REASON_INCOMING_RESPONSE => Self::IncomingResponse,
            SETUP_REASON_EMERGENCY_CALL => Self::EmergencyCall,
            SETUP_REASON_CALL_REESTABLISHMENT => Self::CallReestablishment,
            SETUP_REASON_CS_ORIGINATION => Self::CircuitSwitchedOrigination,
            SETUP_REASON_REGISTRATION => Self::Registration,
            other => Self::Other(other),
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Self::LocationUpdate => SETUP_REASON_LOCATION_UPDATE,
            Self::IncomingResponse => SETUP_REASON_INCOMING_RESPONSE,
            Self::EmergencyCall => SETUP_REASON_EMERGENCY_CALL,
            Self::CallReestablishment => SETUP_REASON_CALL_REESTABLISHMENT,
            Self::CircuitSwitchedOrigination => SETUP_REASON_CS_ORIGINATION,
            Self::Registration => SETUP_REASON_REGISTRATION,
            Self::Other(v) => v,
        }
    }

    /// Whether Table 4.5.3.6-38 defines this reason.
    pub fn is_defined(self) -> bool {
        !matches!(self, Self::Other(_))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::LocationUpdate => "location update",
            Self::IncomingResponse => "incoming response",
            Self::EmergencyCall => "emergency call",
            Self::CallReestablishment => "call re-establishment",
            Self::CircuitSwitchedOrigination => "circuit-switched origination",
            Self::Registration => "registration",
            Self::Other(_) => "not in STD-32",
        }
    }
}

impl std::fmt::Display for SetupReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Other(v) => write!(f, "${v:02X} (not in STD-32)"),
            other => f.write_str(other.name()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelRequest {
    pub setup_reason: SetupReason,
    /// The reference the Immediate Assignment echoes back.
    pub random_reference: u32,
}

impl ChannelRequest {
    /// The 11 octets a mobile sends: the header, the Setup Reason, the Random Reference and
    /// [`CHANNEL_REQUEST_PADDING_OCTETS`] zero octets.
    pub fn encode(&self) -> Result<[u8; RACH_PDU_OCTETS], L3Error> {
        let mut out = [0u8; RACH_PDU_OCTETS];
        let header = Header {
            pd: ProtocolDiscriminator::RadioResource,
            ti: 0,
            ns: false,
            message_type: RR_CHANNEL_REQUEST,
        };
        out[..HEADER_OCTETS].copy_from_slice(&header.octets());
        out[HEADER_OCTETS] = self.setup_reason.wire();
        let reference = encode::fits(
            "Random Reference",
            self.random_reference,
            RANDOM_REFERENCE_MAX,
        )?
        .to_be_bytes();
        out[HEADER_OCTETS + 1..HEADER_OCTETS + 4].copy_from_slice(&reference[1..]);
        Ok(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "message", rename_all = "snake_case")]
#[non_exhaustive]
pub enum RachMessage {
    PrivateCallAbort(crate::call_abort::PrivateCallAbort),
    GroupCallAbort(crate::call_abort::GroupCallAbort),
    GroupCallReconnectRequest(crate::reconnect::GroupCallReconnectRequest),
    PrivateCallReconnectRequest(crate::reconnect::PrivateCallReconnect),
    PrivateCallRequest(crate::private_call::PrivateCallRequest),
    PrivateCallPagingResponse(crate::private_call::PrivateCallPaging),
    ChannelRequest(ChannelRequest),
    RegistrationRenewal(crate::renewal::RegistrationRenewal),
    AssignmentAccess {
        random_reference: u32,
    },
    GroupCallRequest {
        individual_id: u32,
        group_id: u32,
        service_area_id: u8,
        modifier: u8,
    },
    GroupCallFloorRequest {
        individual_id: u32,
        modifier: Option<u8>,
    },
    GroupCallIncomingResponse {
        individual_id: u32,
        group_id: u32,
        modifier: u8,
    },
    DeregistrationRequest {
        individual_id: u32,
    },
    Other {
        header: Header,
        body: OctetString<RACH_BODY_OCTETS>,
    },
}

impl RachMessage {
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        if octets.len() > RACH_PDU_OCTETS {
            return Err(L3Error::NotEncodable {
                field: "RACH PDU length",
                value: octets.len() as u32,
            });
        }
        let header = Header::parse(octets)?;
        let mut r = crate::ie::Reader::new(octets);
        r.take(HEADER_OCTETS)?;
        if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
            && octets[1] == crate::reconnect::GROUP_REQUEST
        {
            return Ok(Self::GroupCallReconnectRequest(
                crate::reconnect::GroupCallReconnectRequest::read(&mut r)?,
            ));
        }
        if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
            && octets[1] == crate::reconnect::PRIVATE_REQUEST
        {
            return Ok(Self::PrivateCallReconnectRequest(
                crate::reconnect::PrivateCallReconnect::read(&mut r)?,
            ));
        }
        if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
            && matches!(
                octets[1],
                crate::call_abort::PRIVATE_ABORT | crate::call_abort::GROUP_ABORT
            )
        {
            let abort = if octets[1] == crate::call_abort::PRIVATE_ABORT {
                Self::PrivateCallAbort(crate::call_abort::PrivateCallAbort::read(&mut r)?)
            } else {
                Self::GroupCallAbort(crate::call_abort::GroupCallAbort::read(&mut r)?)
            };
            return Ok(if r.rest().iter().all(|value| *value == 0) {
                abort
            } else {
                Self::Other {
                    header,
                    body: OctetString::new(&octets[HEADER_OCTETS..]),
                }
            });
        }
        if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
            && matches!(
                octets[1],
                crate::private_call::REQUEST | crate::private_call::PAGING_RESPONSE
            )
        {
            let request = if octets[1] == crate::private_call::REQUEST {
                Self::PrivateCallRequest(crate::private_call::PrivateCallRequest::read(&mut r)?)
            } else {
                Self::PrivateCallPagingResponse(crate::private_call::PrivateCallPaging::read(
                    &mut r,
                )?)
            };
            if r.rest().iter().all(|value| *value == 0) {
                return Ok(request);
            }
            return Ok(Self::Other {
                header,
                body: OctetString::new(&octets[HEADER_OCTETS..]),
            });
        }
        if header.pd == ProtocolDiscriminator::RadioResource2
            && header.message_type == RR2_GROUP_CALL_FLOOR_REQUEST
        {
            // STD-32 Table 4.5.2.1-21 defines the Individual ID and optional tagged modifier.
            let mut request = crate::ie::Reader::new(octets);
            request.take(HEADER_OCTETS)?;
            let individual_id = request.u24()?;
            let modifier = if request.rest().first() == Some(&GROUP_MODIFIER_IEI) {
                request.u8()?;
                Some(request.u8()?)
            } else {
                None
            };
            if octets.len() <= RACH_PDU_OCTETS && request.rest().iter().all(|&value| value == 0) {
                return Ok(Self::GroupCallFloorRequest {
                    individual_id,
                    modifier,
                });
            }
        }
        if header.pd == ProtocolDiscriminator::RadioResource2
            && header.message_type == crate::renewal::REQUEST
        {
            let mut request = crate::ie::Reader::new(octets);
            request.take(HEADER_OCTETS)?;
            let renewal = crate::renewal::RegistrationRenewal::read(&mut request)?;
            if octets.len() <= RACH_PDU_OCTETS && request.rest().iter().all(|&byte| byte == 0) {
                return Ok(Self::RegistrationRenewal(renewal));
            }
        }
        if header.pd == ProtocolDiscriminator::RadioResource2
            && matches!(
                header.message_type,
                RR2_GROUP_CALL_REQUEST | RR2_GROUP_CALL_INCOMING_RESPONSE
            )
        {
            // STD-32 Tables 4.5.2.1-14 and -20 define separate 24-bit individual and group IDs.
            let mut request = crate::ie::Reader::new(octets);
            request.take(HEADER_OCTETS)?;
            let individual_id = request.u24()?;
            let group_id = request.u24()?;
            let service_area_id = if header.message_type == RR2_GROUP_CALL_REQUEST {
                Some(request.u8()?)
            } else {
                None
            };
            let modifier = request.u8()?;
            if octets.len() <= RACH_PDU_OCTETS && request.rest().iter().all(|&value| value == 0) {
                return Ok(match service_area_id {
                    Some(service_area_id) => Self::GroupCallRequest {
                        individual_id,
                        group_id,
                        service_area_id,
                        modifier,
                    },
                    None => Self::GroupCallIncomingResponse {
                        individual_id,
                        group_id,
                        modifier,
                    },
                });
            }
        }
        if header.pd == ProtocolDiscriminator::RadioResource
            && header.message_type == RR_ASSIGNMENT_ACCESS
        {
            // STD-32 Table 4.5.2.1-2 reuses the old channel's 24-bit Random Reference.
            let mut access = crate::ie::Reader::new(octets);
            access.take(ASSIGNMENT_REFERENCE_START)?;
            let reference = access.u24()?;
            if access.rest().iter().all(|&value| value == 0) {
                return Ok(Self::AssignmentAccess {
                    random_reference: reference,
                });
            }
        }
        if header.pd == ProtocolDiscriminator::RadioResource
            && header.message_type == RR_CHANNEL_REQUEST
        {
            return Ok(Self::ChannelRequest(ChannelRequest {
                setup_reason: SetupReason::from_octet(r.u8()?),
                random_reference: r.u24()?,
            }));
        }
        if header.pd == ProtocolDiscriminator::RadioResource2
            && octets[0] == ProtocolDiscriminator::RadioResource2.wire()
            && octets[1] == RR_DEREGISTRATION_REQUEST
            && octets.len() == RACH_PDU_OCTETS
            && octets[DEREGISTRATION_PADDING_START..]
                .iter()
                .all(|&b| b == 0)
        {
            return Ok(Self::DeregistrationRequest {
                individual_id: crate::deactivation::Deactivation::read(&mut r)?.individual_id,
            });
        }
        Ok(Self::Other {
            header,
            body: OctetString::new(r.rest()),
        })
    }
}

impl RachMessage {
    /// The 11-octet PDU a mobile sends for this message, zero-padded. The reconnect, abort,
    /// private call and renewal variants are encoded by their own types.
    pub fn encode(&self) -> Result<[u8; RACH_PDU_OCTETS], L3Error> {
        let mut out = [0u8; RACH_PDU_OCTETS];
        let mut put_header = |pd, message_type| {
            out[..HEADER_OCTETS].copy_from_slice(
                &Header {
                    pd,
                    ti: 0,
                    ns: false,
                    message_type,
                }
                .octets(),
            );
        };
        let id = |field, value| -> Result<[u8; 3], L3Error> {
            let bytes = encode::fits(field, value, INDIVIDUAL_ID_MAX)?.to_be_bytes();
            Ok([bytes[1], bytes[2], bytes[3]])
        };
        match *self {
            Self::ChannelRequest(request) => return request.encode(),
            Self::AssignmentAccess { random_reference } => {
                put_header(ProtocolDiscriminator::RadioResource, RR_ASSIGNMENT_ACCESS);
                let reference =
                    encode::fits("Random Reference", random_reference, RANDOM_REFERENCE_MAX)?
                        .to_be_bytes();
                out[ASSIGNMENT_REFERENCE_START..ASSIGNMENT_REFERENCE_START + 3]
                    .copy_from_slice(&reference[1..]);
            }
            Self::GroupCallRequest {
                individual_id,
                group_id,
                service_area_id,
                modifier,
            } => {
                put_header(
                    ProtocolDiscriminator::RadioResource2,
                    RR2_GROUP_CALL_REQUEST,
                );
                out[HEADER_OCTETS..HEADER_OCTETS + 3]
                    .copy_from_slice(&id("individual ID", individual_id)?);
                out[HEADER_OCTETS + 3..HEADER_OCTETS + 6]
                    .copy_from_slice(&id("group ID", group_id)?);
                out[HEADER_OCTETS + 6] = service_area_id;
                out[HEADER_OCTETS + 7] = modifier;
            }
            Self::GroupCallIncomingResponse {
                individual_id,
                group_id,
                modifier,
            } => {
                put_header(
                    ProtocolDiscriminator::RadioResource2,
                    RR2_GROUP_CALL_INCOMING_RESPONSE,
                );
                out[HEADER_OCTETS..HEADER_OCTETS + 3]
                    .copy_from_slice(&id("individual ID", individual_id)?);
                out[HEADER_OCTETS + 3..HEADER_OCTETS + 6]
                    .copy_from_slice(&id("group ID", group_id)?);
                out[HEADER_OCTETS + 6] = modifier;
            }
            Self::GroupCallFloorRequest {
                individual_id,
                modifier,
            } => {
                put_header(
                    ProtocolDiscriminator::RadioResource2,
                    RR2_GROUP_CALL_FLOOR_REQUEST,
                );
                out[HEADER_OCTETS..HEADER_OCTETS + 3]
                    .copy_from_slice(&id("individual ID", individual_id)?);
                if let Some(modifier) = modifier {
                    out[HEADER_OCTETS + 3] = GROUP_MODIFIER_IEI;
                    out[HEADER_OCTETS + 4] = modifier;
                }
            }
            Self::DeregistrationRequest { individual_id } => {
                return crate::deactivation::Deactivation { individual_id }.encode_request();
            }
            Self::Other { header, body } => {
                out[..HEADER_OCTETS].copy_from_slice(&header.octets());
                let body = body.as_slice();
                out[HEADER_OCTETS..HEADER_OCTETS + body.len()].copy_from_slice(body);
            }
            _ => {
                return Err(L3Error::NotEncodable {
                    field: "RACH message without a RachMessage encoder",
                    value: 0,
                });
            }
        }
        Ok(out)
    }
}

/// Whether `octets` are a Channel Request as handsets send it: PD $6, N(S) 0, type $39, a Setup
/// Reason that Table 4.5.3.6-38 defines, and five zero octets after the Random Reference.
///
/// The uplink slot-number search uses this as its accept test.
pub fn is_channel_request(octets: &[u8]) -> bool {
    if octets.len() < RACH_PDU_OCTETS {
        return false;
    }
    let Ok(header) = Header::parse(octets) else {
        return false;
    };
    if header.pd != ProtocolDiscriminator::RadioResource
        || header.ns
        || header.message_type != RR_CHANNEL_REQUEST
    {
        return false;
    }
    if !SetupReason::from_octet(octets[2]).is_defined() {
        return false;
    }
    octets[RACH_PDU_OCTETS - CHANNEL_REQUEST_PADDING_OCTETS..]
        .iter()
        .all(|&o| o == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_rach_messages_parse_back_to_themselves() {
        for message in [
            RachMessage::ChannelRequest(ChannelRequest {
                setup_reason: SetupReason::from_octet(SETUP_REASON_REGISTRATION),
                random_reference: 0x12_3456,
            }),
            RachMessage::AssignmentAccess {
                random_reference: 0xAB_CDEF,
            },
            RachMessage::GroupCallRequest {
                individual_id: 0x00_0004,
                group_id: 0x00_0001,
                service_area_id: 0,
                modifier: 0,
            },
            RachMessage::GroupCallIncomingResponse {
                individual_id: 0x00_0003,
                group_id: 0x00_0001,
                modifier: 0,
            },
            RachMessage::GroupCallFloorRequest {
                individual_id: 0x00_0002,
                modifier: None,
            },
            RachMessage::GroupCallFloorRequest {
                individual_id: 0x00_0002,
                modifier: Some(0),
            },
            RachMessage::DeregistrationRequest {
                individual_id: 0x00_0005,
            },
        ] {
            assert_eq!(
                RachMessage::parse(&message.encode().unwrap()).unwrap(),
                message
            );
        }
        assert!(
            RachMessage::GroupCallRequest {
                individual_id: 0x0100_0000,
                group_id: 1,
                service_area_id: 0,
                modifier: 0,
            }
            .encode()
            .is_err()
        );
    }

    #[test]
    fn floor_request_reads_individual_and_optional_modifier_and_preserves_unknown_extensions() {
        let ordinary = [7, 0x16, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            RachMessage::parse(&ordinary).unwrap(),
            RachMessage::GroupCallFloorRequest {
                individual_id: 0x123456,
                modifier: None
            }
        );
        let modified = [7, 0x16, 0x12, 0x34, 0x56, 0x55, 1, 0, 0, 0, 0];
        assert_eq!(
            RachMessage::parse(&modified).unwrap(),
            RachMessage::GroupCallFloorRequest {
                individual_id: 0x123456,
                modifier: Some(1)
            }
        );
        for len in 0..5 {
            assert!(RachMessage::parse(&ordinary[..len]).is_err());
        }
        assert!(RachMessage::parse(&modified[..6]).is_err());
        let mut unknown = modified;
        unknown[8] = 0xaa;
        assert!(matches!(
            RachMessage::parse(&unknown).unwrap(),
            RachMessage::Other { .. }
        ));
    }

    #[test]
    fn group_page_response_keeps_member_and_group_separate_and_requires_the_modifier() {
        let no_modifier = [7, 0x12, 0, 0, 1, 0, 0, 1, 0, 0, 0];
        assert_eq!(
            RachMessage::parse(&no_modifier).unwrap(),
            RachMessage::GroupCallIncomingResponse {
                individual_id: 1,
                group_id: 1,
                modifier: 0,
            }
        );
        let mut raw = [7, 0x12, 0x12, 0x34, 0x56, 0x65, 0x43, 0x21, 0xA5, 0, 0];
        let expected = RachMessage::GroupCallIncomingResponse {
            individual_id: 0x12_3456,
            group_id: 0x65_4321,
            modifier: 0xA5,
        };
        for length in 9..=RACH_PDU_OCTETS {
            assert_eq!(RachMessage::parse(&raw[..length]).unwrap(), expected);
        }
        for length in HEADER_OCTETS..9 {
            assert!(RachMessage::parse(&raw[..length]).is_err());
        }
        raw[9] = 1;
        let RachMessage::Other { body, .. } = RachMessage::parse(&raw).unwrap() else {
            panic!("unknown extension must be retained");
        };
        assert_eq!(body.as_ref(), &raw[HEADER_OCTETS..]);
        raw[9] = 0;
        let mut oversized = raw.to_vec();
        oversized.push(0);
        assert!(RachMessage::parse(&oversized).is_err());
    }

    const REGISTRATION: [u8; RACH_PDU_OCTETS] = [0x06, 0x39, 0x80, 0x6E, 0x13, 0x94, 0, 0, 0, 0, 0];
    const LOCATION_UPDATE: [u8; RACH_PDU_OCTETS] =
        [0x06, 0x39, 0x00, 0x9A, 0x30, 0x55, 0, 0, 0, 0, 0];

    #[test]
    fn group_call_request_reads_distinct_talker_and_group_and_retains_unknown_extensions() {
        let mut raw = [7, 0x10, 0x12, 0x34, 0x56, 0x65, 0x43, 0x21, 0xFE, 0xA5, 0];
        let expected = RachMessage::GroupCallRequest {
            individual_id: 0x12_3456,
            group_id: 0x65_4321,
            service_area_id: 0xFE,
            modifier: 0xA5,
        };
        assert_eq!(RachMessage::parse(&raw).unwrap(), expected);
        assert_eq!(RachMessage::parse(&raw[..10]).unwrap(), expected);
        for length in HEADER_OCTETS..10 {
            assert!(RachMessage::parse(&raw[..length]).is_err());
        }
        raw[10] = 1;
        let RachMessage::Other { body, .. } = RachMessage::parse(&raw).unwrap() else {
            panic!("unknown extension must be retained");
        };
        assert_eq!(body.as_ref(), &raw[HEADER_OCTETS..]);
    }

    #[test]
    fn assignment_access_reads_the_old_reference_and_rejects_a_truncated_reference() {
        let raw = [6, 0x29, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            RachMessage::parse(&raw).unwrap(),
            RachMessage::AssignmentAccess {
                random_reference: 0x12_3456
            }
        );
        assert!(RachMessage::parse(&raw[..HEADER_OCTETS + 2]).is_err());
        let mut unknown = raw;
        unknown[10] = 1;
        assert!(matches!(
            RachMessage::parse(&unknown).unwrap(),
            RachMessage::Other { .. }
        ));
    }

    #[test]
    fn channel_requests_encode_and_parse_back() {
        for (octets, request) in [
            (
                REGISTRATION,
                ChannelRequest {
                    setup_reason: SetupReason::Registration,
                    random_reference: 0x6E_1394,
                },
            ),
            (
                LOCATION_UPDATE,
                ChannelRequest {
                    setup_reason: SetupReason::LocationUpdate,
                    random_reference: 0x9A_3055,
                },
            ),
        ] {
            assert_eq!(request.encode().unwrap(), octets);
            assert!(is_channel_request(&request.encode().unwrap()));
            assert_eq!(
                RachMessage::parse(&request.encode().unwrap()).unwrap(),
                RachMessage::ChannelRequest(request)
            );
        }
    }

    #[test]
    fn a_random_reference_past_three_octets_is_not_encodable() {
        let request = ChannelRequest {
            setup_reason: SetupReason::Registration,
            random_reference: 0x0100_0000,
        };
        assert_eq!(
            request.encode(),
            Err(L3Error::NotEncodable {
                field: "Random Reference",
                value: 0x0100_0000
            })
        );
    }

    #[test]
    fn setup_reason_codes_round_trip() {
        for reason in SetupReason::ALL {
            assert_eq!(SetupReason::from_octet(reason.wire()), reason);
            assert!(reason.is_defined());
        }
        let other = SetupReason::from_octet(0x42);
        assert_eq!(other, SetupReason::Other(0x42));
        assert!(!other.is_defined());
        assert_eq!(other.to_string(), "$42 (not in STD-32)");
        assert_eq!(SetupReason::Registration.to_string(), "registration");
    }

    #[test]
    fn the_accept_test_rejects_what_a_wrong_slot_number_produces() {
        let mut wrong_pd = REGISTRATION;
        wrong_pd[0] = 0x07;
        assert!(!is_channel_request(&wrong_pd));
        let mut wrong_ns = REGISTRATION;
        wrong_ns[1] = 0x79;
        assert!(!is_channel_request(&wrong_ns));
        let mut wrong_type = REGISTRATION;
        wrong_type[1] = 0x21;
        assert!(!is_channel_request(&wrong_type));
        let mut wrong_reason = REGISTRATION;
        wrong_reason[2] = 0x42;
        assert!(!is_channel_request(&wrong_reason));
        let mut nonzero_padding = REGISTRATION;
        nonzero_padding[10] = 1;
        assert!(!is_channel_request(&nonzero_padding));
        assert!(!is_channel_request(&REGISTRATION[..10]));
    }

    #[test]
    fn another_message_keeps_its_octets() {
        let octets = [0x06, 0x21, 0x05, 0xF4, 0xAB, 0xCD, 0xEF, 0x12, 0, 0, 0];
        let m = RachMessage::parse(&octets).unwrap();
        let RachMessage::Other { header, body } = m else {
            panic!("{m:?}");
        };
        assert_eq!(header.message_type, 0x21);
        assert_eq!(body.as_slice(), &octets[2..]);
        assert!(!is_channel_request(&octets));
    }
}
