//! CCCH messages (STD-32 §4.5.2). Each CCCH PDU holds one
//! message, zero padded to 11 octets. Parsing is allocation-free.
//!
//! | PD / type | Message | Layout after the header |
//! |---|---|---|
//! | all zero | null fill | |
//! | $6 / $21 | Page Request | LI, Mobile Identity |
//! | $6 / $3A | Immediate Assignment Reject | Random Reference (3), Request Reference (2) |
//! | $6 / $3F | Immediate Assignment | Channel Descriptor (3), Random Reference (3), Request Reference (2: bit 16 RACH sub-slot, bits 15–1 SN of the RACH burst), time alignment (1) |
//! | $7 / $11 | Group Call Paging Request (US Incoming Request) | Group ID 1 (3), Group ID 2 (3, 0 when one group), modifier 1, modifier 2 |
//! | $7 / $13 | Group Call Proceeding (US Accept) | Individual ID (3), Group ID (3), modifier |
//! | $7 / $14 | Group Call Grant | modifier, Individual ID fragment (2), Group ID (3), Channel Assignment (3) |
//! | $7 / $17 | Group Call Complete | Individual ID (3), Group ID (3), RR cause (1), modifier (1) |
//! | $7 / $01, $04 | US types (STD-32 "option") | a 24-bit ID first |
//! | $7 / $09, $0A | Registration renewal echo and accept | network code (3), local LAI (2), Individual ID (3) |
//! | $7 / $33–$35 | Group reconnect echo, accept and reject (Tables 4.5.2.1-16/-17/-19) | previous network code (3), local LAI (2), Individual ID (3) |
//! | $7 / $39, $3A | US types | network code (3), a 16-bit value, a 24-bit ID |
//!
//! The Group Call Grant layout is from STD-32.
//!
//! The Immediate Assignment Reject layout is STD-32 Table 4.5.2.1-26, which gives it the same
//! Random Reference and Request Reference IEs as the Immediate Assignment and nothing else.
//! STD-32 §4.4.2.3 defines no wait or back-off parameter in the
//! message: a mobile that reads a Reject stops retransmitting its Channel Request and returns to
//! idle, and the retransmission timing it would otherwise use comes from the access parameters
//! in System Information Type 1.
//!

use serde::Serialize;

use dimrs_l2::ccch::{
    PARTIAL_ID_IMMEDIATE_ASSIGNMENT, PARTIAL_ID_IMMEDIATE_ASSIGNMENT_REJECT, PARTIAL_ID_NULL,
    PARTIAL_ID_PAGE_REQUEST,
};

use crate::L3Error;
use crate::encode;
use crate::header::{HEADER_OCTETS, Header, ProtocolDiscriminator};
use crate::ie::{
    ChannelAssignment, ChannelAssignmentParams, ChannelDescriptor, ChannelDescriptorParams,
    MobileIdentity, NetworkCode, Reader,
};
use crate::octet_string::OctetString;

pub const CCCH_PDU_OCTETS: usize = 11;
pub const CCCH_BODY_OCTETS: usize = CCCH_PDU_OCTETS - HEADER_OCTETS;

pub const RR_PAGE_REQUEST: u8 = 0x21;
/// RR $6 Immediate Assignment Reject (Table 4.5.3.5-2).
pub const RR_IMMEDIATE_ASSIGNMENT_REJECT: u8 = 0x3A;
pub const RR_IMMEDIATE_ASSIGNMENT: u8 = 0x3F;
pub const RR2_GROUP_CALL_INCOMING_REQUEST: u8 = 0x11;
pub const RR2_GROUP_CALL_ACCEPT: u8 = 0x13;
pub const RR2_GROUP_CALL_GRANT: u8 = 0x14;
pub const RR2_GROUP_CALL_COMPLETE: u8 = 0x17;

/// Null fill, the PDU a control slot sends when it has nothing to send.
pub const NULL_FILL: [u8; CCCH_PDU_OCTETS] = [0; CCCH_PDU_OCTETS];

/// RR2 types that begin with a 24-bit ID: $01 and $04, both "option" in STD-32 Table
/// 4.5.3.5-3 and used on US iDEN.
const RR2_ID_FIRST: [u8; 2] = [0x01, 0x04];
/// RR2 types that hold a network code, a 16-bit value and a 24-bit ID.
const RR2_NETWORK_ADDRESSED: [u8; 2] = [0x39, 0x3A];

const SUB_SLOT_BIT: u16 = 0x8000;
const RACH_SN_MASK: u16 = 0x7FFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PageRequest {
    pub mobile_identity: MobileIdentity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RequestReference {
    pub sub_slot: u8,
    /// SN of the RACH burst, a PCCH slot.
    pub slot_number: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ImmediateAssignment {
    pub channel_descriptor: ChannelDescriptor,
    /// Echoes the mobile's random reference. The DCCH SDB uses it as its Layer-3 ID.
    pub random_reference: u32,
    pub request_reference: RequestReference,
    /// Steps of 62.5 µs.
    pub time_alignment: u8,
}

/// Immediate Assignment Reject (STD-32 Table 4.5.2.1-26): the answer to a Channel Request the
/// cell cannot give a channel to.
///
/// The message has no wait indication. A mobile that recognizes its own Random Reference
/// stops retransmitting the Channel Request and returns to idle (§4.4.2.3 (1)(B)(a)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ImmediateAssignmentReject {
    /// Echoes the mobile's random reference, the only thing identifying it before a channel.
    pub random_reference: u32,
    pub request_reference: RequestReference,
}

impl PageRequest {
    pub fn encode(&self) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
        let mut out = Vec::with_capacity(CCCH_PDU_OCTETS);
        out.extend_from_slice(
            &Header::downlink(ProtocolDiscriminator::RadioResource, RR_PAGE_REQUEST).octets(),
        );
        encode::push_length_value(
            &mut out,
            "Mobile Identity",
            self.mobile_identity.value().as_slice(),
        )?;
        pad_to_pdu("Page Request", &out)
    }
}

/// Parameters of an Immediate Assignment.
///
/// [`ImmediateAssignment`] also reports the channel its identifier selects, which is derived
/// rather than sent on air.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ImmediateAssignmentParams {
    pub channel_descriptor: ChannelDescriptorParams,
    /// Echoes the mobile's random reference. The DCCH SDB uses it as its Layer-3 ID.
    pub random_reference: u32,
    pub request_reference: RequestReference,
    /// Steps of 62.5 µs.
    pub time_alignment: u8,
}

pub(crate) const RANDOM_REFERENCE_OCTETS: usize = 3;
pub(crate) const RANDOM_REFERENCE_MAX: u32 = 0x00FF_FFFF;

fn random_reference_octets(
    random_reference: u32,
) -> Result<[u8; RANDOM_REFERENCE_OCTETS], L3Error> {
    let coded =
        encode::fits("Random Reference", random_reference, RANDOM_REFERENCE_MAX)?.to_be_bytes();
    Ok([coded[1], coded[2], coded[3]])
}

impl ImmediateAssignmentParams {
    pub fn encode(&self) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
        let mut out = Vec::with_capacity(CCCH_PDU_OCTETS);
        out.extend_from_slice(
            &Header::downlink(
                ProtocolDiscriminator::RadioResource,
                RR_IMMEDIATE_ASSIGNMENT,
            )
            .octets(),
        );
        out.extend_from_slice(&self.channel_descriptor.octets()?);
        out.extend_from_slice(&random_reference_octets(self.random_reference)?);
        out.extend_from_slice(&self.request_reference.octets()?);
        out.push(self.time_alignment);
        pad_to_pdu("Immediate Assignment", &out)
    }
}

impl ImmediateAssignmentReject {
    pub fn encode(&self) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
        let mut out = Vec::with_capacity(CCCH_PDU_OCTETS);
        out.extend_from_slice(
            &Header::downlink(
                ProtocolDiscriminator::RadioResource,
                RR_IMMEDIATE_ASSIGNMENT_REJECT,
            )
            .octets(),
        );
        out.extend_from_slice(&random_reference_octets(self.random_reference)?);
        out.extend_from_slice(&self.request_reference.octets()?);
        pad_to_pdu("Immediate Assignment Reject", &out)
    }
}

impl RequestReference {
    pub const OCTETS: usize = 2;

    pub fn from_octets(reference: u16) -> Self {
        Self {
            sub_slot: u8::from(reference & SUB_SLOT_BIT != 0),
            slot_number: reference & RACH_SN_MASK,
        }
    }

    /// The two octets: bit 16 the random access sub-slot, bits 15–1 the SN of the burst.
    pub fn octets(&self) -> Result<[u8; Self::OCTETS], L3Error> {
        let sub_slot = match self.sub_slot {
            0 => 0,
            1 => SUB_SLOT_BIT,
            value => {
                return Err(L3Error::NotEncodable {
                    field: "Request Reference sub_slot",
                    value: u32::from(value),
                });
            }
        };
        let sn = encode::fits(
            "Request Reference SN",
            u32::from(self.slot_number),
            u32::from(RACH_SN_MASK),
        )? as u16;
        Ok((sub_slot | sn).to_be_bytes())
    }
}

impl ImmediateAssignment {
    pub fn params(&self) -> ImmediateAssignmentParams {
        ImmediateAssignmentParams {
            channel_descriptor: ChannelDescriptorParams {
                channel_type: self.channel_descriptor.channel_type,
                carrier: self.channel_descriptor.carrier,
                channel_identifier: self.channel_descriptor.channel_identifier,
            },
            random_reference: self.random_reference,
            request_reference: self.request_reference,
            time_alignment: self.time_alignment,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallIncomingRequest {
    pub group_id_1: u32,
    /// 0 when the request is for one group.
    pub group_id_2: u32,
    pub modifier_1: u8,
    pub modifier_2: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallAccept {
    pub individual_id: u32,
    pub group_id: u32,
    pub modifier: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallGrant {
    pub modifier: u8,
    /// Individual ID IE octets 3–4 of the talker, 0 when unknown.
    pub individual_id_fragment: u16,
    pub group_id: u32,
    pub channel_assignment: ChannelAssignment,
}

/// STD-32 Table 4.5.2.1-10.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallComplete {
    pub individual_id: u32,
    pub group_id: u32,
    /// STD-32 Table 4.5.3.6-52 leaves cause values undefined.
    pub rr_cause: u8,
    pub modifier: u8,
    pub trailing: OctetString<1>,
}

const DISPATCH_ID_MAX: u32 = 0x00FF_FFFF;

fn dispatch_id_octets(field: &'static str, id: u32) -> Result<[u8; 3], L3Error> {
    let bytes = encode::fits(field, id, DISPATCH_ID_MAX)?.to_be_bytes();
    Ok([bytes[1], bytes[2], bytes[3]])
}

fn dispatch_pdu(message_type: u8, fields: &[&[u8]]) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
    let length = HEADER_OCTETS + fields.iter().map(|field| field.len()).sum::<usize>();
    if length > CCCH_PDU_OCTETS {
        return Err(L3Error::ListTooLong {
            field: "group call message",
            octets: length,
            max: CCCH_PDU_OCTETS,
        });
    }
    let mut pdu = NULL_FILL;
    pdu[..HEADER_OCTETS].copy_from_slice(
        &Header::downlink(ProtocolDiscriminator::RadioResource2, message_type).octets(),
    );
    let mut offset = HEADER_OCTETS;
    for field in fields {
        let end = offset + field.len();
        pdu[offset..end].copy_from_slice(field);
        offset = end;
    }
    Ok(pdu)
}

impl GroupCallIncomingRequest {
    pub fn encode(&self) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
        dispatch_pdu(
            RR2_GROUP_CALL_INCOMING_REQUEST,
            &[
                &dispatch_id_octets("first group ID", self.group_id_1)?,
                &dispatch_id_octets("second group ID", self.group_id_2)?,
                &[self.modifier_1, self.modifier_2],
            ],
        )
    }
}

impl GroupCallAccept {
    pub fn encode(&self) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
        dispatch_pdu(
            RR2_GROUP_CALL_ACCEPT,
            &[
                &dispatch_id_octets("individual ID", self.individual_id)?,
                &dispatch_id_octets("group ID", self.group_id)?,
                &[self.modifier],
            ],
        )
    }
}

impl GroupCallGrant {
    pub fn encode(&self) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
        let assignment = ChannelAssignmentParams {
            time_alignment: self.channel_assignment.time_alignment,
            carrier: self.channel_assignment.carrier,
            channel_identifier: self.channel_assignment.channel_identifier,
        }
        .octets()?;
        dispatch_pdu(
            RR2_GROUP_CALL_GRANT,
            &[
                &[self.modifier],
                &self.individual_id_fragment.to_be_bytes(),
                &dispatch_id_octets("group ID", self.group_id)?,
                &assignment,
            ],
        )
    }
}

impl GroupCallComplete {
    pub fn encode(&self) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
        dispatch_pdu(
            RR2_GROUP_CALL_COMPLETE,
            &[
                &dispatch_id_octets("individual ID", self.individual_id)?,
                &dispatch_id_octets("group ID", self.group_id)?,
                &[self.rr_cause, self.modifier],
                self.trailing.as_slice(),
            ],
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "message", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CcchMessage {
    Null,
    PageRequest(PageRequest),
    PrivateCallAbortEcho(crate::call_abort::PrivateCallAbort),
    GroupCallAbortEcho(crate::call_abort::GroupCallAbortEcho),
    DeactivationEcho(crate::deactivation::Deactivation),
    GroupCallReconnect {
        response: crate::reconnect::GroupReconnectResponse,
        reconnect: crate::reconnect::GroupCallReconnect,
    },
    PrivateCallReconnect {
        response: crate::reconnect::PrivateReconnectResponse,
        reconnect: crate::reconnect::PrivateCallReconnect,
    },
    PrivateCallPagingRequest(crate::private_call::PrivateCallPaging),
    PrivateCallProceedingOriginator(crate::private_call::PrivateCallProceeding),
    PrivateCallProceedingTarget(crate::private_call::PrivateCallProceeding),
    PrivateCallCompleteOriginator(crate::private_call::PrivateCallComplete),
    PrivateCallCompleteTarget(crate::private_call::PrivateCallComplete),
    ImmediateAssignment(ImmediateAssignment),
    ImmediateAssignmentReject(ImmediateAssignmentReject),
    GroupCallIncomingRequest(GroupCallIncomingRequest),
    RegistrationRenewal {
        response: crate::renewal::RenewalResponse,
        registration: crate::renewal::RegistrationRenewal,
    },
    GroupCallAccept(GroupCallAccept),
    GroupCallGrant(GroupCallGrant),
    GroupCallComplete(GroupCallComplete),
    /// RR2 $01 or $04: a 24-bit ID, then octets of unknown meaning.
    IdentifiedUsMessage {
        header: Header,
        id: u32,
        body: OctetString<CCCH_BODY_OCTETS>,
    },
    /// RR2 $39 or $3A: network code, a 16-bit value, a 24-bit ID.
    NetworkAddressed {
        header: Header,
        network: NetworkCode,
        value: u16,
        id: u32,
        body: OctetString<CCCH_BODY_OCTETS>,
    },
    Other {
        header: Header,
        body: OctetString<CCCH_BODY_OCTETS>,
    },
}

impl CcchMessage {
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        if octets.len() > CCCH_PDU_OCTETS {
            return Err(L3Error::NotEncodable {
                field: "CCCH PDU length",
                value: octets.len() as u32,
            });
        }
        if octets.iter().all(|&o| o == 0) {
            return Ok(Self::Null);
        }
        let header = Header::parse(octets)?;
        let mut r = Reader::new(octets);
        r.take(HEADER_OCTETS)?;
        let body = OctetString::new(r.rest());
        let mt = header.message_type;
        Ok(match header.pd {
            ProtocolDiscriminator::RadioResource if mt == RR_PAGE_REQUEST => {
                Self::PageRequest(PageRequest {
                    mobile_identity: MobileIdentity::from_value(r.length_value()?),
                })
            }
            ProtocolDiscriminator::RadioResource if mt == RR_IMMEDIATE_ASSIGNMENT_REJECT => {
                let random_reference = r.u24()?;
                Self::ImmediateAssignmentReject(ImmediateAssignmentReject {
                    random_reference,
                    request_reference: RequestReference::from_octets(r.u16()?),
                })
            }
            ProtocolDiscriminator::RadioResource if mt == RR_IMMEDIATE_ASSIGNMENT => {
                let channel_descriptor = ChannelDescriptor::read(&mut r)?;
                let random_reference = r.u24()?;
                let request_reference = RequestReference::from_octets(r.u16()?);
                Self::ImmediateAssignment(ImmediateAssignment {
                    channel_descriptor,
                    random_reference,
                    request_reference,
                    time_alignment: r.u8()?,
                })
            }
            ProtocolDiscriminator::RadioResource2 => match mt {
                mt if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
                    && octets[1] == mt
                    && crate::reconnect::GroupReconnectResponse::from_wire(mt).is_some() =>
                {
                    Self::GroupCallReconnect {
                        response: crate::reconnect::GroupReconnectResponse::from_wire(mt)
                            .expect("response matched above"),
                        reconnect: crate::reconnect::GroupCallReconnect::read(&mut r)?,
                    }
                }
                mt if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
                    && octets[1] == mt
                    && crate::reconnect::PrivateReconnectResponse::from_wire(mt).is_some() =>
                {
                    Self::PrivateCallReconnect {
                        response: crate::reconnect::PrivateReconnectResponse::from_wire(mt)
                            .expect("response matched above"),
                        reconnect: crate::reconnect::PrivateCallReconnect::read(&mut r)?,
                    }
                }
                crate::private_call::PROCEEDING_ORIGINATOR
                | crate::private_call::PROCEEDING_TARGET
                    if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
                        && octets[1] == mt =>
                {
                    let proceeding = crate::private_call::PrivateCallProceeding::read(&mut r)?;
                    if mt == crate::private_call::PROCEEDING_ORIGINATOR {
                        Self::PrivateCallProceedingOriginator(proceeding)
                    } else {
                        Self::PrivateCallProceedingTarget(proceeding)
                    }
                }
                crate::private_call::COMPLETE_ORIGINATOR | crate::private_call::COMPLETE_TARGET
                    if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
                        && octets[1] == mt =>
                {
                    let complete = crate::private_call::PrivateCallComplete::read(&mut r)?;
                    if mt == crate::private_call::COMPLETE_ORIGINATOR {
                        Self::PrivateCallCompleteOriginator(complete)
                    } else {
                        Self::PrivateCallCompleteTarget(complete)
                    }
                }
                crate::call_abort::PRIVATE_ABORT_ECHO | crate::call_abort::GROUP_ABORT_ECHO
                    if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
                        && octets[1] == mt =>
                {
                    let echo = if mt == crate::call_abort::PRIVATE_ABORT_ECHO {
                        Self::PrivateCallAbortEcho(crate::call_abort::PrivateCallAbort::read(
                            &mut r,
                        )?)
                    } else {
                        Self::GroupCallAbortEcho(crate::call_abort::GroupCallAbortEcho::read(
                            &mut r,
                        )?)
                    };
                    if r.rest().iter().any(|value| *value != 0) {
                        Self::Other { header, body }
                    } else {
                        echo
                    }
                }
                crate::private_call::PAGING_REQUEST
                    if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
                        && octets[1] == crate::private_call::PAGING_REQUEST =>
                {
                    let page = crate::private_call::PrivateCallPaging::read(&mut r)?;
                    if r.rest().iter().any(|value| *value != 0) {
                        Self::Other { header, body }
                    } else {
                        Self::PrivateCallPagingRequest(page)
                    }
                }
                crate::deactivation::ECHO
                    if octets[0] == ProtocolDiscriminator::RadioResource2.wire()
                        && octets[1] == crate::deactivation::ECHO =>
                {
                    let echo = crate::deactivation::Deactivation::read(&mut r)?;
                    if octets.len() > CCCH_PDU_OCTETS || r.rest().iter().any(|value| *value != 0) {
                        Self::Other { header, body }
                    } else {
                        Self::DeactivationEcho(echo)
                    }
                }
                mt if crate::renewal::RenewalResponse::from_wire(mt).is_some() => {
                    let registration = crate::renewal::RegistrationRenewal::read(&mut r)?;
                    if octets.len() > CCCH_PDU_OCTETS || r.rest().iter().any(|&byte| byte != 0) {
                        Self::Other { header, body }
                    } else {
                        Self::RegistrationRenewal {
                            response: crate::renewal::RenewalResponse::from_wire(mt)
                                .expect("response checked"),
                            registration,
                        }
                    }
                }
                RR2_GROUP_CALL_INCOMING_REQUEST => {
                    Self::GroupCallIncomingRequest(GroupCallIncomingRequest {
                        group_id_1: r.u24()?,
                        group_id_2: r.u24()?,
                        modifier_1: r.u8()?,
                        modifier_2: r.u8()?,
                    })
                }
                RR2_GROUP_CALL_ACCEPT => Self::GroupCallAccept(GroupCallAccept {
                    individual_id: r.u24()?,
                    group_id: r.u24()?,
                    modifier: r.u8()?,
                }),
                RR2_GROUP_CALL_GRANT => Self::GroupCallGrant(GroupCallGrant {
                    modifier: r.u8()?,
                    individual_id_fragment: r.u16()?,
                    group_id: r.u24()?,
                    channel_assignment: ChannelAssignment::read(&mut r)?,
                }),
                RR2_GROUP_CALL_COMPLETE
                    if header.ti == 0 && octets[1] == RR2_GROUP_CALL_COMPLETE =>
                {
                    let individual_id = r.u24()?;
                    let group_id = r.u24()?;
                    let rr_cause = r.u8()?;
                    let modifier = r.u8()?;
                    if r.rest().len() > 1 {
                        return Err(L3Error::NotEncodable {
                            field: "Group Call Complete length",
                            value: octets.len() as u32,
                        });
                    }
                    Self::GroupCallComplete(GroupCallComplete {
                        individual_id,
                        group_id,
                        rr_cause,
                        modifier,
                        trailing: OctetString::new(r.rest()),
                    })
                }
                mt if RR2_ID_FIRST.contains(&mt) => Self::IdentifiedUsMessage {
                    header,
                    id: r.u24()?,
                    body,
                },
                mt if RR2_NETWORK_ADDRESSED.contains(&mt) => Self::NetworkAddressed {
                    header,
                    network: NetworkCode::from_octets(r.array()?),
                    value: r.u16()?,
                    id: r.u24()?,
                    body,
                },
                _ => Self::Other { header, body },
            },
            _ => Self::Other { header, body },
        })
    }

    /// The partial ID the CCCH SDB gives this message: 0 for
    /// null, 2 for an Immediate Assignment, 3 for a Page Request, otherwise derived from the
    /// group ID (paging, proceeding, grant and complete), Individual ID (renewal and
    /// group reconnect echo/accept), or the 24-bit ID (US types). `None` for
    /// messages without a known rule.
    pub fn partial_id(&self) -> Option<u8> {
        let derived = |id| Some(dimrs_l2::ccch::partial_id(id));
        match self {
            Self::Null => Some(PARTIAL_ID_NULL),
            Self::PageRequest(_) => Some(PARTIAL_ID_PAGE_REQUEST),
            Self::ImmediateAssignment(_) => Some(PARTIAL_ID_IMMEDIATE_ASSIGNMENT),
            Self::ImmediateAssignmentReject(_) => Some(PARTIAL_ID_IMMEDIATE_ASSIGNMENT_REJECT),
            Self::RegistrationRenewal { registration, .. } => derived(registration.individual_id),
            Self::GroupCallIncomingRequest(m) => derived(m.group_id_1),
            Self::GroupCallAccept(GroupCallAccept { group_id, .. })
            | Self::GroupCallGrant(GroupCallGrant { group_id, .. })
            | Self::GroupCallComplete(GroupCallComplete { group_id, .. }) => derived(*group_id),
            Self::IdentifiedUsMessage { id, .. } | Self::NetworkAddressed { id, .. } => {
                derived(*id)
            }
            Self::GroupCallReconnect {
                response:
                    crate::reconnect::GroupReconnectResponse::Echo
                    | crate::reconnect::GroupReconnectResponse::Accept,
                reconnect,
            } => derived(reconnect.individual_id),
            Self::GroupCallReconnect { .. }
            | Self::PrivateCallReconnect { .. }
            | Self::PrivateCallProceedingOriginator(_)
            | Self::PrivateCallProceedingTarget(_)
            | Self::PrivateCallCompleteOriginator(_)
            | Self::PrivateCallCompleteTarget(_)
            | Self::PrivateCallAbortEcho(_)
            | Self::GroupCallAbortEcho(_)
            | Self::DeactivationEcho(_)
            | Self::PrivateCallPagingRequest(_)
            | Self::Other { .. } => None,
        }
    }

    pub fn encode(&self) -> Option<Result<[u8; CCCH_PDU_OCTETS], L3Error>> {
        match self {
            Self::Null => Some(Ok(NULL_FILL)),
            Self::GroupCallReconnect {
                response,
                reconnect,
            } => Some(reconnect.encode(*response)),
            Self::PrivateCallReconnect {
                response,
                reconnect,
            } => Some(reconnect.encode_response(*response)),
            Self::PrivateCallProceedingOriginator(proceeding) => {
                Some(proceeding.encode_originator())
            }
            Self::PrivateCallProceedingTarget(proceeding) => Some(proceeding.encode_target()),
            Self::PrivateCallCompleteOriginator(complete) => Some(complete.encode_originator()),
            Self::PrivateCallCompleteTarget(complete) => Some(complete.encode_target()),
            Self::PrivateCallAbortEcho(echo) => Some(echo.encode_echo()),
            Self::GroupCallAbortEcho(echo) => Some(echo.encode()),
            Self::DeactivationEcho(echo) => Some(echo.encode_echo()),
            Self::PrivateCallPagingRequest(page) => Some(page.encode_request()),
            Self::RegistrationRenewal {
                response,
                registration,
            } => Some(registration.encode(*response)),
            Self::PageRequest(p) => Some(p.encode()),
            Self::ImmediateAssignment(ia) => Some(ia.params().encode()),
            Self::ImmediateAssignmentReject(reject) => Some(reject.encode()),
            Self::GroupCallIncomingRequest(request) => Some(request.encode()),
            Self::GroupCallAccept(accept) => Some(accept.encode()),
            Self::GroupCallGrant(grant) => Some(grant.encode()),
            Self::GroupCallComplete(complete) => Some(complete.encode()),
            _ => None,
        }
    }

    /// PD and message type, `None` for the null PDU.
    pub fn message_key(&self) -> Option<(ProtocolDiscriminator, u8)> {
        let rr = |mt| Some((ProtocolDiscriminator::RadioResource, mt));
        let rr2 = |mt| Some((ProtocolDiscriminator::RadioResource2, mt));
        match self {
            Self::Null => None,
            Self::GroupCallReconnect { response, .. } => rr2(response.wire()),
            Self::PrivateCallReconnect { response, .. } => rr2(response.wire()),
            Self::PrivateCallProceedingOriginator(_) => {
                rr2(crate::private_call::PROCEEDING_ORIGINATOR)
            }
            Self::PrivateCallProceedingTarget(_) => rr2(crate::private_call::PROCEEDING_TARGET),
            Self::PrivateCallCompleteOriginator(_) => rr2(crate::private_call::COMPLETE_ORIGINATOR),
            Self::PrivateCallCompleteTarget(_) => rr2(crate::private_call::COMPLETE_TARGET),
            Self::PrivateCallAbortEcho(_) => rr2(crate::call_abort::PRIVATE_ABORT_ECHO),
            Self::GroupCallAbortEcho(_) => rr2(crate::call_abort::GROUP_ABORT_ECHO),
            Self::DeactivationEcho(_) => rr2(crate::deactivation::ECHO),
            Self::PrivateCallPagingRequest(_) => rr2(crate::private_call::PAGING_REQUEST),
            Self::PageRequest(_) => rr(RR_PAGE_REQUEST),
            Self::ImmediateAssignment(_) => rr(RR_IMMEDIATE_ASSIGNMENT),
            Self::ImmediateAssignmentReject(_) => rr(RR_IMMEDIATE_ASSIGNMENT_REJECT),
            Self::RegistrationRenewal { response, .. } => rr2(response.wire()),
            Self::GroupCallIncomingRequest(_) => rr2(RR2_GROUP_CALL_INCOMING_REQUEST),
            Self::GroupCallAccept(_) => rr2(RR2_GROUP_CALL_ACCEPT),
            Self::GroupCallGrant(_) => rr2(RR2_GROUP_CALL_GRANT),
            Self::GroupCallComplete(_) => rr2(RR2_GROUP_CALL_COMPLETE),
            Self::IdentifiedUsMessage { header, .. }
            | Self::NetworkAddressed { header, .. }
            | Self::Other { header, .. } => Some((header.pd, header.message_type)),
        }
    }
}

fn pad_to_pdu(field: &'static str, message: &[u8]) -> Result<[u8; CCCH_PDU_OCTETS], L3Error> {
    if message.len() > CCCH_PDU_OCTETS {
        return Err(L3Error::ListTooLong {
            field,
            octets: message.len(),
            max: CCCH_PDU_OCTETS,
        });
    }
    let mut pdu = NULL_FILL;
    pdu[..message.len()].copy_from_slice(message);
    Ok(pdu)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ie::{ChannelDescriptorParams, ChannelType};
    use dimrs_l2::Channel;

    fn octets(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn group_call_complete_preserves_rr_cause_modifier_and_nonzero_trailing_byte() {
        for cause in 0..=u8::MAX {
            for modifier in 0..=u8::MAX {
                let raw = [7, 0x17, 1, 2, 3, 4, 5, 6, cause, modifier, 0xA5];
                let parsed = CcchMessage::parse(&raw).unwrap();
                let CcchMessage::GroupCallComplete(complete) = parsed else {
                    panic!("complete")
                };
                assert_eq!(complete.individual_id, 0x010203);
                assert_eq!(complete.group_id, 0x040506);
                assert_eq!(complete.rr_cause, cause);
                assert_eq!(complete.modifier, modifier);
                assert_eq!(complete.trailing.as_slice(), &[0xA5]);
                assert_eq!(complete.encode().unwrap(), raw);
                assert_eq!(
                    parsed.partial_id(),
                    Some(dimrs_l2::ccch::partial_id(0x040506))
                );
            }
        }
        let raw = [7, 0x17, 0, 0, 1, 0, 0, 1, 0x80, 0, 0];
        let complete = GroupCallComplete {
            individual_id: 1,
            group_id: 1,
            rr_cause: 0x80,
            modifier: 0,
            trailing: OctetString::new(&[]),
        };
        assert_eq!(complete.encode().unwrap(), raw);
        for length in 1..10 {
            assert!(CcchMessage::parse(&raw[..length]).is_err());
        }
        let mut extended = raw.to_vec();
        extended.push(0);
        assert!(CcchMessage::parse(&extended).is_err());
        for kind in [0x57, 0x97, 0xD7] {
            let mut aliased = raw;
            aliased[1] = kind;
            assert!(matches!(
                CcchMessage::parse(&aliased).unwrap(),
                CcchMessage::Other { .. }
            ));
        }
        let mut other_ti = raw;
        other_ti[0] = 0x17;
        assert!(matches!(
            CcchMessage::parse(&other_ti).unwrap(),
            CcchMessage::Other { .. }
        ));
    }

    #[test]
    fn immediate_assignment() {
        let m = CcchMessage::parse(&octets("063F4159695D4619B04201")).unwrap();
        let CcchMessage::ImmediateAssignment(ia) = m else {
            panic!("{m:?}");
        };
        assert_eq!(ia.channel_descriptor.channel_type, ChannelType::Dcch);
        assert_eq!(ia.channel_descriptor.carrier, 345);
        assert_eq!(
            ia.channel_descriptor.channel,
            Some(Channel {
                interleave: 12,
                offset: 9
            })
        );
        assert_eq!(ia.random_reference, 0x5D_4619);
        assert_eq!(
            ia.request_reference,
            RequestReference {
                sub_slot: 1,
                slot_number: 12354
            }
        );
        assert_eq!(ia.time_alignment, 1);
    }

    #[test]
    fn group_call_encoders_round_trip_messages_and_partial_ids() {
        for raw in [
            "0713123456000064000000",
            "0711000064000000000000",
            "0714003456000064215925",
            "0717000000000064800000",
        ] {
            let expected = octets(raw);
            let message = CcchMessage::parse(&expected).unwrap();
            let encoded = message.encode().unwrap().unwrap();
            assert_eq!(encoded.as_slice(), expected);
            let decoded = CcchMessage::parse(&encoded).unwrap();
            assert_eq!(decoded, message);
            assert_eq!(decoded.partial_id(), message.partial_id());
        }
    }

    #[test]
    fn group_call_encoders_reject_oversized_ids_and_invalid_channel_fields() {
        let invalid_id = DISPATCH_ID_MAX + 1;
        let mut incoming = GroupCallIncomingRequest {
            group_id_1: invalid_id,
            group_id_2: 0,
            modifier_1: 0,
            modifier_2: 0,
        };
        assert!(incoming.encode().is_err());
        incoming.group_id_1 = 0;
        incoming.group_id_2 = invalid_id;
        assert!(incoming.encode().is_err());
        let mut accept = GroupCallAccept {
            individual_id: invalid_id,
            group_id: 1,
            modifier: 0,
        };
        assert!(accept.encode().is_err());
        accept.individual_id = 1;
        accept.group_id = invalid_id;
        assert!(accept.encode().is_err());
        let mut complete = GroupCallComplete {
            individual_id: invalid_id,
            group_id: 1,
            rr_cause: 0x80,
            modifier: 0,
            trailing: OctetString::new(&[]),
        };
        assert!(complete.encode().is_err());
        complete.individual_id = 1;
        complete.group_id = invalid_id;
        assert!(complete.encode().is_err());
        let CcchMessage::GroupCallGrant(mut grant) =
            CcchMessage::parse(&octets("0714003456000064215925")).unwrap()
        else {
            panic!("expected grant");
        };
        grant.group_id = invalid_id;
        assert!(grant.encode().is_err());
        grant.group_id = 1;
        grant.channel_assignment.carrier = 4096;
        assert!(grant.encode().is_err());
        grant.channel_assignment.carrier = 345;
        grant.channel_assignment.time_alignment = 16;
        assert!(grant.encode().is_err());
    }

    #[test]
    fn group_call_grant_reads_the_us_channel() {
        let m = CcchMessage::parse(&octets("0714003456000064215925")).unwrap();
        let CcchMessage::GroupCallGrant(g) = m else {
            panic!("{m:?}");
        };
        assert_eq!(g.individual_id_fragment, 0x3456);
        assert_eq!(g.group_id, 0x64);
        assert_eq!(g.channel_assignment.time_alignment, 2);
        assert_eq!(
            g.channel_assignment.channel,
            Some(Channel {
                interleave: 6,
                offset: 5
            })
        );
    }

    #[test]
    fn null_page_and_us_types() {
        assert_eq!(CcchMessage::parse(&[0; 11]).unwrap(), CcchMessage::Null);
        assert_eq!(
            CcchMessage::parse(&octets("062105F4ABCDEF12000000")).unwrap(),
            CcchMessage::PageRequest(PageRequest {
                mobile_identity: MobileIdentity::Tmsi(0xABCD_EF12)
            })
        );
        let m = CcchMessage::parse(&octets("073A00F110000212345600")).unwrap();
        let CcchMessage::NetworkAddressed {
            network, value, id, ..
        } = m
        else {
            panic!("{m:?}");
        };
        assert_eq!((network.mcc(), network.ndc()), ("001".into(), "01".into()));
        assert_eq!((value, id), (2, 0x12_3456));
        let m = CcchMessage::parse(&octets("0704654321123456000000")).unwrap();
        assert!(matches!(
            m,
            CcchMessage::IdentifiedUsMessage { id: 0x65_4321, .. }
        ));
    }

    #[test]
    fn truncated_grant_is_an_error() {
        assert!(CcchMessage::parse(&octets("071400")).is_err());
    }

    #[test]
    fn an_assignment_for_a_random_access_burst_encodes_to_the_expected_octets() {
        let params = ImmediateAssignmentParams {
            channel_descriptor: ChannelDescriptorParams {
                channel_type: ChannelType::Dcch,
                carrier: 345,
                channel_identifier: 0x69,
            },
            random_reference: 0x5D_4619,
            request_reference: RequestReference {
                sub_slot: 1,
                slot_number: 12354,
            },
            time_alignment: 1,
        };
        let pdu = params.encode().unwrap();
        assert_eq!(&pdu[..], &octets("063F4159695D4619B04201")[..]);
        let CcchMessage::ImmediateAssignment(ia) = CcchMessage::parse(&pdu).unwrap() else {
            panic!("an Immediate Assignment decodes as one");
        };
        assert_eq!(ia.params(), params);
        assert_eq!(
            ia.channel_descriptor.channel,
            Some(Channel {
                interleave: 12,
                offset: 9
            })
        );
    }

    #[test]
    fn a_reject_round_trips_through_the_decoder_and_uses_the_assignment_partial_id() {
        let reject = ImmediateAssignmentReject {
            random_reference: 0x5D_4619,
            request_reference: RequestReference {
                sub_slot: 1,
                slot_number: 12354,
            },
        };
        let pdu = reject.encode().unwrap();
        // Header $06 $3A, Random Reference $5D4619, Request Reference $B042, then padding.
        assert_eq!(&pdu[..], &octets("063A5D4619B04200000000")[..]);
        let CcchMessage::ImmediateAssignmentReject(decoded) = CcchMessage::parse(&pdu).unwrap()
        else {
            panic!("an Immediate Assignment Reject decodes as one");
        };
        assert_eq!(decoded, reject);
        assert_eq!(
            CcchMessage::ImmediateAssignmentReject(reject).encode(),
            Some(Ok(pdu))
        );
        assert_eq!(
            CcchMessage::ImmediateAssignmentReject(reject).message_key(),
            Some((
                ProtocolDiscriminator::RadioResource,
                RR_IMMEDIATE_ASSIGNMENT_REJECT
            ))
        );
        assert_eq!(
            CcchMessage::ImmediateAssignmentReject(reject).partial_id(),
            Some(PARTIAL_ID_IMMEDIATE_ASSIGNMENT)
        );
        assert_eq!(
            crate::message_name(
                ProtocolDiscriminator::RadioResource,
                RR_IMMEDIATE_ASSIGNMENT_REJECT
            ),
            Some("Immediate Assignment Reject")
        );
    }

    #[test]
    fn a_reject_with_an_unencodable_reference_is_rejected() {
        let reject = ImmediateAssignmentReject {
            random_reference: 0x0100_0000,
            request_reference: RequestReference {
                sub_slot: 0,
                slot_number: 1,
            },
        };
        assert_eq!(
            reject.encode(),
            Err(L3Error::NotEncodable {
                field: "Random Reference",
                value: 0x0100_0000
            })
        );
    }

    #[test]
    fn a_tmsi_page_and_null_fill_encode_to_the_expected_octets() {
        let page = PageRequest {
            mobile_identity: MobileIdentity::Tmsi(0xABCD_EF12),
        };
        assert_eq!(
            &page.encode().unwrap()[..],
            &octets("062105F4ABCDEF12000000")[..]
        );
        assert_eq!(NULL_FILL, [0; CCCH_PDU_OCTETS]);
        assert_eq!(CcchMessage::parse(&NULL_FILL).unwrap(), CcchMessage::Null);
        assert_eq!(CcchMessage::Null.encode().unwrap(), Ok(NULL_FILL));
    }

    #[test]
    fn a_request_reference_outside_the_fifteen_bit_slot_number_is_rejected() {
        let reference = RequestReference {
            sub_slot: 0,
            slot_number: 0x8000,
        };
        assert_eq!(
            reference.octets(),
            Err(L3Error::NotEncodable {
                field: "Request Reference SN",
                value: 0x8000
            })
        );
        assert!(
            RequestReference {
                sub_slot: 2,
                slot_number: 0
            }
            .octets()
            .is_err()
        );
    }

    #[test]
    fn a_long_identity_does_not_fit_a_page_request() {
        let page = PageRequest {
            mobile_identity: MobileIdentity::from_value(&[0x01; 9]),
        };
        assert_eq!(
            page.encode(),
            Err(L3Error::ListTooLong {
                field: "Page Request",
                octets: 12,
                max: CCCH_PDU_OCTETS
            })
        );
    }
}
