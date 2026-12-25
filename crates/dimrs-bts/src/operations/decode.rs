use std::collections::BTreeMap;

use dimrs_l3::dcch::DcchMobileIdentity;
use dimrs_l3::registration::{self as wire, DispatchAccept, DispatchRequest, RegistrationControl};
use dimrs_l3::{BroadcastMessage, CcchMessage, DcchL3Body, DcchL3Message, Header, RachMessage};
use serde::Serialize;

use super::proto::{DecodeStatus, IdentityKind, L3Message};

// STD-32 Table 4.5.3.5-1 assigns bit 7 to N(S). US MM types use bit 8.
const MESSAGE_SEQUENCE_BIT: u8 = 0x40;

pub(super) fn message_type(raw: &[u8]) -> Option<u32> {
    raw.get(1)
        .map(|value| u32::from(value & !MESSAGE_SEQUENCE_BIT))
}

#[derive(Serialize)]
struct DispatchAcceptDetails<'a> {
    #[serde(flatten)]
    accept: &'a DispatchAccept,
    optional_elements: Vec<dimrs_l3::mm_optional::MmOptionalIe>,
    group_id_list_overrides_legacy: bool,
}

#[derive(Serialize)]
struct RegistrationControlDetails<'a> {
    #[serde(flatten)]
    pdu: &'a wire::RegistrationControlPdu,
    #[serde(skip_serializing_if = "Option::is_none")]
    requested_identity_type: Option<dimrs_l3::mm_optional::IdentityType>,
}

pub(crate) struct Decoded {
    pub message: L3Message,
    pub identity: Option<(IdentityKind, String)>,
}

pub(crate) fn decode(mut message: L3Message) -> Decoded {
    message.decoded = None;
    message.undecoded.clear();
    message.parse_error.clear();
    message.protocol_discriminator = None;
    message.message_type = None;
    message.transaction_id = None;
    message.decode_status = DecodeStatus::Unknown as i32;
    message.name = "Unknown L3 message".into();
    let mut identity = None;
    if message.raw_pdu.len() < 2 {
        message.decode_status = DecodeStatus::Malformed as i32;
        message.parse_error = "L3 header needs at least two octets".into();
        return Decoded { message, identity };
    }
    if let Ok(header) = Header::parse(&message.raw_pdu) {
        message.protocol_discriminator = Some(u32::from(header.pd.wire()));
        message.message_type = message_type(&message.raw_pdu);
        message.transaction_id = Some(u32::from(header.ti));
    }
    let raw = &message.raw_pdu;
    let decoded = if message.channel == "RACH" {
        RachMessage::parse(raw).map(|parsed| {
            match parsed {
                RachMessage::GroupCallReconnectRequest(reconnect) => {
                    message.name = "Group Call Reconnect Request".into();
                    if !reconnect.has_defined_talkgroup_index() {
                        message.undecoded.push("Reserved talkgroup index zero retained without interpretation".into());
                    }
                    message.decode_status = reconnect_status(reconnect.has_standard_network_code(), &[], &mut message.undecoded) as i32;
                }
                RachMessage::PrivateCallReconnectRequest(reconnect) => {
                    message.name = "Private Call Reconnect Request".into();
                    message.decode_status = reconnect_status(reconnect.has_standard_network_code(), reconnect.trailing.as_slice(), &mut message.undecoded) as i32;
                }
                RachMessage::PrivateCallAbort(abort) => {
                    identity = Some(rach_individual(&mut message, abort.individual_id));
                    message.name = "Private Call Abort".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::GroupCallAbort(abort) => {
                    identity = Some(rach_individual(&mut message, abort.individual_id));
                    message.name = "Group Call Abort".into();
                    message.decode_status = if dimrs_l3::call_abort::modifier_is_defined(abort.modifier) {
                        DecodeStatus::Decoded
                    } else {
                        message.undecoded.push("Group call modifier retained without interpretation. STD-32 defines only ordinary and emergency calls".into());
                        DecodeStatus::Partial
                    } as i32;
                }
                RachMessage::PrivateCallRequest(request) => {
                    identity = Some(rach_individual(&mut message, request.originator_id));
                    message.name = "Private Call Request".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::PrivateCallPagingResponse(response) => {
                    identity = Some(rach_individual(&mut message, response.target_id));
                    message.name = "Private Call Paging Response".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::RegistrationRenewal(renewal) => {
                    identity = Some(rach_individual(&mut message, renewal.individual_id));
                    message.name = "Registration Renewal Request".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::ChannelRequest(_) => {
                    message.name = "Channel Request".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::GroupCallRequest { individual_id, .. } => {
                    identity = Some(rach_individual(&mut message, individual_id));
                    message.name = "Group Call Request".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::GroupCallFloorRequest { individual_id, .. } => {
                    identity = Some(rach_individual(&mut message, individual_id));
                    message.name = "Group Call Update Request".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::GroupCallIncomingResponse { individual_id, .. } => {
                    identity = Some(rach_individual(&mut message, individual_id));
                    message.name = "Group Call Paging Response".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::AssignmentAccess { .. } => {
                    message.name = "Assignment Access".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::DeregistrationRequest { individual_id } => {
                    identity = Some(rach_individual(&mut message, individual_id));
                    message.name = "De-activate Request".into();
                    message.decode_status = DecodeStatus::Decoded as i32;
                }
                RachMessage::Other { .. } => {
                    message.undecoded.push("Unrecognized RACH body".into())
                }
                _ => message
                    .undecoded
                    .push("Unsupported RACH body retained in raw PDU".into()),
            }
            structured(&parsed)
        })
    } else if message.channel == "TCCH"
        && message.direction == super::proto::Direction::Uplink as i32
    {
        dimrs_l3::tcch_uplink::TcchUplinkPdu::parse(raw).map(|parsed| {
            let Some(parsed) = parsed else {
                message.name = "Unknown uplink TCCH message".into();
                message
                    .undecoded
                    .push("Uplink TCCH body has no verified interpretation".into());
                return None;
            };
            message.name = parsed.body.name().into();
            message.decode_status = if parsed.has_undecoded_elements() {
                message
                    .undecoded
                    .push("Uplink TCCH trailing bytes retain undecoded values".into());
                DecodeStatus::Partial
            } else {
                DecodeStatus::Decoded
            } as i32;
            if let dimrs_l3::tcch_uplink::TcchUplinkBody::PrivateCallUpdateRequest {
                individual_id,
            } = parsed.body
            {
                identity = Some((IdentityKind::Individual, format!("{individual_id:06X}")));
            }
            structured(&parsed)
        })
    } else if matches!(message.channel.as_str(), "BCCH" | "TCCH") {
        BroadcastMessage::parse(raw).map(|parsed| {
            message.name = match &parsed {
                BroadcastMessage::SystemInformation0(_) => "System Information 0",
                BroadcastMessage::SystemInformation1(_) => "System Information 1",
                BroadcastMessage::TcchSystemInformation(_) => "TCCH System Information",
                BroadcastMessage::Other { .. } => "Unknown broadcast message",
            }
            .into();
            message.undecoded = parsed
                .undecoded_fields()
                .into_iter()
                .map(String::from)
                .collect();
            message.decode_status = if matches!(parsed, BroadcastMessage::Other { .. }) {
                DecodeStatus::Unknown
            } else if message.undecoded.is_empty() {
                DecodeStatus::Decoded
            } else {
                DecodeStatus::Partial
            } as i32;
            structured(&parsed)
        })
    } else if message.channel == "CCCH" {
        CcchMessage::parse(raw).map(|parsed| {
            let name = match &parsed {
                CcchMessage::RegistrationRenewal { response, .. } => response.name(),
                CcchMessage::Null => "Null fill",
                CcchMessage::GroupCallReconnect { response, .. } => response.name(),
                CcchMessage::PrivateCallReconnect { response, .. } => response.name(),
                CcchMessage::PrivateCallAbortEcho(_) => "Private Call Abort Echo",
                CcchMessage::GroupCallAbortEcho(_) => "Group Call Abort Echo",
                CcchMessage::DeactivationEcho(_) => "Deactivation Request Echo",
                CcchMessage::PrivateCallPagingRequest(_) => "Private Call Paging Request",
                CcchMessage::PrivateCallProceedingOriginator(_) => "Private Call Proceeding-Originator",
                CcchMessage::PrivateCallProceedingTarget(_) => "Private Call Proceeding-Target",
                CcchMessage::PrivateCallCompleteOriginator(_) => "Private Call Complete-Originator",
                CcchMessage::PrivateCallCompleteTarget(_) => "Private Call Complete-Target",
                CcchMessage::PageRequest(_) => "Page Request",
                CcchMessage::ImmediateAssignment(_) => "Immediate Assignment",
                CcchMessage::ImmediateAssignmentReject(_) => "Immediate Assignment Reject",
                CcchMessage::GroupCallIncomingRequest(_) => "Group Call Paging Request",
                CcchMessage::GroupCallAccept(_) => "Group Call Proceeding",
                CcchMessage::GroupCallGrant(_) => "Group Call Grant",
                CcchMessage::GroupCallComplete(_) => "Group Call Complete",
                CcchMessage::IdentifiedUsMessage { .. } => "Identified US message",
                CcchMessage::NetworkAddressed { .. } => "Network-addressed US message",
                CcchMessage::Other { .. } => "Unknown CCCH message",
                _ => "Unknown CCCH message",
            };
            message.name = name.into();
            message.decode_status = match parsed {
                CcchMessage::Other { .. } => DecodeStatus::Unknown,
                CcchMessage::GroupCallReconnect { reconnect, .. } => reconnect_status(reconnect.has_standard_network_code(), reconnect.trailing.as_slice(), &mut message.undecoded),
                CcchMessage::PrivateCallReconnect { reconnect, .. } => reconnect_status(reconnect.has_standard_network_code(), reconnect.trailing.as_slice(), &mut message.undecoded),
                CcchMessage::GroupCallAbortEcho(echo) => {
                    if dimrs_l3::call_abort::modifier_is_defined(echo.modifier) {
                        DecodeStatus::Decoded
                    } else {
                        message.undecoded.push("Group call modifier retained without interpretation. STD-32 defines only ordinary and emergency calls".into());
                        DecodeStatus::Partial
                    }
                }
                CcchMessage::PrivateCallProceedingOriginator(proceeding) | CcchMessage::PrivateCallProceedingTarget(proceeding) => {
                    if proceeding.trailing.as_slice().iter().any(|value| *value != 0) {
                        message.undecoded.push("Nonzero trailing Private Call Proceeding bytes retained without interpretation".into());
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                CcchMessage::PrivateCallCompleteOriginator(complete) | CcchMessage::PrivateCallCompleteTarget(complete) => {
                    message.undecoded.push("RR cause retained without interpretation. STD-32 does not define cause values".into());
                    if complete.trailing.as_slice().iter().any(|value| *value != 0) {
                        message.undecoded.push("Nonzero trailing Private Call Complete bytes retained without interpretation".into());
                    }
                    DecodeStatus::Partial
                }
                CcchMessage::GroupCallComplete(complete) => {
                    message.undecoded.push("RR cause retained without interpretation. STD-32 does not define cause values".into());
                    if complete.trailing.as_slice().iter().any(|value| *value != 0) {
                        message.undecoded.push("Nonzero trailing Group Call Complete byte retained without interpretation".into());
                    }
                    DecodeStatus::Partial
                }
                CcchMessage::IdentifiedUsMessage { .. } | CcchMessage::NetworkAddressed { .. } => {
                    message.undecoded.push("US extension body is opaque".into());
                    DecodeStatus::Partial
                }
                CcchMessage::Null
                | CcchMessage::PrivateCallAbortEcho(_)
                | CcchMessage::DeactivationEcho(_)
                | CcchMessage::PrivateCallPagingRequest(_)
                | CcchMessage::PageRequest(_)
                | CcchMessage::ImmediateAssignment(_)
                | CcchMessage::ImmediateAssignmentReject(_)
                | CcchMessage::RegistrationRenewal { .. }
                | CcchMessage::GroupCallIncomingRequest(_)
                | CcchMessage::GroupCallAccept(_)
                | CcchMessage::GroupCallGrant(_) => DecodeStatus::Decoded,
                _ => {
                    message.undecoded.push("Unsupported CCCH message retained in raw PDU".into());
                    DecodeStatus::Unknown
                }
            } as i32;
            structured(&parsed)
        })
    } else if matches!(
        wire::mm_type(raw),
        Some(wire::US_REGISTRATION_REQUEST | wire::STD_REGISTRATION_REQUEST)
    ) {
        DispatchRequest::parse(raw).map(|parsed| {
            message.name = "Dispatch Registration Request".into();
            identity = Some(super::ledger::identity_key(&parsed.identity));
            message.decode_status = if parsed.has_undecoded_elements() {
                message.undecoded.push(
                    "Registration classmark or optional fields retain undecoded values".into(),
                );
                DecodeStatus::Partial
            } else {
                DecodeStatus::Decoded
            } as i32;
            structured(&parsed)
        })
    } else if matches!(
        wire::mm_type(raw),
        Some(wire::US_REGISTRATION_ACCEPT | wire::STD_REGISTRATION_ACCEPT)
    ) {
        DispatchAccept::parse(raw).map(|parsed| {
            message.name = "Dispatch Registration Accept".into();
            if parsed.network.has_undecoded_elements() {
                message.undecoded.push(
                    "Registration network code contains unsupported digits or filler bits".into(),
                );
            }
            let optional_elements = match parsed.optional_elements() {
                Ok(elements) => elements,
                Err(error) => {
                    message
                        .undecoded
                        .push(format!("Registration optional bytes retained: {error}"));
                    Vec::new()
                }
            };
            if optional_elements
                .iter()
                .any(dimrs_l3::mm_optional::MmOptionalIe::has_undecoded_elements)
            {
                message.undecoded.push(
                    "Registration options contain fields without a verified interpretation".into(),
                );
            }
            message.decode_status = if message.undecoded.is_empty() {
                DecodeStatus::Decoded
            } else {
                DecodeStatus::Partial
            } as i32;
            let group_id_list_overrides_legacy = optional_elements.iter().any(|element| {
                matches!(element, dimrs_l3::mm_optional::MmOptionalIe::GroupIdList(_))
            });
            structured(&DispatchAcceptDetails {
                accept: &parsed,
                optional_elements,
                group_id_list_overrides_legacy,
            })
        })
    } else if wire::mm_type(raw) == Some(wire::LOCATION_UPDATE_REQUEST) {
        wire::LocationUpdateRequest::parse(raw).map(|parsed| {
            message.name = "Location Updating Request".into();
            message.decode_status = if parsed.has_undecoded_elements() {
                message.undecoded.push("Location update flags, network, classmark or optional fields retain undecoded values".into());
                DecodeStatus::Partial
            } else { DecodeStatus::Decoded } as i32;
            identity = Some(super::ledger::identity_key(&parsed.identity));
            structured(&parsed)
        })
    } else if wire::mm_type(raw) == Some(wire::IDENTITY_RESPONSE) {
        wire::IdentityResponsePdu::parse(raw).map(|parsed| {
            message.name = "Identity Response".into();
            message.decode_status = if parsed.has_undecoded_elements() {
                message
                    .undecoded
                    .push("Identity Response trailing bytes retain undecoded values".into());
                DecodeStatus::Partial
            } else {
                DecodeStatus::Decoded
            } as i32;
            identity = Some(super::ledger::identity_key(&parsed.identity));
            structured(&parsed)
        })
    } else if matches!(
        wire::mm_type(raw),
        Some(
            wire::LOCATION_UPDATE_ACCEPT
                | wire::IDENTITY_REQUEST
                | wire::LOCATION_UPDATE_REJECT
                | wire::REGISTRATION_REJECT
                | wire::US_REGISTRATION_REJECT
                | wire::STD_REGISTRATION_REQUIRED
                | wire::STD_REGISTRATION_COMPLETE
                | wire::US_REGISTRATION_COMPLETE
                | wire::TMSI_REALLOCATION_COMPLETE
        )
    ) {
        wire::RegistrationControlPdu::parse(raw).map(|pdu| {
            let parsed = &pdu.control;
            message.name = match parsed {
                RegistrationControl::LocationUpdateAccept {..} => "Location Updating Accept",
                RegistrationControl::IdentityRequest {..} => "Identity Request",
                RegistrationControl::Reject {..} => "Registration Reject",
                RegistrationControl::Complete => "Registration Complete",
                RegistrationControl::Required => "Registration Required",
                _ => "Unsupported Registration Control",
            }.into();
            message.decode_status = if matches!(parsed, RegistrationControl::LocationUpdateAccept { network, trailing, .. } if network.has_undecoded_elements() || !trailing.is_empty()) {
                message.undecoded.push("Location update accept contains unsupported network or trailing fields".into());
                DecodeStatus::Partial
            } else if matches!(parsed, RegistrationControl::IdentityRequest { identity_type } if !dimrs_l3::mm_optional::IdentityType::from_wire(*identity_type).is_defined()) {
                message.undecoded.push("Identity request type is not defined by STD-32".into());
                DecodeStatus::Partial
            } else if matches!(parsed, RegistrationControl::LocationUpdateAccept {..} | RegistrationControl::IdentityRequest {..} | RegistrationControl::Reject {..} | RegistrationControl::Complete | RegistrationControl::Required) {
                DecodeStatus::Decoded
            } else {
                message.undecoded.push("Registration control variant has no verified interpretation".into());
                DecodeStatus::Partial
            } as i32;
            if !pdu.unparsed_extensions.is_empty() {
                message.undecoded.push("Registration control extensions retained without interpretation".into());
                message.decode_status = DecodeStatus::Partial as i32;
            }
            let requested_identity_type = match parsed {
                RegistrationControl::IdentityRequest { identity_type } => Some(dimrs_l3::mm_optional::IdentityType::from_wire(*identity_type)),
                _ => None,
            };
            structured(&RegistrationControlDetails { pdu: &pdu, requested_identity_type })
        })
    } else {
        DcchL3Message::parse(raw).map(|parsed| {
            message.name = parsed.body.name().into();
            message.decode_status = match &parsed.body {
                DcchL3Body::Unknown { .. } => {
                    message
                        .undecoded
                        .push("Unknown message body retained in raw PDU".into());
                    DecodeStatus::Unknown
                }
                DcchL3Body::UsDispatchRegistrationRequest { .. }
                | DcchL3Body::UsDispatchRegistrationReply { .. } => {
                    message.undecoded.push("US dispatch body is opaque".into());
                    DecodeStatus::Partial
                }
                DcchL3Body::CmServiceRequest(request) => {
                    identity = mobile_identity(&request.mobile_identity);
                    if request.has_undecoded_elements() {
                        message.undecoded.push("Service type, key sequence, identity, classmark or optional information retains undecoded values".into());
                        DecodeStatus::Partial
                    } else { DecodeStatus::Decoded }
                }
                DcchL3Body::PageResponse2(response) => {
                    identity = response.identity.as_ref().map(super::ledger::identity_key);
                    if response.has_undecoded_elements() {
                        message.undecoded.push("Paging identity, classmark, or trailing fields retain undecoded bytes".into());
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                DcchL3Body::PageResponse(response) => {
                    identity = mobile_identity(&response.mobile_identity);
                    message.undecoded.push(
                        "Paging option retained without interpretation. Additional classmark and optional information elements may remain".into(),
                    );
                    DecodeStatus::Partial
                }
                DcchL3Body::ImsiDetachIndication(detach) => {
                    identity = Some(super::ledger::identity_key(&detach.identity));
                    if detach.has_undecoded_elements() {
                        message.undecoded.push("IMSI detach classmark or trailing bytes retain unsupported values".into());
                        DecodeStatus::Partial
                    } else { DecodeStatus::Decoded }
                }
                DcchL3Body::CpData(data) => {
                    if matches!(&data.relay, dimrs_l3::sms::RpMessage::StatusReport { .. }) {
                        message.name = "SMS Status Report".into();
                    }
                    if matches!(&data.relay, dimrs_l3::sms::RpMessage::Data { tpdu, .. }
                        if tpdu.has_undecoded_elements()) || matches!(&data.relay, dimrs_l3::sms::RpMessage::StatusReport { report, .. }
                        if report.has_undecoded_elements())
                    {
                        message.undecoded.push(
                            "Unsupported SMS coding, header, or report fields retain raw values".into(),
                        );
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                DcchL3Body::DispatchControl(control) => {
                    if control.has_undecoded_elements() {
                        message.undecoded.push("Trailing dispatch control bytes retained".into());
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                DcchL3Body::RadioResourceStatus(_) => {
                    message.undecoded.push("RR Status cause and Option bytes have no verified interpretation".into());
                    DecodeStatus::Partial
                }
                DcchL3Body::RadioResource(resource) => {
                    if resource.has_undecoded_elements() {
                        message.undecoded.push("RR fields retain undecoded values".into());
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                DcchL3Body::AssignmentFailure { .. } => {
                    message.undecoded.push("RR cause number has no verified interpretation".into());
                    DecodeStatus::Partial
                }
                DcchL3Body::AssignmentCommand(command) => {
                    if !command.has_undecoded_elements() {
                        DecodeStatus::Decoded
                    } else {
                        message
                            .undecoded
                            .push("Assignment channel or option fields retain undecoded values".into());
                        DecodeStatus::Partial
                    }
                }
                DcchL3Body::ChannelRelease(release) => {
                    if release.options.is_empty() {
                        DecodeStatus::Decoded
                    } else {
                        message
                            .undecoded
                            .push("Channel release option octets retain raw encodings".into());
                        DecodeStatus::Partial
                    }
                }
                DcchL3Body::SupplementaryServices(ss) => {
                    if ss.has_undecoded_elements() {
                        message.undecoded.push("SS payloads or optional fields retain undecoded values".into());
                        DecodeStatus::Partial
                    } else {DecodeStatus::Decoded}
                }
                DcchL3Body::CallControl(call) => {
                    if call.has_undecoded_elements() {
                        message
                            .undecoded
                            .push("Unsupported call-control fields retain raw bytes".into());
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                DcchL3Body::Setup(setup) => {
                    let clir = setup.ies.iter().filter(|ie| matches!(ie, dimrs_l3::dcch::SetupIe::ClirSuppression | dimrs_l3::dcch::SetupIe::ClirInvocation)).count();
                    let capabilities = setup.ies.iter().filter(|ie| matches!(ie, dimrs_l3::dcch::SetupIe::Capabilities(_))).count();
                    let versions = setup.ies.iter().filter(|ie| matches!(ie, dimrs_l3::dcch::SetupIe::SsVersion(_))).count();
                    if setup.repeat_diagnostics().has_undecoded_elements || clir > 1 || capabilities > 1 || versions > 1 || (versions != 0 && !setup.ies.iter().any(|ie| matches!(ie, dimrs_l3::dcch::SetupIe::Facility { .. }))) || setup.ies.iter().filter(|ie| matches!(ie, dimrs_l3::dcch::SetupIe::UserUser(_))).count() > 1 || matches!(setup.ies.last(), Some(dimrs_l3::dcch::SetupIe::CodesetShift(_))) || setup.ies.iter().any(|ie| {
                        matches!(ie, dimrs_l3::dcch::SetupIe::Other { .. } | dimrs_l3::dcch::SetupIe::ShiftedElement(_))
                            || matches!(ie, dimrs_l3::dcch::SetupIe::Capabilities(value) if value.has_undecoded_elements())
                            || matches!(ie, dimrs_l3::dcch::SetupIe::SsVersion(value) if value.has_undecoded_elements())
                            || matches!(ie, dimrs_l3::dcch::SetupIe::UserUser(value) if value.has_undecoded_elements() || value.information().len() > dimrs_l3::call_control::user_user::MAX_CALL_INFORMATION_OCTETS)
                            || matches!(ie, dimrs_l3::dcch::SetupIe::Facility { octets } if dimrs_l3::supplementary::FacilityComponents::parse(octets).has_undecoded_elements())
                            || matches!(ie, dimrs_l3::dcch::SetupIe::CodesetShift(fields) if fields.has_undecoded_elements())
                            || ie.signal().is_some_and(|signal| !signal.is_defined())
                            || matches!(ie, dimrs_l3::dcch::SetupIe::CallingPartyBcd { metadata, .. }
                                | dimrs_l3::dcch::SetupIe::CalledPartyBcd { metadata, .. }
                                if metadata.has_undecoded_elements())
                            || matches!(ie, dimrs_l3::dcch::SetupIe::BearerCapability(capability)
                                if capability.has_undecoded_elements())
                    }) {
                        message.undecoded.push(
                            "Additional Setup information elements retain raw encodings".into(),
                        );
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                DcchL3Body::CmServiceReject { cause, trailing } => {
                    if !trailing.is_empty()
                        || !dimrs_l3::mobility::GsmRejectCause::from_wire(*cause).is_defined() {
                        message.undecoded.push("CM service reject cause or trailing bytes retain undecoded values".into());
                        DecodeStatus::Partial
                    } else { DecodeStatus::Decoded }
                }
                DcchL3Body::CmServiceAccept { trailing } => {
                    if trailing.is_empty() { DecodeStatus::Decoded } else {
                        message.undecoded.push("CM service accept trailing bytes retain undecoded values".into());
                        DecodeStatus::Partial
                    }
                }
                DcchL3Body::CpError { .. } => DecodeStatus::Decoded,
                DcchL3Body::GroupCallEndOfTransmission
                | DcchL3Body::PrivateCallEndOfTransmission
                | DcchL3Body::CpAck => {
                    if raw.len() > 2 {
                        message.undecoded.push("Trailing bytes retained".into());
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                DcchL3Body::Mobility(message_body) => {
                    if !message_body.has_undecoded_elements() {
                        DecodeStatus::Decoded
                    } else {
                        message
                            .undecoded
                            .push("MM cause or extension bytes retain undecoded values".into());
                        DecodeStatus::Partial
                    }
                }
                DcchL3Body::AuthenticationRequest(request) => {
                    if request.has_undecoded_elements() {
                        message
                            .undecoded
                            .push("Authentication key sequence or trailing bytes retain undecoded values".into());
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    }
                }
                _ => {
                    message.undecoded.push("Unsupported DCCH body retained in raw PDU".into());
                    DecodeStatus::Unknown
                }
            } as i32;
            let rr_optional_fields = match &parsed.body {
                DcchL3Body::RadioResource(resource) => Some(resource.optional_fields()),
                _ => None,
            };
            let gsm_reject_cause = match &parsed.body {
                DcchL3Body::CmServiceReject { cause, .. } => Some(dimrs_l3::mobility::GsmRejectCause::from_wire(*cause)),
                DcchL3Body::Mobility(body) => match body.body {
                    dimrs_l3::mobility::MobilityBody::Abort { cause } => Some(dimrs_l3::mobility::GsmRejectCause::from_wire(cause)),
                    _ => None,
                },
                _ => None,
            };
            let gsm_signals = match &parsed.body {
                DcchL3Body::CallControl(call) => call.ies.iter().filter_map(|ie| {
                    match ie {
                        dimrs_l3::call_control::CallControlIe::Signal { value } =>
                            Some(dimrs_l3::call_control::GsmSignal::from_wire(*value)),
                        _ => None,
                    }
                }).collect(),
                DcchL3Body::Setup(setup) => setup.ies.iter().filter_map(dimrs_l3::dcch::SetupIe::signal).collect(),
                _ => Vec::new(),
            };
            let supplementary_services = match &parsed.body {
                DcchL3Body::SupplementaryServices(ss) => ss.facility_components(),
                DcchL3Body::CallControl(call) => call.ies.iter().filter_map(|ie| match ie {
                    dimrs_l3::call_control::CallControlIe::Facility { octets } => Some(dimrs_l3::supplementary::FacilityComponents::parse(octets)),
                    _ => None,
                }).collect(),
                DcchL3Body::Setup(setup) => setup.ies.iter().filter_map(|ie| match ie {
                    dimrs_l3::dcch::SetupIe::Facility { octets } => Some(dimrs_l3::supplementary::FacilityComponents::parse(octets)),
                    _ => None,
                }).collect(),
                _ => Vec::new(),
            };
            let repeat_fields = match &parsed.body {
                DcchL3Body::Setup(setup) => Some(setup.repeat_diagnostics()),
                DcchL3Body::CallControl(call) => call.repeat_diagnostics(),
                _ => None,
            }.filter(|diagnostics| !diagnostics.associations.is_empty() || diagnostics.has_undecoded_elements);
            structured(&DcchDetails {
                repeat_fields,
                supplementary_services,
                ss_sequence_bit: (parsed.pd == dimrs_l3::ProtocolDiscriminator::SupplementaryServices).then(|| raw[1] & MESSAGE_SEQUENCE_BIT != 0),
                gsm_signals,
                gsm_reject_cause,
                rr_sequence_bit: (parsed.pd == dimrs_l3::ProtocolDiscriminator::RadioResource)
                    .then(|| raw[1] & MESSAGE_SEQUENCE_BIT != 0),
                message: &parsed, rr_optional_fields,
            })
        })
    };
    match decoded {
        Ok(value) => message.decoded = value,
        Err(error) => {
            message.decode_status = DecodeStatus::Malformed as i32;
            message.parse_error = error.to_string();
            identity = None;
        }
    }
    Decoded { message, identity }
}
fn rach_individual(message: &mut L3Message, individual_id: u32) -> (IdentityKind, String) {
    let id = format!("{individual_id:06X}");
    message.session_id = format!("rach-individual:{id}");
    (IdentityKind::Individual, id)
}
fn mobile_identity(identity: &DcchMobileIdentity) -> Option<(IdentityKind, String)> {
    identity
        .registration_identity()
        .ok()
        .map(|identity| super::ledger::identity_key(&identity))
}
#[derive(Serialize)]
struct DcchDetails<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    repeat_fields: Option<dimrs_l3::call_control::RepeatDiagnostics>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ss_sequence_bit: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    supplementary_services: Vec<dimrs_l3::supplementary::FacilityComponents>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    gsm_signals: Vec<dimrs_l3::call_control::GsmSignal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gsm_reject_cause: Option<dimrs_l3::mobility::GsmRejectCause>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rr_sequence_bit: Option<bool>,
    #[serde(flatten)]
    message: &'a DcchL3Message,
    #[serde(skip_serializing_if = "Option::is_none")]
    rr_optional_fields: Option<dimrs_l3::optional_ie::RrOptionalFields>,
}

fn structured<T: Serialize>(value: &T) -> Option<prost_types::Struct> {
    match serde_json::to_value(value).ok()? {
        serde_json::Value::Object(map) => Some(prost_types::Struct {
            fields: map.into_iter().map(|(k, v)| (k, proto_value(v))).collect(),
        }),
        _ => None,
    }
}
fn reconnect_status(
    standard_network_code: bool,
    trailing: &[u8],
    undecoded: &mut Vec<String>,
) -> DecodeStatus {
    if !standard_network_code {
        undecoded
            .push("Nonstandard location-area network code retained without interpretation".into());
    }
    if trailing.iter().any(|value| *value != 0) {
        undecoded.push("Nonzero trailing reconnect byte retained without interpretation".into());
    }
    if undecoded.is_empty() {
        DecodeStatus::Decoded
    } else {
        DecodeStatus::Partial
    }
}

fn proto_value(value: serde_json::Value) -> prost_types::Value {
    use prost_types::value::Kind;
    let kind = match value {
        serde_json::Value::Null => Kind::NullValue(0),
        serde_json::Value::Bool(b) => Kind::BoolValue(b),
        serde_json::Value::Number(n) => Kind::NumberValue(n.as_f64().unwrap_or_default()),
        serde_json::Value::String(s) => Kind::StringValue(s),
        serde_json::Value::Array(a) => Kind::ListValue(prost_types::ListValue {
            values: a.into_iter().map(proto_value).collect(),
        }),
        serde_json::Value::Object(o) => Kind::StructValue(prost_types::Struct {
            fields: o
                .into_iter()
                .map(|(k, v)| (k, proto_value(v)))
                .collect::<BTreeMap<_, _>>(),
        }),
    };
    prost_types::Value { kind: Some(kind) }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn message(raw: &[u8]) -> L3Message {
        L3Message {
            raw_pdu: raw.to_vec(),
            channel: "DCCH".into(),
            ..Default::default()
        }
    }
    #[test]
    fn dispatch_eot_decodes_without_discarding_unknown_extensions() {
        let mut input = message(&[7, 0x15]);
        input.channel = "ACCH".into();
        let decoded = decode(input).message;
        assert_eq!(decoded.name, "Group Call End of Transmission");
        assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(decoded.raw_pdu, [7, 0x15]);
        for raw in [[7, 0x55], [7, 0x95]] {
            let mut input = message(&raw);
            input.channel = "ACCH".into();
            assert_eq!(
                decode(input).message.decode_status,
                DecodeStatus::Unknown as i32
            );
        }
        let mut input = message(&[7, 0x15, 0xaa]);
        input.channel = "ACCH".into();
        let decoded = decode(input).message;
        assert_eq!(decoded.decode_status, DecodeStatus::Unknown as i32);
        assert_eq!(decoded.raw_pdu, [7, 0x15, 0xaa]);
    }

    #[test]
    fn uplink_tcch_uses_direction_and_channel_without_treating_access_references_as_identities() {
        for (raw, name, expected) in [
            (
                vec![7, 0x20, 0x12, 0x34, 0x56],
                "Private Call Update Request",
                Some((IdentityKind::Individual, "123456".into())),
            ),
            (vec![6, 0x29, 0x12, 0x34, 0x56], "Assignment Access", None),
            (vec![6, 0x2A, 0x12, 0x34, 0x56], "Handover Access", None),
        ] {
            for tail in [vec![], vec![0; 6], vec![0x17, 5, 0xF4, 1, 2, 3, 4]] {
                let mut bytes = raw.clone();
                bytes.extend(&tail);
                let mut input = message(&bytes);
                input.channel = "TCCH".into();
                input.direction = super::super::proto::Direction::Uplink as i32;
                let result = decode(input);
                assert_eq!(result.message.raw_pdu, bytes);
                assert_eq!(result.message.name, name);
                assert_eq!(
                    result.message.decode_status,
                    if tail.is_empty() {
                        DecodeStatus::Decoded
                    } else {
                        DecodeStatus::Partial
                    } as i32
                );
                assert_eq!(result.identity, expected);
            }
        }
        for direction in [
            super::super::proto::Direction::Unspecified,
            super::super::proto::Direction::Downlink,
        ] {
            let mut input = message(&[7, 0x20, 0x12, 0x34, 0x56]);
            input.channel = "TCCH".into();
            input.direction = direction as i32;
            let result = decode(input);
            assert_eq!(result.message.decode_status, DecodeStatus::Unknown as i32);
            assert!(result.identity.is_none());
        }
        for (raw, status) in [
            (vec![7, 0x20, 1, 2], DecodeStatus::Malformed),
            (vec![7, 0xA0, 1, 2, 3], DecodeStatus::Unknown),
            (vec![7, 0x16, 1, 2, 3], DecodeStatus::Unknown),
        ] {
            let mut input = message(&raw);
            input.channel = "TCCH".into();
            input.direction = super::super::proto::Direction::Uplink as i32;
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
        }
    }

    #[test]
    fn identity_response_diagnostics_keep_the_framed_identity_and_opaque_extensions_separate() {
        use prost_types::value::Kind;
        for tail in [vec![], vec![0x17, 5, 0xF4, 0x12, 0x34, 0x56, 0x78]] {
            let mut raw = vec![0xA5, 0x59, 5, 0xF4, 0x70, 0, 0, 1];
            raw.extend(&tail);
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.name, "Identity Response");
            assert_eq!(
                result.message.decode_status,
                if tail.is_empty() {
                    DecodeStatus::Decoded
                } else {
                    DecodeStatus::Partial
                } as i32
            );
            assert_eq!(
                result.identity,
                Some((IdentityKind::Tmsi, "70000001".into()))
            );
            let fields = result.message.decoded.unwrap().fields;
            assert_eq!(fields["kind"].kind, Some(Kind::StringValue("tmsi".into())));
            assert_eq!(
                fields["value"].kind,
                Some(Kind::NumberValue(1_879_048_193.0))
            );
            assert_eq!(
                fields["header_upper_nibble"].kind,
                Some(Kind::NumberValue(10.0))
            );
            assert_eq!(
                fields["message_type_octet"].kind,
                Some(Kind::NumberValue(89.0))
            );
            assert!(fields.contains_key("trailing"));
            assert_eq!(wire::identity_response(&raw).is_ok(), tail.is_empty());
        }
        for raw in [vec![5, 0x19], vec![5, 0x19, 5, 0xF4, 1]] {
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Malformed as i32
            );
        }
        for kind in [0x99, 0xD9] {
            assert_eq!(
                decode(message(&[5, kind, 5, 0xF4, 0x70, 0, 0, 1]))
                    .message
                    .decode_status,
                DecodeStatus::Unknown as i32
            );
        }
    }

    #[test]
    fn registration_control_diagnostics_preserve_headers_extensions_and_identity_request_meaning() {
        use prost_types::value::Kind;
        for prefix in [
            vec![0xA5, 0x58, 1],
            vec![5, 0x04, 3],
            vec![5, 0x33, 3],
            vec![5, 0xC3, 3],
            vec![5, 0x32],
            vec![5, 0xC2],
            vec![5, 0x1B],
            vec![5, 0x74],
        ] {
            for tail in [vec![], vec![0x17, 5, 0xF4, 0x12, 0x34, 0x56, 0x78]] {
                let mut raw = prefix.clone();
                raw.extend(&tail);
                let result = decode(message(&raw));
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(
                    result.message.decode_status,
                    if tail.is_empty() {
                        DecodeStatus::Decoded
                    } else {
                        DecodeStatus::Partial
                    } as i32
                );
                assert!(result.identity.is_none());
                let fields = result.message.decoded.unwrap().fields;
                assert_eq!(
                    fields["header_upper_nibble"].kind,
                    Some(Kind::NumberValue(f64::from(raw[0] >> 4)))
                );
                assert_eq!(
                    fields["message_type_octet"].kind,
                    Some(Kind::NumberValue(f64::from(raw[1])))
                );
                assert!(fields.contains_key("unparsed_extensions"));
                if raw[1] & !0x40 == 0x18 {
                    assert_eq!(
                        fields["requested_identity_type"].kind,
                        Some(Kind::StringValue("imsi".into()))
                    );
                }
                assert_eq!(RegistrationControl::parse(&raw).is_ok(), tail.is_empty());
                assert_eq!(
                    wire::RegistrationControlPdu::parse(&raw)
                        .unwrap()
                        .encode()
                        .unwrap(),
                    raw
                );
            }
        }
        for raw in [vec![5, 0x18], vec![5, 0x33], vec![5, 0x02]] {
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Malformed as i32
            );
        }
    }

    #[test]
    fn detach_diagnostics_keep_unknown_bytes_without_replacing_the_mandatory_identity() {
        for (classmark, tail, status) in [
            (3, vec![], DecodeStatus::Decoded),
            (0x23, vec![], DecodeStatus::Partial),
            (
                3,
                vec![0x17, 5, 0xF4, 0x12, 0x34, 0x56, 0x78],
                DecodeStatus::Partial,
            ),
        ] {
            let mut raw = vec![5, 0x41, classmark, 5, 0xF4, 0x70, 0, 0, 1];
            raw.extend(&tail);
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert_eq!(
                result.identity,
                Some((IdentityKind::Tmsi, "70000001".into()))
            );
            assert!(
                result
                    .message
                    .decoded
                    .unwrap()
                    .fields
                    .contains_key("trailing")
            );
            assert_eq!(
                wire::ImsiDetachIndication::parse(&raw).is_ok(),
                tail.is_empty()
            );
        }
    }

    #[test]
    fn cm_service_responses_retain_extensions_and_gsm_cause_metadata_without_identity_inference() {
        use prost_types::value::Kind;
        for (kind, name) in [(0x22, "CM Service Reject"), (0x29, "Abort")] {
            for cause in 0..=u8::MAX {
                for tail in [vec![], vec![0x17, 5, 0xF4, 1, 2, 3, 4]] {
                    let mut raw = vec![5, kind, cause];
                    raw.extend(&tail);
                    let result = decode(message(&raw));
                    assert_eq!(result.message.raw_pdu, raw);
                    assert_eq!(result.message.name, name);
                    assert!(result.identity.is_none());
                    let defined = matches!(cause, 2..=6 | 11..=13 | 17 | 22 | 32..=34 | 38 | 48..=63 | 95..=101 | 111);
                    assert_eq!(
                        result.message.decode_status,
                        if defined && tail.is_empty() {
                            DecodeStatus::Decoded
                        } else {
                            DecodeStatus::Partial
                        } as i32
                    );
                    let fields = result.message.decoded.unwrap().fields;
                    let Some(Kind::StructValue(cause_fields)) = &fields["gsm_reject_cause"].kind
                    else {
                        panic!("cause")
                    };
                    assert_eq!(
                        cause_fields.fields["code"].kind,
                        Some(Kind::NumberValue(f64::from(cause)))
                    );
                    assert_eq!(
                        matches!(
                            cause_fields.fields["meaning"].kind,
                            Some(Kind::StringValue(_))
                        ),
                        defined
                    );
                    assert!(fields.contains_key("trailing"));
                    assert!(!fields.contains_key("mobile_identity"));
                }
            }
        }
        for (raw, status) in [
            (vec![5, 0x21], DecodeStatus::Decoded),
            (
                vec![5, 0x61, 0x17, 5, 0xF4, 1, 2, 3, 4],
                DecodeStatus::Partial,
            ),
            (vec![5, 0x22], DecodeStatus::Malformed),
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
        }
        for raw in [vec![6, 0x2F, 3], vec![5, 0xA2, 3]] {
            let result = decode(message(&raw));
            assert!(
                !result
                    .message
                    .decoded
                    .unwrap()
                    .fields
                    .contains_key("gsm_reject_cause")
            );
        }
    }

    #[test]
    fn authentication_details_preserve_ignored_spares_and_keep_reserved_keys_or_extensions_partial()
    {
        use prost_types::value::Kind;
        for key in 0..=u8::MAX {
            for tail in [vec![], vec![0x17, 5, 0xF4, 1, 2, 3, 4]] {
                let mut raw = vec![5, 0x12, key];
                raw.extend([0xA5; 16]);
                raw.extend(&tail);
                let result = decode(message(&raw));
                assert_eq!(result.message.raw_pdu, raw);
                assert!(result.identity.is_none());
                assert_eq!(
                    result.message.decode_status,
                    if key & 7 == 7 || !tail.is_empty() {
                        DecodeStatus::Partial
                    } else {
                        DecodeStatus::Decoded
                    } as i32
                );
                let fields = result.message.decoded.unwrap().fields;
                assert_eq!(
                    fields["cksn"].kind,
                    Some(Kind::NumberValue(f64::from(key & 7)))
                );
                assert_eq!(
                    fields["spare_bits"].kind,
                    Some(Kind::NumberValue(f64::from(key >> 3)))
                );
                assert!(fields.contains_key("trailing"));
                assert!(!fields.contains_key("mobile_identity"));
            }
        }
    }

    #[test]
    fn rr_status_keeps_undefined_option_bytes_opaque_without_identity_or_clock_inference() {
        use prost_types::value::Kind;
        let option = [
            0x17, 5, 0xF4, 0x12, 0x34, 0x56, 0x78, 0x6D, 0xA1, 0x1C, 0x31, 5,
        ];
        for cause in 0..=u8::MAX {
            for message_type in [0x12, 0x52] {
                let mut raw = vec![0xA6, message_type, cause];
                raw.extend(option);
                let result = decode(message(&raw));
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(result.message.name, "RR Status");
                assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
                assert!(result.identity.is_none());
                let fields = result.message.decoded.unwrap().fields;
                assert_eq!(
                    fields["cause"].kind,
                    Some(Kind::NumberValue(f64::from(cause)))
                );
                assert!(matches!(fields["option"].kind, Some(Kind::StringValue(_))));
                assert!(!fields.contains_key("rr_optional_fields"));
                assert!(!fields.contains_key("local_time"));
                assert!(!fields.contains_key("mobile_identity"));
            }
        }
        for raw in [vec![6, 0x12], vec![6, 0x52]] {
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Malformed as i32
            );
        }
        for raw in [vec![6, 0x92, 0], vec![6, 0xD2, 0]] {
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Unknown as i32
            );
        }
    }

    #[test]
    fn rr_headers_preserve_ignored_sequence_bits_without_aliasing_reserved_bit_eight() {
        use prost_types::value::Kind;
        for (raw, status, ns) in [
            (vec![6, 0x14], DecodeStatus::Decoded, false),
            (vec![6, 0x54], DecodeStatus::Decoded, true),
            (vec![6, 0x6F, 0], DecodeStatus::Partial, true),
            (
                vec![6, 0xAE, 0x81, 0x59, 0x31],
                DecodeStatus::Unknown,
                false,
            ),
            (vec![6, 0xEF, 0], DecodeStatus::Unknown, true),
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
            assert_eq!(
                result.message.decoded.unwrap().fields["rr_sequence_bit"].kind,
                Some(Kind::BoolValue(ns))
            );
        }
    }

    #[test]
    fn rr_optional_details_do_not_associate_a_mentioned_identity_with_the_sender() {
        use prost_types::value::Kind;
        for (tail, status) in [
            (
                vec![0x17, 5, 0xF4, 0x12, 0x34, 0x56, 0x78, 0x72, 9, 0x74, 0xA1],
                DecodeStatus::Decoded,
            ),
            (vec![0x74], DecodeStatus::Partial),
            (vec![0x71, 0], DecodeStatus::Partial),
            (
                vec![0x6F, 0, 0x6D, 0xA1, 0x1C, 0x31, 5],
                DecodeStatus::Partial,
            ),
        ] {
            let mut raw = vec![6, 0x14];
            raw.extend(tail);
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
            let fields = result.message.decoded.unwrap().fields;
            assert!(matches!(
                &fields["rr_optional_fields"].kind,
                Some(Kind::StructValue(_))
            ));
            assert!(fields.contains_key("message"));
        }
        for (header, option, status) in [
            (0x43, vec![], DecodeStatus::Decoded),
            (0xF3, vec![], DecodeStatus::Partial),
            (0x43, vec![0x72, 9], DecodeStatus::Partial),
        ] {
            let mut raw = vec![6, 0x2E, header, 0x14, 0x61];
            raw.extend(option);
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
            let fields = format!("{:?}", result.message.decoded.unwrap());
            assert!(fields.contains("channel_descriptor"));
            assert!(!fields.contains("rr_optional_fields"));
        }
        for cause in 0..=u8::MAX {
            let raw = [6, 0x2F, cause];
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
        }
    }

    #[test]
    fn tagged_rr_timing_and_status_preserve_raw_values_and_do_not_invent_cause_or_tail_meanings() {
        use prost_types::value::Kind;
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        for (tail, partial, kind) in [
            (
                vec![0x74, 0xA1, 0x75, 0xF1, 0x72, 9],
                false,
                "timing_alignment",
            ),
            (vec![0x74, 0xF0, 0x75, 0], true, "timing_alignment"),
            (vec![0x71, 0], true, "radio_resource_cause"),
            (
                vec![0x70, 0, 0x6D, 0xA1, 0x1C, 0x31, 5],
                true,
                "opaque_tail",
            ),
        ] {
            let mut raw = si1.encode().unwrap();
            raw.extend(tail);
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(
                result
                    .message
                    .undecoded
                    .iter()
                    .any(|value| value.contains("optional broadcast")
                        || value.contains("length is unresolved")),
                partial
            );
            let fields = result.message.decoded.unwrap().fields;
            let Some(Kind::ListValue(options)) = &fields["optional_ies"].kind else {
                panic!("optional fields")
            };
            let Some(Kind::StructValue(field)) = &options.values[0].kind else {
                panic!("field")
            };
            assert_eq!(
                field.fields["ie"].kind,
                Some(Kind::StringValue(kind.into()))
            );
            if !partial {
                assert_eq!(field.fields["value"].kind, Some(Kind::NumberValue(1.0)));
                assert_eq!(
                    field.fields["spare_bits"].kind,
                    Some(Kind::NumberValue(10.0))
                );
                let Some(Kind::StructValue(status)) = &options.values[1].kind else {
                    panic!("status")
                };
                assert_eq!(status.fields["status"].kind, Some(Kind::NumberValue(241.0)));
            }
            let BroadcastMessage::SystemInformation1(parsed) =
                BroadcastMessage::parse(&raw).unwrap()
            else {
                panic!("SI1")
            };
            assert_eq!(parsed.encode().unwrap(), raw);
        }
        for cause in 0..=u8::MAX {
            let raw = [6, 0x28, cause];
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
        }
    }

    #[test]
    fn neighbor_classes_report_only_defined_meanings_without_inventing_phone_identity() {
        use prost_types::value::Kind;
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        for (classes, partial) in [(0xE5, false), (0xE9, true), (0xED, true)] {
            let mut raw = si1.encode().unwrap();
            raw.extend([0x6B, 5, 0x23, 0x42, classes, 0x43, 0x14]);
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(
                result
                    .message
                    .undecoded
                    .iter()
                    .any(|value| value.contains("optional broadcast")),
                partial
            );
            let fields = result.message.decoded.unwrap().fields;
            let Some(Kind::ListValue(options)) = &fields["optional_ies"].kind else {
                panic!("optional fields")
            };
            let Some(Kind::StructValue(neighbors)) = &options.values[0].kind else {
                panic!("neighbors")
            };
            let Some(Kind::ListValue(cells)) = &neighbors.fields["cells"].kind else {
                panic!("cells")
            };
            let Some(Kind::StructValue(cell)) = &cells.values[0].kind else {
                panic!("cell")
            };
            assert_eq!(
                cell.fields["classes"].kind,
                Some(Kind::NumberValue(f64::from(classes)))
            );
            assert_eq!(cell.fields["carrier"].kind, Some(Kind::NumberValue(788.0)));
            let Some(Kind::StructValue(classification)) = &cell.fields["classification"].kind
            else {
                panic!("classification")
            };
            assert_eq!(
                classification.fields["reselection"].kind,
                Some(Kind::StringValue("class3".into()))
            );
            assert_eq!(
                classification.fields["handover"].kind,
                Some(Kind::StringValue("class2".into()))
            );
            assert_eq!(
                classification.fields["spare_bits"].kind,
                Some(Kind::NumberValue(1.0))
            );
            if !partial {
                assert_eq!(
                    classification.fields["reconnection"].kind,
                    Some(Kind::StringValue("possible".into()))
                );
            }
            let raw = [6, 0x1D, 0x23, 0x86, 5, 0x23, 0x42, classes, 0x43, 0x14];
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
            assert_eq!(
                result.message.decode_status,
                if partial {
                    DecodeStatus::Partial
                } else {
                    DecodeStatus::Decoded
                } as i32
            );
        }
    }

    #[test]
    fn mobility_parameter_details_separate_spare_nibbles_and_check_handover_count_confidence() {
        use prost_types::value::Kind;
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        for (header, partial) in [(0x53, false), (0x63, true)] {
            let mut raw = si1.encode().unwrap();
            raw.extend([0x62, header, 0x86, 0x63, 0x2A, 0x86, 0x67, 0x3B, 0x86]);
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert!(result.identity.is_none());
            assert_eq!(
                result
                    .message
                    .undecoded
                    .iter()
                    .any(|value| value.contains("optional broadcast")),
                partial
            );
            let fields = result.message.decoded.unwrap().fields;
            let Some(Kind::ListValue(list)) = &fields["optional_ies"].kind else {
                panic!("optional fields")
            };
            let Some(Kind::StructValue(reselection)) = &list.values[1].kind else {
                panic!("reselection")
            };
            let Some(Kind::StructValue(reconnection)) = &list.values[2].kind else {
                panic!("reconnection")
            };
            assert_eq!(
                reselection.fields["measurement_period"].kind,
                Some(Kind::NumberValue(2.0))
            );
            assert_eq!(
                reselection.fields["spare_bits"].kind,
                Some(Kind::NumberValue(10.0))
            );
            assert_eq!(
                reconnection.fields["cinr_low_db"].kind,
                Some(Kind::NumberValue(17.0))
            );
            assert_eq!(
                reconnection.fields["spare_bits"].kind,
                Some(Kind::NumberValue(11.0))
            );
            let BroadcastMessage::SystemInformation1(parsed) =
                BroadcastMessage::parse(&raw).unwrap()
            else {
                panic!("SI1")
            };
            assert_eq!(parsed.encode().unwrap(), raw);
            let raw = [6, 0x1D, header, 0x86, 2, 0, 0];
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(
                result.message.decode_status,
                if partial {
                    DecodeStatus::Partial
                } else {
                    DecodeStatus::Decoded
                } as i32
            );
        }
    }

    #[test]
    fn optional_ie_markers_and_ambiguous_reference_tails_do_not_invent_clock_fields() {
        use prost_types::value::Kind;
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        for (tail, count, last_kind, unresolved) in [
            (vec![0xC1, 0xA5, 0x72, 9], 3, "service_area_id", false),
            (
                vec![
                    0x72, 9, 0x6F, 0, 0x6D, 0xA1, 0x1C, 0x31, 5, 0x72, 8, 0, 0xFF,
                ],
                2,
                "opaque_tail",
                true,
            ),
        ] {
            let mut raw = si1.encode().unwrap();
            raw.extend(tail);
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert!(result.message.parse_error.is_empty());
            assert!(result.identity.is_none());
            assert_eq!(
                result
                    .message
                    .undecoded
                    .iter()
                    .any(|value| value.contains("length is unresolved")),
                unresolved
            );
            let fields = result.message.decoded.unwrap().fields;
            let Some(Kind::ListValue(list)) = &fields["optional_ies"].kind else {
                panic!("optional fields")
            };
            assert_eq!(list.values.len(), count);
            let Some(Kind::StructValue(last)) = &list.values.last().unwrap().kind else {
                panic!("optional field")
            };
            assert_eq!(
                last.fields["ie"].kind,
                Some(Kind::StringValue(last_kind.into()))
            );
            assert!(!format!("{list:?}").contains("local_time"));
            let BroadcastMessage::SystemInformation1(parsed) =
                BroadcastMessage::parse(&raw).unwrap()
            else {
                panic!("SI1")
            };
            assert_eq!(parsed.encode().unwrap(), raw);
        }
    }

    #[test]
    fn common_rr_identity_and_classmark_details_do_not_create_phone_associations() {
        use prost_types::value::Kind;
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        for (header, partial) in [(4, false), (0xFC, true)] {
            let mut raw = si1.encode().unwrap();
            raw.extend([
                0x11, 0x13, 0xF6, 0x10, 0, 50, 0, 48, 0x12, 1, 2, 3, 4, 5, 0x13, 0x13, 0xF6, 0x10,
                0, 50, 0x15, 0x28, 0, 1, 0x16, 0x12, 0x34, 0x56, 0x17, 2, header, 0x12, 0x18, 3,
                0x19, 4, 0, 5, 0xFF, 0xFF, 0x1F, 1, 3, 0x55, 1, 0x72, 9,
            ]);
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert!(result.message.parse_error.is_empty());
            assert!(result.identity.is_none());
            assert_eq!(
                result
                    .message
                    .undecoded
                    .iter()
                    .any(|value| value.contains("optional broadcast")),
                partial
            );
            let fields = result.message.decoded.unwrap().fields;
            let Some(Kind::ListValue(list)) = &fields["optional_ies"].kind else {
                panic!("optional fields")
            };
            assert_eq!(list.values.len(), 11);
            for (index, expected) in [
                (0, "cell_identity"),
                (1, "fleet_member_id"),
                (2, "location_area_id"),
                (3, "group_id"),
                (4, "individual_id"),
                (5, if partial { "opaque" } else { "mobile_identity" }),
                (6, "classmark1"),
                (7, "service_provider_id"),
                (8, "classmark2"),
            ] {
                let Some(Kind::StructValue(field)) = &list.values[index].kind else {
                    panic!("common field")
                };
                assert_eq!(
                    field.fields["ie"].kind,
                    Some(Kind::StringValue("common".into()))
                );
                assert_eq!(
                    field.fields["kind"].kind,
                    Some(Kind::StringValue(expected.into()))
                );
            }
            if !partial {
                let Some(Kind::StructValue(field)) = &list.values[5].kind else {
                    panic!("mobile field")
                };
                let Some(Kind::StructValue(identity)) = &field.fields["identity"].kind else {
                    panic!("mobile identity")
                };
                assert_eq!(
                    identity.fields["kind"].kind,
                    Some(Kind::StringValue("tmsi_encoded".into()))
                );
            }
            let BroadcastMessage::SystemInformation1(parsed) =
                BroadcastMessage::parse(&raw).unwrap()
            else {
                panic!("SI1")
            };
            assert_eq!(parsed.encode().unwrap(), raw);
        }
    }

    #[test]
    fn tagged_cell_parameters_appear_in_history_without_claiming_undefined_options_are_decoded() {
        use prost_types::value::Kind;
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        let mut raw = si1.encode().unwrap();
        raw.extend([
            0x61, 0xD3, 0xA4, 0x60, 0x70, 0x43, 0x14, 0x60, 0x7D, 0x12, 9, 0x40, 0x9C, 0x0C, 0, 1,
            1, 0x42, 0x72, 9,
        ]);
        let mut input = message(&raw);
        input.channel = "BCCH".into();
        let result = decode(input);
        assert_eq!(result.message.raw_pdu, raw);
        assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
        assert!(result.identity.is_none());
        assert!(
            result
                .message
                .undecoded
                .iter()
                .any(|value| value.contains("optional broadcast"))
        );
        let details = result.message.decoded.unwrap();
        let Some(Kind::ListValue(list)) = &details.fields["optional_ies"].kind else {
            panic!("optional IE list")
        };
        assert_eq!(list.values.len(), 3);
        let Some(Kind::StructValue(basic)) = &list.values[0].kind else {
            panic!("basic parameters")
        };
        let Some(Kind::StructValue(access)) = &list.values[1].kind else {
            panic!("access parameters")
        };
        assert_eq!(
            basic.fields["ie"].kind,
            Some(Kind::StringValue("cell_basic".into()))
        );
        assert_eq!(
            basic.fields["pcch_carrier"].kind,
            Some(Kind::NumberValue(788.0))
        );
        assert_eq!(
            basic.fields["option_octet"].kind,
            Some(Kind::NumberValue(211.0))
        );
        assert_eq!(
            access.fields["ie"].kind,
            Some(Kind::StringValue("cell_access".into()))
        );
        assert_eq!(
            access.fields["fixed_wait_time_ms"].kind,
            Some(Kind::NumberValue(390.0))
        );
        assert_eq!(
            access.fields["barred_access_classes"].kind,
            Some(Kind::NumberValue(3072.0))
        );
        let BroadcastMessage::SystemInformation1(parsed) = BroadcastMessage::parse(&raw).unwrap()
        else {
            panic!("SI1")
        };
        assert_eq!(parsed.encode().unwrap(), raw);
    }

    #[test]
    fn tagged_channel_fields_reach_message_details_without_hiding_unknown_channels() {
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        for (channel_type, identifier, partial) in [
            (0x43, 0x61, false),
            (0xF3, 0x61, true),
            (0x43, 0x0F, true),
            (0x43, 0xFF, true),
        ] {
            let mut raw = si1.encode().unwrap();
            raw.extend([
                0x50,
                0xA3,
                0x14,
                identifier,
                0x64,
                channel_type,
                0x14,
                identifier,
                0x65,
                3,
                channel_type,
                0x14,
                identifier,
                0x72,
                9,
            ]);
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert!(result.identity.is_none());
            assert_eq!(
                result
                    .message
                    .undecoded
                    .iter()
                    .any(|value| value.contains("optional broadcast")),
                partial
            );
            let details = format!(
                "{:?}",
                result.message.decoded.unwrap().fields["optional_ies"]
            );
            for field in [
                "channel_assignment",
                "time_alignment",
                "channel_description",
                "channel_description_list",
                "channel_identifier",
                "service_area_id",
            ] {
                assert!(details.contains(field));
            }
            let BroadcastMessage::SystemInformation1(parsed) =
                BroadcastMessage::parse(&raw).unwrap()
            else {
                panic!("SI1")
            };
            assert_eq!(parsed.encode().unwrap(), raw);
        }
    }

    #[test]
    fn broadcast_dispatch_options_decode_without_inventing_phone_identity_or_hiding_reserved_values()
     {
        let config = crate::BtsConfig::parse(
            include_str!("../../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut si1 = config.system_information_1().unwrap();
        si1.optional_ies.clear();
        for (index, modifier, cause, partial) in [
            (7, 1, 0x84, false),
            (0, 1, 0x84, true),
            (7, 2, 0x84, true),
            (7, 1, 0x87, true),
        ] {
            let mut raw = si1.encode().unwrap();
            raw.extend([
                0x54, index, 0x55, modifier, 0x57, 0x12, 0x34, 0x68, cause, 0x72, 9,
            ]);
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert!(result.identity.is_none());
            assert_eq!(
                result
                    .message
                    .undecoded
                    .iter()
                    .any(|value| value.contains("optional broadcast")),
                partial
            );
            let details = format!(
                "{:?}",
                result.message.decoded.unwrap().fields["optional_ies"]
            );
            for field in [
                "talkgroup_index",
                "group_call_modifier",
                "individual_id_fragment",
                "establishment_cause",
                "service_area_id",
            ] {
                assert!(details.contains(field));
            }
            if cause == 0x84 {
                assert!(details.contains("answer_to_paging2"));
            }
            let BroadcastMessage::SystemInformation1(parsed) =
                BroadcastMessage::parse(&raw).unwrap()
            else {
                panic!("SI1")
            };
            assert_eq!(parsed.encode().unwrap(), raw);
        }
    }

    #[test]
    fn broadcast_logs_mark_unknown_fields_partial_and_bad_lists_malformed() {
        let raw = vec![
            6, 0x18, 0, 0xF1, 0x10, 0, 1, 0, 2, 1, 3, 0, 0, 3, 2, 0, 4, 0,
        ];
        let mut input = message(&raw);
        input.channel = "BCCH".into();
        let decoded = decode(input.clone()).message;
        assert_eq!(decoded.decode_status, DecodeStatus::Partial as i32);
        assert_eq!(decoded.raw_pdu, raw);
        assert!(!decoded.undecoded.is_empty());
        input.raw_pdu[10] = 2;
        input.raw_pdu.remove(13);
        assert_eq!(
            decode(input).message.decode_status,
            DecodeStatus::Malformed as i32
        );
        for kind in [0x58, 0x98] {
            let mut input = message(&raw);
            input.channel = "BCCH".into();
            input.raw_pdu[1] = kind;
            assert_eq!(
                decode(input).message.decode_status,
                DecodeStatus::Unknown as i32
            );
        }
    }

    #[test]
    fn paging_two_logs_decode_short_tmsis_without_associating_unknown_identity_bytes() {
        let raw = [7, 3, 1, 5, 2, 4, 0x12];
        let decoded = decode(message(&raw));
        assert_eq!(decoded.message.name, "Page Response-2");
        assert_eq!(
            decoded.identity,
            Some((IdentityKind::Tmsi, "00000012".into()))
        );
        assert_eq!(decoded.message.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(decoded.message.raw_pdu, raw);
        for raw in [vec![7, 3, 1, 0x25, 2, 4, 0x12], vec![7, 3, 1, 5, 1, 0]] {
            let decoded = decode(message(&raw));
            assert_eq!(decoded.message.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(decoded.message.raw_pdu, raw);
        }
        assert_eq!(decode(message(&[7, 3, 1, 5, 2, 0x8C, 0x12])).identity, None);
        assert_eq!(
            decode(message(&[7, 0x43, 1, 5, 2, 4, 0x12]))
                .message
                .decode_status,
            DecodeStatus::Unknown as i32
        );
        for classmark in [0x25, 0x1D, 6] {
            let raw = [5, 0x24, 0x71, 1, classmark, 5, 0xF4, 0x70, 0, 0, 1];
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Partial as i32
            );
        }
        assert_eq!(
            decode(message(&[7, 3, 1, 5, 2, 4])).message.decode_status,
            DecodeStatus::Malformed as i32
        );
    }

    #[test]
    fn handover_command_logs_show_target_fields_but_do_not_claim_full_decode() {
        let raw = [
            6, 0x2B, 0x81, 0x59, 0x31, 0x12, 0x34, 0x56, 0xD3, 0xD9, 0x87, 0x8F, 0x43, 0x14,
        ];
        let decoded = decode(message(&raw)).message;
        assert_eq!(decoded.name, "Handover Command");
        assert_eq!(decoded.raw_pdu, raw);
        assert_eq!(decoded.decode_status, DecodeStatus::Partial as i32);
        let fields = format!("{:?}", decoded.decoded);
        assert!(fields.contains("channel_descriptor"));
        assert!(fields.contains("random_reference"));
        assert!(fields.contains("cell_basic"));
        for length in 2..raw.len() {
            let decoded = decode(message(&raw[..length])).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Malformed as i32);
            assert_eq!(decoded.raw_pdu, raw[..length]);
        }
    }

    #[test]
    fn radio_resource_logs_decode_signed_measurements_and_preserve_unknown_or_malformed_data() {
        for (raw, expected) in [
            (vec![6, 0x14], DecodeStatus::Decoded),
            (vec![6, 0x15, 3, 0x43, 0x14, 0xA0], DecodeStatus::Decoded),
            (
                vec![6, 0x15, 3, 0x43, 0x14, 0xA0, 0xAA],
                DecodeStatus::Partial,
            ),
            (vec![6, 0x15, 2, 0x43, 0x14], DecodeStatus::Malformed),
            (vec![6, 0x2A, 1, 2], DecodeStatus::Malformed),
            (vec![6, 0x54], DecodeStatus::Decoded),
            (vec![6, 0x94], DecodeStatus::Unknown),
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.raw_pdu, raw);
            assert_eq!(decoded.decode_status, expected as i32);
            if raw.len() >= 6 && raw[1] == 0x15 {
                assert_eq!(decoded.name, "Measurement Report");
                let fields = format!("{:?}", decoded.decoded);
                assert!(fields.contains("received_power_dbm"));
                assert!(fields.contains("-96"));
            }
        }
    }

    #[test]
    fn call_cause_diagnostics_decode_only_supported_coding_and_preserve_unknown_extensions() {
        for (raw, status, timer) in [
            (
                vec![3, 0x25, 5, 0xE2, 0xE6, b'3', b'0', b'8'],
                DecodeStatus::Decoded,
                true,
            ),
            (
                vec![3, 0x25, 3, 0xE2, 0xE1, 0x35],
                DecodeStatus::Decoded,
                false,
            ),
            (
                vec![3, 0x25, 5, 0x82, 0xE6, b'3', b'0', b'8'],
                DecodeStatus::Partial,
                false,
            ),
            (vec![3, 0x25, 2, 0xE2, 0x66], DecodeStatus::Partial, false),
            (
                vec![3, 0x25, 3, 0xE2, 0x90, 0xAA],
                DecodeStatus::Partial,
                false,
            ),
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.raw_pdu, raw);
            assert_eq!(decoded.decode_status, status as i32);
            assert_eq!(format!("{:?}", decoded.decoded).contains("T308"), timer);
        }
    }

    #[test]
    fn call_control_logs_include_transaction_and_cause_without_claiming_unknown_options() {
        let raw = [0xB3, 0x25, 2, 0x82, 0x95];
        let decoded = decode(message(&raw)).message;
        assert_eq!(decoded.name, "Disconnect");
        assert_eq!(decoded.transaction_id, Some(11));
        assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(decoded.raw_pdu, raw);
        assert!(decoded.decoded.is_some());
        let partial = decode(message(&[0x03, 0x08, 0x04, 2, 0x60, 0x02])).message;
        assert_eq!(partial.name, "Call Confirmed");
        assert_eq!(partial.decode_status, DecodeStatus::Partial as i32);
        assert!(!partial.undecoded.is_empty());
        let malformed = decode(message(&[0x03, 0x25, 1, 0x82])).message;
        assert_eq!(malformed.decode_status, DecodeStatus::Malformed as i32);
        for (message_type, expected) in [
            (1, "Alerting"),
            (2, "Call Proceeding"),
            (7, "Connect"),
            (8, "Call Confirmed"),
            (15, "Connect Acknowledge"),
            (0x2A, "Release Complete"),
            (0x2D, "Release"),
        ] {
            let decoded = decode(message(&[0x83, message_type])).message;
            assert_eq!(decoded.name, expected);
            assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
        }
    }

    #[test]
    fn typed_partial_unknown_and_malformed_results_always_keep_exact_bytes() {
        let partial = [
            0x05, 0x24, 0x04, 0x03, 0x05, 0x09, 0x80, 0x05, 0xf4, 0xAB, 0xCD, 0xEF, 0x10, 0x20,
            0x03, 0, 0x04, 0x40,
        ];
        let decoded = decode(message(&partial));
        assert_eq!(decoded.message.decode_status, DecodeStatus::Partial as i32);
        assert_eq!(
            decoded.identity,
            Some((IdentityKind::Tmsi, "ABCDEF10".into()))
        );
        assert_eq!(decoded.message.raw_pdu, partial);
        assert!(decoded.message.decoded.is_some());
        let decoded = decode(message(&[0x05, 0x21]));
        assert_eq!(decoded.message.decode_status, DecodeStatus::Decoded as i32);
        let decoded = decode(message(&[0x0f, 0xee, 1, 2]));
        assert_eq!(decoded.message.decode_status, DecodeStatus::Unknown as i32);
        assert_eq!(decoded.message.raw_pdu, [0x0f, 0xee, 1, 2]);
        for raw in [&[][..], &[0x05][..], &[0x05, 0x24, 4, 3][..]] {
            let decoded = decode(message(raw));
            assert_eq!(
                decoded.message.decode_status,
                DecodeStatus::Malformed as i32
            );
            assert_eq!(decoded.message.raw_pdu, raw);
            assert!(!decoded.message.parse_error.is_empty());
        }
    }
    #[test]
    fn dispatch_registration_is_typed_and_identity_is_available_for_session_association() {
        let raw = [
            0x05, 0x80, 0x05, 0x08, 0x39, 0x61, 0x10, 0x10, 0x32, 0x54, 0x76, 0x98, 0x64, 0xF5,
            0x52, 0x02, 0x4F, 0x40,
        ];
        let decoded = decode(message(&raw));
        assert_eq!(
            decoded.identity,
            Some((IdentityKind::Imsi, "316010123456789".into()))
        );
        assert_eq!(decoded.message.decode_status, DecodeStatus::Partial as i32);
        assert!(
            decoded
                .message
                .decoded
                .unwrap()
                .fields
                .contains_key("identity")
        );
        assert_eq!(decoded.message.raw_pdu, raw);
        assert_eq!(
            decode(message(&raw[..6])).message.decode_status,
            DecodeStatus::Malformed as i32
        );
        assert_eq!(
            decode(message(&[5, 0x18, 2])).message.decode_status,
            DecodeStatus::Decoded as i32
        );
        assert_eq!(
            decode(message(&[5, 0x1B])).message.decode_status,
            DecodeStatus::Decoded as i32
        );
    }

    #[test]
    fn location_update_decodes_flags_classmark_and_identity_without_losing_bytes() {
        let raw = [
            0x05, 0x08, 0x70, 0x13, 0xF6, 0x10, 0, 0, 0x05, 0x08, 0x39, 0x61, 0x10, 0x10, 0x32,
            0x54, 0x00, 0x10,
        ];
        let first = decode(message(&raw));
        assert_eq!(first.message.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(
            first.identity,
            Some((IdentityKind::Imsi, "316010123450001".into()))
        );
        let update = wire::LocationUpdateRequest::parse(&raw).unwrap();
        assert_eq!(update.update.ciphering_key_sequence, 7);
        assert_eq!(update.update.update_type, wire::LocationUpdateType::Normal);
        assert!(!update.update.follow_on_request);
        assert_eq!(update.classmark.max_tx_milliwatts, Some(500));
        let again = decode(first.message.clone());
        assert_eq!(first.message, again.message);
        assert_eq!(again.message.raw_pdu, raw);
    }

    #[test]
    fn group_call_request_uses_the_talker_identity_instead_of_the_talkgroup() {
        let raw = [7, 0x10, 0, 0, 1, 0, 0, 2, 0, 0, 0];
        let mut input = message(&raw);
        input.channel = "RACH".into();
        let result = decode(input);
        assert_eq!(result.message.name, "Group Call Request");
        assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(result.message.raw_pdu, raw);
        assert_eq!(
            result.identity,
            Some((IdentityKind::Individual, "000001".into()))
        );
        let fields = result.message.decoded.unwrap().fields;
        assert_eq!(
            fields["individual_id"].kind,
            Some(prost_types::value::Kind::NumberValue(1.0))
        );
        assert_eq!(
            fields["group_id"].kind,
            Some(prost_types::value::Kind::NumberValue(2.0))
        );
    }

    #[test]
    fn group_page_response_is_associated_with_the_responding_phone() {
        let raw = [7, 0x12, 0, 0, 1, 0, 0, 2, 0xA5, 0, 0];
        let mut input = message(&raw);
        input.channel = "RACH".into();
        let result = decode(input);
        assert_eq!(result.message.name, "Group Call Paging Response");
        assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(result.message.raw_pdu, raw);
        assert_eq!(
            result.identity,
            Some((IdentityKind::Individual, "000001".into()))
        );
        let fields = result.message.decoded.unwrap().fields;
        assert_eq!(
            fields["group_id"].kind,
            Some(prost_types::value::Kind::NumberValue(2.0))
        );
        assert_eq!(
            fields["modifier"].kind,
            Some(prost_types::value::Kind::NumberValue(165.0))
        );
    }

    #[test]
    fn detach_and_deregistration_requests_decode_their_identities() {
        let raw = [5, 1, 0, 5, 0xF4, 0x70, 0, 0, 1];
        let detached = decode(message(&raw));
        assert_eq!(detached.message.name, "IMSI Detach Indication");
        assert_eq!(detached.message.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(
            detached.identity,
            Some((IdentityKind::Tmsi, "70000001".into()))
        );
        let raw = [7, 0x0C, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        let mut input = message(&raw);
        input.channel = "RACH".into();
        let deregistration = decode(input);
        assert_eq!(deregistration.message.name, "De-activate Request");
        assert_eq!(
            deregistration.message.decode_status,
            DecodeStatus::Decoded as i32
        );
        assert_eq!(deregistration.message.raw_pdu, raw);
        assert_eq!(
            deregistration.identity,
            Some((IdentityKind::Individual, "000001".into()))
        );
        assert_eq!(deregistration.message.session_id, "rach-individual:000001");
        assert!(matches!(
            dimrs_l3::RachMessage::parse(&raw).unwrap(),
            dimrs_l3::RachMessage::DeregistrationRequest { individual_id: 1 }
        ));
        assert!(wire::ImsiDetachIndication::parse(&[5, 1, 0, 5, 0xF4]).is_err());
    }
    #[test]
    fn assignment_failure_retains_cause_and_marks_undefined_meanings_partial() {
        let raw = [6, 0x2F, 0x80];
        let decoded = decode(message(&raw)).message;
        assert_eq!(decoded.name, "Assignment Failure");
        assert_eq!(decoded.decode_status, DecodeStatus::Partial as i32);
        assert_eq!(decoded.raw_pdu, raw);
        assert_eq!(
            decoded.decoded.unwrap().fields["cause"].kind,
            Some(prost_types::value::Kind::NumberValue(128.0))
        );
        let extended = decode(message(&[6, 0x2F, 0x80, 0x66])).message;
        assert_eq!(extended.decode_status, DecodeStatus::Partial as i32);
        assert!(!extended.undecoded.is_empty());
        assert_eq!(
            decode(message(&[6, 0x2F])).message.decode_status,
            DecodeStatus::Malformed as i32
        );
    }
    #[test]
    fn renewal_request_and_replies_have_typed_fields() {
        let raw = [7, 8, 0x13, 0xF6, 0x10, 0, 63, 0, 0, 1, 0];
        let mut input = message(&raw);
        input.channel = "RACH".into();
        let result = decode(input);
        assert_eq!(result.message.name, "Registration Renewal Request");
        assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
        assert_eq!(
            result.identity,
            Some((IdentityKind::Individual, "000001".into()))
        );
        assert_eq!(result.message.session_id, "rach-individual:000001");
        assert_eq!(result.message.raw_pdu, raw);
        let dimrs_l3::RachMessage::RegistrationRenewal(request) =
            dimrs_l3::RachMessage::parse(&raw).unwrap()
        else {
            panic!("renewal expected");
        };
        for response in [
            dimrs_l3::renewal::RenewalResponse::Echo,
            dimrs_l3::renewal::RenewalResponse::Accept,
            dimrs_l3::renewal::RenewalResponse::Reject,
        ] {
            let mut input = message(&request.encode(response).unwrap());
            input.channel = "CCCH".into();
            let result = decode(input).message;
            assert_eq!(result.name, response.name());
            assert_eq!(result.decode_status, DecodeStatus::Decoded as i32);
        }
    }
    #[test]
    fn call_bearers_decode_as_speech_and_preserve_setup_roundtrip() {
        for raw in [
            vec![0x83, 0x08, 0x04, 0x01, 0x80],
            vec![0x83, 0x48, 0x04, 0x01, 0x80],
            vec![0x13, 0x45, 0x04, 0x01, 0x80, 0x5E, 0x03, 0x91, 0x01, 0x00],
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
            assert!(decoded.undecoded.is_empty());
            assert_eq!(decoded.raw_pdu, raw);
            let parsed = dimrs_l3::DcchL3Message::parse(&raw).unwrap();
            match parsed.body {
                DcchL3Body::CallControl(call) => {
                    let dimrs_l3::call_control::CallControlIe::BearerCapability(capability) =
                        &call.ies[0]
                    else {
                        panic!("bearer expected")
                    };
                    assert_eq!(
                        capability.transfer_capability,
                        dimrs_l3::bearer::TransferCapability::Speech
                    );
                }
                DcchL3Body::Setup(setup) => {
                    assert_eq!(setup.called(), Some("1000"));
                    let mut encoded = setup.encode(parsed.ti).unwrap();
                    encoded[1] |= 0x40;
                    assert_eq!(encoded, raw);
                }
                _ => panic!("call message expected"),
            }
        }
        for raw in [
            vec![0x83, 0x08, 0x04, 0x01, 0x00],
            vec![0x13, 0x05, 0x04, 0x02, 0x60, 0x02],
        ] {
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Partial as i32
            );
        }
        assert_eq!(
            decode(message(&[0x83, 0x08, 0x04, 0]))
                .message
                .decode_status,
            DecodeStatus::Malformed as i32
        );
    }
    #[test]
    fn channel_release_and_option_free_assignment_are_fully_decoded() {
        for raw in [&[0x06, 0x0D, 0][..], &[0x06, 0x2E, 0x83, 0x14, 0x19][..]] {
            let decoded = decode(message(raw)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
            assert_eq!(decoded.raw_pdu, raw);
            assert!(decoded.undecoded.is_empty());
        }
        for raw in [
            &[0x06, 0x0D, 0, 0x73, 1, 0xFF][..],
            &[0x06, 0x2E, 0x83, 0x14, 0x31, 0x66, 0x15][..],
        ] {
            let decoded = decode(message(raw)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(decoded.raw_pdu, raw);
        }
        let decoded = decode(message(&[0x06, 0x0D])).message;
        assert_eq!(decoded.decode_status, DecodeStatus::Malformed as i32);
    }
    #[test]
    fn supplementary_call_logs_distinguish_complete_partial_and_malformed_bodies() {
        for (raw, name) in [
            (vec![3, 0x35, 0x2C, b'5'], "Start DTMF"),
            (vec![0x83, 0x36, 0x2C, b'5'], "Start DTMF Acknowledge"),
            (vec![0x83, 0x37, 2, 0x82, 0x9D], "Start DTMF Reject"),
            (vec![3, 0x31], "Stop DTMF"),
            (vec![0x83, 0x32], "Stop DTMF Acknowledge"),
            (vec![3, 0x18], "Hold"),
            (vec![0x83, 0x19], "Hold Acknowledge"),
            (vec![0x83, 0x1A, 2, 0x82, 0x9D], "Hold Reject"),
            (vec![3, 0x1C], "Retrieve"),
            (vec![0x83, 0x1D], "Retrieve Acknowledge"),
            (vec![0x83, 0x1E, 2, 0x82, 0x9D], "Retrieve Reject"),
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.name, name);
            assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
            assert_eq!(decoded.raw_pdu, raw);
        }
        for raw in [
            vec![3, 0x31, 0x34, 0x40],
            vec![3, 0x35, 0x2C, b'X'],
            vec![3, 0x18, 0xA1],
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(decoded.raw_pdu, raw);
        }
        for raw in [vec![3, 0x35], vec![3, 0x35, 0x2C], vec![3, 0x1A]] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Malformed as i32);
            assert_eq!(decoded.raw_pdu, raw);
        }
    }
    #[test]
    fn call_diagnostics_logs_preserve_cause_state_and_partial_extensions() {
        for (raw, name) in [
            (vec![0x83, 0x03, 2, 0x82, 0x88], "Progress"),
            (vec![0x83, 0x3D, 2, 0x82, 0xE2, 0xCA], "Status"),
            (vec![0x83, 0x34], "Status Enquiry"),
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.name, name);
            assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
            assert_eq!(decoded.transaction_id, Some(8));
            assert!(decoded.decoded.is_some());
            assert_eq!(decoded.raw_pdu, raw);
        }
        for raw in [
            vec![3, 0x3D, 2, 0x82, 0xE2, 0xCA, 0x24, 1, 0x80],
            vec![3, 3, 2, 0x82, 0x08],
            vec![3, 0x34, 0xA1],
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(decoded.raw_pdu, raw);
            assert!(!decoded.undecoded.is_empty());
        }
        for raw in [vec![3, 0x3D, 2, 0x82, 0xE2], vec![3, 3, 1, 0x82]] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Malformed as i32);
            assert_eq!(decoded.raw_pdu, raw);
        }
    }
    #[test]
    fn sms_status_reports_retain_fields_and_classify_unknown_or_truncated_data() {
        let mut tpdu = vec![2, 7, 4, 0x81, 0x01, 0x20];
        tpdu.extend([0; 14]);
        tpdu.push(0);
        for (suffix, expected) in [
            (vec![], DecodeStatus::Decoded),
            (vec![8, 0xAA], DecodeStatus::Partial),
            (vec![1], DecodeStatus::Malformed),
        ] {
            let mut report = tpdu.clone();
            report.extend(suffix);
            let mut rp = vec![dimrs_l3::sms::RP_DATA_NETWORK, 1, 0, 0, report.len() as u8];
            rp.extend(report);
            let raw = dimrs_l3::sms::cp_data(dimrs_l3::sms::PD, &rp).unwrap();
            let decoded = decode(message(&raw));
            assert_eq!(decoded.message.decode_status, expected as i32);
            assert_eq!(decoded.message.raw_pdu, raw);
            if expected != DecodeStatus::Malformed {
                assert_eq!(decoded.message.name, "SMS Status Report");
                assert!(decoded.message.decoded.is_some());
            }
        }
    }

    #[test]
    fn sms_coding_metadata_decodes_waiting_text_but_never_guesses_compressed_text() {
        for (dcs, data, length, expected) in [
            (
                0xD8,
                vec![0xE8, 0x32, 0x9B, 0xFD, 0x06],
                5,
                DecodeStatus::Decoded,
            ),
            (0x20, vec![0xFF; 8], 8, DecodeStatus::Partial),
            (0x80, vec![0; 7], 8, DecodeStatus::Partial),
        ] {
            let mut tpdu = vec![4, 1, 0x81, 0xF1, 0, dcs];
            tpdu.extend([0; 7]);
            tpdu.push(length);
            tpdu.extend(data);
            let mut rp = vec![dimrs_l3::sms::RP_DATA_NETWORK, 1, 0, 0, tpdu.len() as u8];
            rp.extend(tpdu);
            let raw = dimrs_l3::sms::cp_data(dimrs_l3::sms::PD, &rp).unwrap();
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.raw_pdu, raw);
            assert_eq!(decoded.decode_status, expected as i32);
            let fields = format!("{:?}", decoded.decoded);
            assert!(fields.contains("compressed"));
            if dcs == 0xD8 {
                assert!(fields.contains("voicemail"));
                assert!(fields.contains("hello"));
            }
        }
    }

    #[test]
    fn sms_logs_expose_supported_headers_and_mark_unknown_or_ignored_elements_partial() {
        for (data, expected) in [
            (vec![5, 0, 3, 0x7A, 2, 1, b'X'], DecodeStatus::Decoded),
            (vec![5, 0, 3, 0x7A, 0, 1, b'X'], DecodeStatus::Partial),
            (vec![3, 0x70, 1, 0xFF, b'X'], DecodeStatus::Partial),
        ] {
            let mut tpdu = vec![0x44, 1, 0x81, 0xF1, 0x1F, 0xF7];
            tpdu.extend([0; 7]);
            tpdu.push(data.len() as u8);
            tpdu.extend(&data);
            let mut rp = vec![dimrs_l3::sms::RP_DATA_NETWORK, 1, 0, 0, tpdu.len() as u8];
            rp.extend(tpdu);
            let raw = dimrs_l3::sms::cp_data(dimrs_l3::sms::PD, &rp).unwrap();
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.decode_status, expected as i32);
            assert_eq!(decoded.raw_pdu, raw);
            assert!(decoded.decoded.is_some());
        }
    }
    #[test]
    fn mm_authentication_and_abort_logs_decode_fixed_bodies_without_accepting_us_aliases() {
        for (raw, name) in [
            (
                vec![5, 0x14, 0x12, 0x34, 0x56, 0x78],
                "Authentication Response",
            ),
            (vec![5, 0x11], "Authentication Reject"),
            (vec![5, 0x23], "CM Service Abort"),
            (vec![5, 0x29, 3], "Abort"),
        ] {
            let decoded = decode(message(&raw)).message;
            assert_eq!(decoded.name, name);
            assert_eq!(decoded.decode_status, DecodeStatus::Decoded as i32);
            assert_eq!(decoded.raw_pdu, raw);
            let mut extended = raw;
            extended.push(0xAA);
            let decoded = decode(message(&extended)).message;
            assert_eq!(decoded.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(decoded.raw_pdu, extended);
        }
        for raw in [
            vec![5, 0x94, 1, 2, 3, 4],
            vec![5, 0xA4],
            vec![5, 0x88],
            vec![5, 0x99],
        ] {
            let decoded = decode(message(&raw));
            assert_eq!(decoded.message.decode_status, DecodeStatus::Unknown as i32);
            assert!(decoded.identity.is_none());
            assert_eq!(decoded.message.raw_pdu, raw);
        }
        for raw in [vec![5, 0x14, 1, 2, 3], vec![5, 0x29]] {
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Malformed as i32
            );
        }
    }
    #[test]
    fn private_call_logs_identify_the_sender_without_projecting_fleet_ids() {
        for (kind, channel, expected) in [
            (
                0x18,
                "RACH",
                Some((IdentityKind::Individual, "123456".to_owned())),
            ),
            (
                0x1C,
                "RACH",
                Some((IdentityKind::Individual, "123456".to_owned())),
            ),
            (0x1B, "CCCH", None),
        ] {
            let raw = [7, kind, 0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF, 0x98, 0x76, 0];
            let mut input = message(&raw);
            input.channel = channel.into();
            let result = decode(input);
            assert_eq!(result.identity, expected);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
            assert!(result.message.decoded.is_some());
        }
    }
    #[test]
    fn abort_logs_use_uplink_individual_ids_and_keep_unknown_modifiers_partial() {
        for (raw, channel, expected_identity, expected_status, name) in [
            (
                vec![7, 0x23, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0],
                "RACH",
                true,
                DecodeStatus::Decoded,
                "Private Call Abort",
            ),
            (
                vec![7, 0x24, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0],
                "CCCH",
                false,
                DecodeStatus::Decoded,
                "Private Call Abort Echo",
            ),
            (
                vec![7, 0x30, 0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF, 1, 0, 0],
                "RACH",
                true,
                DecodeStatus::Decoded,
                "Group Call Abort",
            ),
            (
                vec![7, 0x30, 0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF, 0x80, 0, 0],
                "RACH",
                true,
                DecodeStatus::Partial,
                "Group Call Abort",
            ),
            (
                vec![7, 0x31, 0x12, 0x34, 0x56, 1, 0, 0, 0, 0, 0],
                "CCCH",
                false,
                DecodeStatus::Decoded,
                "Group Call Abort Echo",
            ),
            (
                vec![7, 0x31, 0x12, 0x34, 0x56, 0x80, 0, 0, 0, 0, 0],
                "CCCH",
                false,
                DecodeStatus::Partial,
                "Group Call Abort Echo",
            ),
        ] {
            let mut input = message(&raw);
            input.channel = channel.into();
            let result = decode(input);
            assert_eq!(result.message.name, name);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, expected_status as i32);
            assert_eq!(
                result.identity,
                expected_identity.then(|| (IdentityKind::Individual, "123456".into()))
            );
            assert_eq!(
                result.message.undecoded.is_empty(),
                expected_status == DecodeStatus::Decoded
            );
            let mut extended = raw;
            extended[10] = 0xAA;
            let mut input = message(&extended);
            input.channel = channel.into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, extended);
            assert_eq!(result.message.decode_status, DecodeStatus::Unknown as i32);
            assert!(result.identity.is_none());
        }
    }
    #[test]
    fn private_completion_logs_never_guess_causes_or_project_downlink_phone_identities() {
        for (kind, name) in [
            (0x21, "Private Call Complete-Originator"),
            (0x22, "Private Call Complete-Target"),
        ] {
            for tail in [[0; 5], [0x80, 0xAB, 0, 1, 0xFF]] {
                let mut raw = vec![7, kind, 0x12, 0x34, 0x56, 0x80];
                raw.extend(tail);
                let mut input = message(&raw);
                input.channel = "CCCH".into();
                let result = decode(input);
                assert_eq!(result.message.name, name);
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
                assert!(result.identity.is_none());
                assert_eq!(
                    result.message.undecoded.len(),
                    if tail == [0; 5] { 1 } else { 2 }
                );
                assert_eq!(
                    result.message.decoded.unwrap().fields["rr_cause"].kind,
                    Some(prost_types::value::Kind::NumberValue(128.0))
                );
            }
        }
    }
    #[test]
    fn private_proceeding_and_eot_logs_decode_only_defined_bodies_without_inventing_identities() {
        for (raw, channel, name, status) in [
            (
                vec![7, 0x19, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0],
                "CCCH",
                "Private Call Proceeding-Originator",
                DecodeStatus::Decoded,
            ),
            (
                vec![7, 0x1D, 0x12, 0x34, 0x56, 0xAA, 0, 0xBB, 0, 0xCC, 0xFF],
                "CCCH",
                "Private Call Proceeding-Target",
                DecodeStatus::Partial,
            ),
            (
                vec![7, 0x1F],
                "ACCH",
                "Private Call End of Transmission",
                DecodeStatus::Decoded,
            ),
        ] {
            let mut input = message(&raw);
            input.channel = channel.into();
            let result = decode(input);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.name, name);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
        }
        let raw = [7, 0x1F, 0xAA];
        let result = decode(message(&raw));
        assert_eq!(result.message.raw_pdu, raw);
        assert_eq!(result.message.decode_status, DecodeStatus::Unknown as i32);
    }
    #[test]
    fn reconnect_logs_do_not_associate_an_old_location_individual_id_with_a_current_phone() {
        for (kind, channel) in [
            (0x25, "RACH"),
            (0x26, "CCCH"),
            (0x27, "CCCH"),
            (0x2F, "CCCH"),
        ] {
            for (network, tail, status) in [
                ([0x13, 0xF6, 0xF1], 0, DecodeStatus::Decoded),
                ([0x13, 0xF6, 0xF1], 0xAA, DecodeStatus::Partial),
                ([0x13, 0xA6, 0xF1], 0, DecodeStatus::Partial),
            ] {
                let raw = [
                    7, kind, network[0], network[1], network[2], 0xAB, 0xCD, 0x12, 0x34, 0x56, tail,
                ];
                let mut input = message(&raw);
                input.channel = channel.into();
                let result = decode(input);
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(result.message.decode_status, status as i32);
                assert!(result.identity.is_none());
                assert!(result.message.decoded.is_some());
            }
        }
    }
    #[test]
    fn group_reconnect_logs_keep_reserved_indexes_partial_without_inventing_phone_or_group_ids() {
        for (kind, channel) in [
            (0x32, "RACH"),
            (0x33, "CCCH"),
            (0x34, "CCCH"),
            (0x35, "CCCH"),
        ] {
            for (network, last, status) in [
                (
                    [0x13, 0xF6, 0xF1],
                    if kind == 0x32 { 1 } else { 0 },
                    DecodeStatus::Decoded,
                ),
                (
                    [0x13, 0xF6, 0xF1],
                    if kind == 0x32 { 0 } else { 0xAA },
                    DecodeStatus::Partial,
                ),
                (
                    [0x13, 0xA6, 0xF1],
                    if kind == 0x32 { 1 } else { 0 },
                    DecodeStatus::Partial,
                ),
            ] {
                let raw = [
                    7, kind, network[0], network[1], network[2], 0xAB, 0xCD, 0x12, 0x34, 0x56, last,
                ];
                let mut input = message(&raw);
                input.channel = channel.into();
                let result = decode(input);
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(result.message.decode_status, status as i32);
                assert!(result.identity.is_none());
                assert!(result.message.name.starts_with("Group Call Reconnect"));
                let fields = result.message.decoded.unwrap().fields;
                assert!(!fields.contains_key("group_id"));
                if kind == 0x32 {
                    assert_eq!(
                        fields["talkgroup_index"].kind,
                        Some(prost_types::value::Kind::NumberValue(f64::from(last)))
                    );
                }
            }
        }
    }
    #[test]
    fn unsupported_call_control_types_remain_unknown_without_parsing_alias_bodies() {
        for raw in [
            vec![3, 0x85, 0xFF],
            vec![0x83, 0xC5, 0xFF],
            vec![3, 0x81],
            vec![3, 0xA5, 0xFF],
            vec![3, 0xFD, 0xFF],
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Unknown as i32);
            assert!(result.message.name.contains("unsupported extension"));
            assert!(result.message.parse_error.is_empty());
            assert!(result.identity.is_none());
        }
    }
    #[test]
    fn message_type_metadata_preserves_extension_bits_and_removes_only_sequence_bits() {
        for value in 0..=u8::MAX {
            assert_eq!(message_type(&[5, value]), Some(u32::from(value & 0xBF)));
        }
        assert_eq!(message_type(&[]), None);
        assert_eq!(message_type(&[5]), None);
        let request = wire::DispatchRequest {
            us_format: true,
            classmark1: 0x23,
            classmark: wire::MobileClassmark::from_octet(0x23),
            identity: wire::MobileIdentity::Imsi("316010123450001".into()),
            options: Vec::new(),
        };
        for sequence in [false, true] {
            let raw = request.encode(sequence).unwrap();
            let result = decode(message(&raw)).message;
            assert_eq!(result.message_type, Some(0x80));
            assert_eq!(result.raw_pdu, raw);
            assert_eq!(result.name, "Dispatch Registration Request");
        }
        let accept = wire::DispatchAccept {
            us_format: true,
            network: dimrs_l3::ie::NetworkCode::from_digits(316, 1, 2).unwrap(),
            location_area: 50,
            groups: vec![1],
            individual_id: Some(1),
            trailing: Vec::new(),
        }
        .encode()
        .unwrap();
        let result = decode(message(&accept)).message;
        assert_eq!(result.message_type, Some(0x81));
        assert_eq!(result.name, "Dispatch Registration Accept");
        let result = decode(message(&[3, 0xC5, 0xFF])).message;
        assert_eq!(result.message_type, Some(0x85));
        assert_eq!(result.decode_status, DecodeStatus::Unknown as i32);
    }
    #[test]
    fn registration_details_decode_group_lists_but_keep_vendor_options_and_malformed_lists_partial()
    {
        for (tail, expected, overrides) in [
            (
                vec![0x61, 5, 1, 100, 0x28, 0, 0x27],
                DecodeStatus::Decoded,
                true,
            ),
            (
                vec![
                    0x53, 2, 0xAC, 1, 0x54, 1, 0x80, 0x61, 10, 1, 100, 0x28, 0, 0x27, 2, 255, 0x28,
                    0, 1,
                ],
                DecodeStatus::Partial,
                true,
            ),
            (
                vec![0x61, 5, 3, 100, 0x28, 0, 0x27],
                DecodeStatus::Partial,
                true,
            ),
            (
                vec![0x61, 5, 1, 0, 0x28, 0, 0x27],
                DecodeStatus::Partial,
                true,
            ),
            (vec![0x61, 1, 0], DecodeStatus::Partial, false),
        ] {
            let accept = wire::DispatchAccept {
                us_format: true,
                network: dimrs_l3::ie::NetworkCode::from_digits(318, 95, 2).unwrap(),
                location_area: 5,
                groups: vec![0x280027, 0x280001],
                individual_id: Some(0x123456),
                trailing: tail,
            };
            let raw = accept.encode().unwrap();
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, expected as i32);
            assert!(result.message.parse_error.is_empty());
            assert!(result.identity.is_none());
            let fields = result.message.decoded.unwrap().fields;
            assert!(fields.contains_key("optional_elements"));
            assert_eq!(
                fields["group_id_list_overrides_legacy"].kind,
                Some(prost_types::value::Kind::BoolValue(overrides))
            );
        }
    }
    #[test]
    fn registration_common_options_expose_downlink_identities_without_associating_them_with_phones()
    {
        for (tail, expected) in [
            (
                vec![
                    0x11, 0x13, 0xF6, 0xF1, 0, 5, 0, 48, 0x16, 0x12, 0x34, 0x56, 0x17, 8, 0x1A,
                    0x32, 0x54, 0x76, 0x98, 0x10, 0x32, 0x54, 0x19, 4, 0, 5, 0x12, 0x34,
                ],
                DecodeStatus::Decoded,
            ),
            (vec![0x53, 1, 0xAA, 0x18, 0x23], DecodeStatus::Partial),
            (vec![0x19, 1, 0], DecodeStatus::Partial),
        ] {
            let accept = wire::DispatchAccept {
                us_format: false,
                network: dimrs_l3::ie::NetworkCode::from_digits(316, 1, 1).unwrap(),
                location_area: 5,
                groups: Vec::new(),
                individual_id: None,
                trailing: tail,
            };
            let raw = accept.encode().unwrap();
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, expected as i32);
            assert!(result.identity.is_none());
            assert!(result.message.parse_error.is_empty());
            let fields = result.message.decoded.unwrap().fields;
            assert!(fields.contains_key("optional_elements"));
            if expected == DecodeStatus::Decoded {
                let details = format!("{:?}", fields["optional_elements"]);
                for key in [
                    "cell_identity",
                    "individual_id",
                    "123456789012345",
                    "provider_codes",
                ] {
                    assert!(details.contains(key));
                }
            }
        }
    }
    #[test]
    fn short_tmsi_service_identity_decodes_but_invalid_header_never_associates_a_phone() {
        for (identity, expected) in [
            (
                vec![4, 0x12, 0x34],
                Some((IdentityKind::Tmsi, "00001234".into())),
            ),
            (vec![0xFC, 1, 2, 3, 4], None),
            (vec![0xFD, 1, 2, 3], None),
        ] {
            let mut raw = vec![5, 0x24, 1, 1, 3, identity.len() as u8];
            raw.extend(&identity);
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(
                result.message.decode_status,
                if expected.is_some() {
                    DecodeStatus::Decoded
                } else {
                    DecodeStatus::Partial
                } as i32
            );
            assert_eq!(result.identity, expected);
            assert!(result.message.parse_error.is_empty());
        }
    }
    #[test]
    fn individual_spare_headers_keep_sender_identity_and_decode_optional_accept_fields() {
        for spare in 0..=0x0F {
            let header = spare << 4 | 5;
            for mut raw in [
                vec![5, 0x30, 5],
                vec![5, 0x19],
                vec![5, 0x24, 0x71, 1, 5],
                vec![7, 3, 1, 5],
            ] {
                raw.extend([4, header, 0x12, 0x34, 0x56]);
                let result = decode(message(&raw));
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
                assert_eq!(
                    result.identity,
                    Some((IdentityKind::Individual, "123456".into()))
                );
            }
            let mut raw = vec![
                5, 0x31, 0x13, 0xF6, 0x10, 0, 50, 0x17, 4, header, 0x12, 0x34, 0x56,
            ];
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
            assert!(result.identity.is_none());
            raw[9] |= 8;
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert!(result.identity.is_none());
        }
    }
    #[test]
    fn mm_short_tmsi_sender_identity_matches_canonical_tmsi_without_associating_accepts() {
        for raw in [
            vec![5, 0x30, 5, 2, 4, 0x12],
            vec![5, 0x80, 5, 3, 0xF4, 0, 0x12],
            vec![5, 0x19, 4, 4, 0, 0, 0x12],
            vec![5, 0x19, 2, 0xA4, 0x12],
            vec![5, 0x24, 0x71, 1, 5, 2, 0xA4, 0x12],
            vec![7, 3, 1, 5, 2, 0xA4, 0x12],
            vec![5, 8, 0, 0x13, 0xF6, 0x10, 0, 50, 5, 2, 4, 0x12],
            vec![5, 1, 5, 2, 4, 0x12],
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
            assert_eq!(
                result.identity,
                Some((IdentityKind::Tmsi, "00000012".into()))
            );
        }
        for raw in [
            vec![5, 2, 0x13, 0xF6, 0x10, 0, 50, 0x17, 2, 4, 0x12],
            vec![5, 0x31, 0x13, 0xF6, 0x10, 0, 50, 0x17, 2, 4, 0x12],
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
            assert!(result.identity.is_none());
        }
    }
    #[test]
    fn registration_required_history_distinguishes_standard_headers_from_extensions() {
        for kind in [0x34, 0x74] {
            let raw = [5, kind];
            let result = decode(message(&raw));
            assert_eq!(result.message.name, "Registration Required");
            assert_eq!(result.message.decode_status, DecodeStatus::Decoded as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.message_type, Some(0x34));
            assert!(result.identity.is_none());
            assert_eq!(
                result.message.decoded.unwrap().fields["message"].kind,
                Some(prost_types::value::Kind::StringValue("required".into()))
            );
            assert_eq!(
                decode(message(&[5, kind, 0])).message.decode_status,
                DecodeStatus::Partial as i32
            );
        }
        for kind in [0x84, 0xB4, 0xF4] {
            assert_eq!(
                decode(message(&[5, kind])).message.decode_status,
                DecodeStatus::Unknown as i32
            );
        }
    }
    #[test]
    fn identity_request_details_name_only_standard_selector_codes() {
        for (code, name) in [
            (1, Some("imsi")),
            (2, Some("imei")),
            (4, Some("tmsi")),
            (5, None),
            (0xFF, None),
        ] {
            let raw = [5, 0x18, code];
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(
                result.message.decode_status,
                if name.is_some() {
                    DecodeStatus::Decoded
                } else {
                    DecodeStatus::Partial
                } as i32
            );
            assert!(result.identity.is_none());
            let fields = result.message.decoded.unwrap().fields;
            if let Some(name) = name {
                assert_eq!(
                    fields["requested_identity_type"].kind,
                    Some(prost_types::value::Kind::StringValue(name.into()))
                );
            } else {
                assert!(matches!(
                    fields["requested_identity_type"].kind,
                    Some(prost_types::value::Kind::StructValue(_))
                ));
            }
        }
    }
    #[test]
    fn mm_optional_type_prefixes_follow_std32_and_reserved_location_types_remain_partial() {
        for (tail, status, expected) in [
            (vec![0xC1], DecodeStatus::Decoded, "imsi"),
            (vec![0xC2], DecodeStatus::Decoded, "imei"),
            (vec![0xC4], DecodeStatus::Decoded, "tmsi"),
            (vec![0x81], DecodeStatus::Partial, "opaque"),
            (vec![0xC8], DecodeStatus::Partial, "opaque"),
            (vec![0xE0], DecodeStatus::Decoded, "normal"),
            (vec![0xE1], DecodeStatus::Decoded, "periodic"),
            (vec![0xE2], DecodeStatus::Decoded, "imsi_attach"),
            (vec![0xEE], DecodeStatus::Decoded, "imsi_attach"),
            (vec![0xE3], DecodeStatus::Partial, "reserved"),
            (vec![0xEF], DecodeStatus::Partial, "reserved"),
        ] {
            let mut raw = vec![5, 0x31, 0x13, 0xF6, 0x10, 0, 50];
            raw.extend(tail);
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
            let details = format!(
                "{:?}",
                result.message.decoded.unwrap().fields["optional_elements"]
            );
            assert!(details.contains(expected));
        }
    }
    #[test]
    fn registration_optional_selector_classmark_and_raw_cause_details_are_retained_in_journal_fields()
     {
        for (tail, status, keys) in [
            (
                vec![0xC1, 0x1F, 1, 3],
                DecodeStatus::Decoded,
                vec!["identity_type", "imsi", "classmark2"],
            ),
            (
                vec![0x1F, 3, 3, 9, 0x80, 0x44, 0xFF],
                DecodeStatus::Partial,
                vec!["classmark2", "reject_cause"],
            ),
        ] {
            let raw = wire::DispatchAccept {
                us_format: false,
                network: dimrs_l3::ie::NetworkCode::from_digits(316, 1, 1).unwrap(),
                location_area: 5,
                groups: Vec::new(),
                individual_id: None,
                trailing: tail,
            }
            .encode()
            .unwrap();
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
            let fields = result.message.decoded.unwrap().fields;
            let details = format!("{:?}", fields["optional_elements"]);
            for key in keys {
                assert!(details.contains(key));
            }
        }
    }
    #[test]
    fn mm_history_marks_unsupported_fields_partial_without_changing_known_identity_values() {
        let identity = wire::MobileIdentity::Imsi("316010123450001".into());
        let identity_value = identity.encode().unwrap();
        for classmark in [3, 0x23] {
            let dispatch = wire::DispatchRequest {
                us_format: true,
                classmark1: classmark,
                classmark: wire::MobileClassmark::from_octet(classmark),
                identity: identity.clone(),
                options: Vec::new(),
            }
            .encode(false)
            .unwrap();
            let mut detach = vec![5, 1, classmark, identity_value.len() as u8];
            detach.extend(&identity_value);
            for raw in [dispatch, detach] {
                let result = decode(message(&raw));
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(
                    result.message.decode_status,
                    if classmark == 3 {
                        DecodeStatus::Decoded
                    } else {
                        DecodeStatus::Partial
                    } as i32
                );
                assert_eq!(
                    result.identity,
                    Some((IdentityKind::Imsi, "316010123450001".into()))
                );
            }
        }
        for service in [0x81, 0x79] {
            let raw = [5, 0x24, service, 1, 3, 5, 0xF4, 0x70, 0, 0, 1];
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(result.message.raw_pdu, raw);
        }
        let raw = [5, 2, 0x13, 6, 0x10, 0, 50];
        let result = decode(message(&raw));
        assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
        assert_eq!(result.message.raw_pdu, raw);
    }
    #[test]
    fn notify_logs_descriptions_and_keeps_reserved_values_partial_without_identity_evidence() {
        for (indicator, status) in [
            (0x80, DecodeStatus::Decoded),
            (0x81, DecodeStatus::Decoded),
            (0x82, DecodeStatus::Decoded),
            (0x83, DecodeStatus::Partial),
            (0, DecodeStatus::Partial),
        ] {
            let raw = [0xB3, 0x7E, indicator];
            let decoded = decode(message(&raw));
            assert_eq!(decoded.message.name, "Notify");
            assert_eq!(decoded.message.transaction_id, Some(11));
            assert_eq!(decoded.message.decode_status, status as i32);
            assert_eq!(decoded.message.raw_pdu, raw);
            assert!(decoded.message.decoded.is_some());
            assert!(decoded.identity.is_none());
        }
        assert_eq!(
            decode(message(&[3, 0x3E])).message.decode_status,
            DecodeStatus::Malformed as i32
        );
        assert_eq!(
            decode(message(&[3, 0xBE, 0x80])).message.decode_status,
            DecodeStatus::Unknown as i32
        );
    }
    #[test]
    fn call_signal_diagnostics_describe_known_values_and_retain_reserved_values_in_order() {
        use prost_types::value::Kind;
        for message_type in [1, 5] {
            for (codes, status) in [
                (vec![1, 0x3F, 0x4F], DecodeStatus::Decoded),
                (vec![0x40, 0x81, 4], DecodeStatus::Partial),
            ] {
                let mut raw = vec![0xB3, message_type | 0x40];
                for code in &codes {
                    raw.extend([0x34, *code]);
                }
                let result = decode(message(&raw));
                assert_eq!(result.message.decode_status, status as i32);
                assert_eq!(result.message.raw_pdu, raw);
                assert!(result.identity.is_none());
                let fields = result.message.decoded.unwrap().fields;
                let Some(Kind::ListValue(signals)) = &fields["gsm_signals"].kind else {
                    panic!("signal metadata expected")
                };
                assert_eq!(signals.values.len(), codes.len());
                for (signal, code) in signals.values.iter().zip(codes) {
                    let Some(Kind::StructValue(signal)) = &signal.kind else {
                        panic!("signal object expected")
                    };
                    assert_eq!(
                        signal.fields["code"].kind,
                        Some(Kind::NumberValue(f64::from(code)))
                    );
                    let expected = match code {
                        1 => Some(Kind::StringValue("ring_back_tone_on".into())),
                        4 => Some(Kind::StringValue("busy_tone_on".into())),
                        0x3F => Some(Kind::StringValue("tones_off".into())),
                        0x4F => Some(Kind::StringValue("alerting_off".into())),
                        _ => Some(Kind::NullValue(0)),
                    };
                    assert_eq!(signal.fields["meaning"].kind, expected);
                }
            }
        }
        let unrelated = decode(message(&[3, 7])).message;
        assert!(
            !unrelated
                .decoded
                .unwrap()
                .fields
                .contains_key("gsm_signals")
        );
    }
    #[test]
    fn bearer_speech_diagnostics_distinguish_complete_preferences_from_missing_or_unknown_extensions()
     {
        use prost_types::value::Kind;
        for message_type in [5, 8] {
            for (bytes, status) in [
                (vec![0x20, 1, 0x82], DecodeStatus::Decoded),
                (vec![0], DecodeStatus::Partial),
                (vec![0x20, 0xC0], DecodeStatus::Partial),
                (vec![0x20, 0x83], DecodeStatus::Partial),
                (vec![0x20, 0x80, 0], DecodeStatus::Partial),
            ] {
                let mut raw = vec![3, message_type, 4, bytes.len() as u8];
                raw.extend_from_slice(&bytes);
                let result = decode(message(&raw));
                assert_eq!(result.message.decode_status, status as i32);
                assert_eq!(result.message.raw_pdu, raw);
                assert!(result.identity.is_none());
                assert!(result.message.decoded.is_some());
            }
        }
        let result = decode(message(&[3, 5, 4, 3, 0x20, 1, 0x82]));
        let fields = result.message.decoded.unwrap().fields;
        let Some(Kind::ListValue(ies)) = &fields["ies"].kind else {
            panic!("ies")
        };
        let Some(Kind::StructValue(bearer)) = &ies.values[0].kind else {
            panic!("bearer")
        };
        assert!(bearer.fields.contains_key("speech_extensions"));
    }
    #[test]
    fn codeset_shifts_keep_unverified_tails_partial_without_party_or_signal_metadata() {
        use prost_types::value::Kind;
        for shift in 0x90..=0x9F {
            for message_type in [1, 5] {
                let raw = [3, message_type, shift, 0x34, 0x3F];
                let result = decode(message(&raw));
                assert_eq!(result.message.raw_pdu, raw);
                assert_eq!(
                    result.message.decode_status,
                    if shift == 0x98 {
                        DecodeStatus::Decoded
                    } else {
                        DecodeStatus::Partial
                    } as i32
                );
                assert!(result.identity.is_none());
                let fields = result.message.decoded.unwrap().fields;
                assert_eq!(fields.contains_key("gsm_signals"), shift == 0x98);
            }
            if shift != 0x98 {
                let raw = [3, 5, shift, 0x5C, 3, 0x81, 0x21, 0xF3];
                let result = decode(message(&raw));
                assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
                assert!(result.identity.is_none());
                let fields = result.message.decoded.unwrap().fields;
                let Some(Kind::ListValue(ies)) = &fields["ies"].kind else {
                    panic!("ies")
                };
                assert_eq!(
                    ies.values.len(),
                    if matches!(shift, 0x95..=0x97 | 0x9D..=0x9F) {
                        2
                    } else {
                        1
                    }
                );
                let Some(Kind::StructValue(element)) = &ies.values[0].kind else {
                    panic!("element")
                };
                assert!(element.fields.contains_key("shift"));
                assert!(element.fields.contains_key("unparsed_octets"));
            }
        }
        for raw in [vec![3, 5, 0x98], vec![3, 1, 0x98]] {
            assert_eq!(
                decode(message(&raw)).message.decode_status,
                DecodeStatus::Partial as i32
            );
        }
        assert_eq!(
            decode(message(&[3, 5, 0x98, 0x5E, 0xFF]))
                .message
                .decode_status,
            DecodeStatus::Malformed as i32
        );
    }
    #[test]
    fn locked_codeset_diagnostics_decode_only_explicit_default_overrides_as_signals() {
        use prost_types::value::Kind;
        for message_type in [1, 5] {
            let raw = [
                3,
                message_type,
                0x95,
                0x34,
                1,
                0x40,
                0x98,
                0x34,
                0x3F,
                0x34,
                1,
                0x4F,
            ];
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
            let fields = result.message.decoded.unwrap().fields;
            let Some(Kind::ListValue(signals)) = &fields["gsm_signals"].kind else {
                panic!("signals")
            };
            assert_eq!(signals.values.len(), 1);
            let Some(Kind::StructValue(signal)) = &signals.values[0].kind else {
                panic!("signal")
            };
            assert_eq!(signal.fields["code"].kind, Some(Kind::NumberValue(63.0)));
        }
    }
    #[test]
    fn modify_family_diagnostics_include_bearer_and_reject_cause_without_identity_inference() {
        for (raw, name, status) in [
            (vec![0xB3, 0x57, 1, 0xA0], "Modify", DecodeStatus::Decoded),
            (
                vec![0xB3, 0x5F, 1, 0xA0],
                "Modify Complete",
                DecodeStatus::Decoded,
            ),
            (
                vec![0xB3, 0x53, 1, 0xA0, 2, 0x82, 0x90],
                "Modify Reject",
                DecodeStatus::Decoded,
            ),
            (vec![3, 0x17, 1, 0], "Modify", DecodeStatus::Partial),
            (
                vec![3, 0x1F, 1, 0xA0, 0x7C, 0],
                "Modify Complete",
                DecodeStatus::Partial,
            ),
            (vec![3, 0x13, 1, 0xA0], "", DecodeStatus::Malformed),
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.raw_pdu, raw);
            assert_eq!(result.message.decode_status, status as i32);
            assert!(result.identity.is_none());
            if status != DecodeStatus::Malformed {
                assert_eq!(result.message.name, name);
                assert!(result.message.decoded.is_some());
            }
        }
        for alias in [0x97, 0x9F, 0x93, 0xD7, 0xDF, 0xD3] {
            assert_eq!(
                decode(message(&[3, alias, 0xFF])).message.decode_status,
                DecodeStatus::Unknown as i32
            );
        }
    }
    #[test]
    fn facility_diagnostics_identify_payload_boundaries_without_claiming_service_or_identity_decode()
     {
        use prost_types::value::Kind;
        for raw in [
            vec![0xB3, 0x7A, 4, 0x95, 0x98, 0x5E, 0xFF],
            vec![0xB3, 0x45, 0x1C, 4, 0x95, 0x98, 0x5E, 0xFF],
            vec![0xB3, 0x41, 0x1C, 4, 0x95, 0x98, 0x5E, 0xFF],
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
            let fields = result.message.decoded.unwrap().fields;
            let Some(Kind::ListValue(ies)) = &fields["ies"].kind else {
                panic!("ies")
            };
            let Some(Kind::StructValue(facility)) = &ies.values[0].kind else {
                panic!("facility")
            };
            assert_eq!(
                facility.fields["octets"].kind,
                Some(Kind::StringValue("95985EFF".into()))
            );
        }
        assert_eq!(
            decode(message(&[3, 0x3A, 0])).message.decode_status,
            DecodeStatus::Partial as i32
        );
        assert_eq!(
            decode(message(&[3, 0x3A])).message.decode_status,
            DecodeStatus::Malformed as i32
        );
        assert_eq!(
            decode(message(&[3, 0xBA, 0xFF])).message.decode_status,
            DecodeStatus::Unknown as i32
        );
    }
    #[test]
    fn supplementary_component_diagnostics_show_verified_codes_without_phone_identity_inference() {
        use prost_types::value::Kind;
        for (payload, status) in [
            (vec![0xA1, 6, 2, 1, 7, 2, 1, 59], DecodeStatus::Partial),
            (vec![0xA2, 3, 2, 1, 7], DecodeStatus::Decoded),
            (vec![0xA3, 6, 2, 1, 7, 2, 1, 34], DecodeStatus::Partial),
            (vec![0xA4, 5, 5, 0, 0x80, 1, 0], DecodeStatus::Decoded),
            (vec![0xA1, 3, 2, 1, 7], DecodeStatus::Partial),
        ] {
            for kind in [5, 0x3A] {
                let mut raw = vec![3, kind];
                if kind == 5 {
                    raw.push(0x1C);
                }
                raw.push(payload.len() as u8);
                raw.extend(&payload);
                let result = decode(message(&raw));
                assert_eq!(result.message.decode_status, status as i32);
                assert_eq!(result.message.raw_pdu, raw);
                assert!(result.identity.is_none());
                let fields = result.message.decoded.unwrap().fields;
                let Some(Kind::ListValue(facilities)) = &fields["supplementary_services"].kind
                else {
                    panic!("facilities")
                };
                let Some(Kind::StructValue(facility)) = &facilities.values[0].kind else {
                    panic!("facility")
                };
                let Some(Kind::ListValue(components)) = &facility.fields["components"].kind else {
                    panic!("components")
                };
                assert_eq!(components.values.len(), 1);
            }
        }
        let result = decode(message(&[3, 0x3A, 8, 0xA1, 6, 2, 1, 7, 2, 1, 59]));
        let fields = result.message.decoded.unwrap().fields;
        let Some(Kind::ListValue(facilities)) = &fields["supplementary_services"].kind else {
            panic!("facilities")
        };
        let Some(Kind::StructValue(facility)) = &facilities.values[0].kind else {
            panic!("facility")
        };
        let Some(Kind::ListValue(components)) = &facility.fields["components"].kind else {
            panic!("components")
        };
        let Some(Kind::StructValue(component)) = &components.values[0].kind else {
            panic!("component")
        };
        assert_eq!(
            component.fields["invoke_id"].kind,
            Some(Kind::NumberValue(7.0))
        );
        let Some(Kind::StructValue(operation)) = &component.fields["operation"].kind else {
            panic!("operation")
        };
        assert_eq!(
            operation.fields["gsm_name"].kind,
            Some(Kind::StringValue("process_unstructured_ss_request".into()))
        );
    }
    #[test]
    fn supplementary_large_integer_metadata_is_not_rounded_by_protobuf_struct() {
        use dimrs_l3::supplementary::{Component, ComponentBody, OperationCode};
        use prost_types::value::Kind;
        let component = Component::new(ComponentBody::Invoke {
            invoke_id: 7,
            linked_id: None,
            operation: OperationCode::from_integer(9_007_199_254_740_993),
            parameters: vec![],
        })
        .unwrap();
        let payload = component.encode().unwrap();
        let mut raw = vec![3, 0x3A, payload.len() as u8];
        raw.extend(payload);
        let result = decode(message(&raw));
        assert_eq!(result.message.decode_status, DecodeStatus::Partial as i32);
        let fields = result.message.decoded.unwrap().fields;
        let Some(Kind::ListValue(facilities)) = &fields["supplementary_services"].kind else {
            panic!("facilities")
        };
        let Some(Kind::StructValue(facility)) = &facilities.values[0].kind else {
            panic!("facility")
        };
        let Some(Kind::ListValue(components)) = &facility.fields["components"].kind else {
            panic!("components")
        };
        let Some(Kind::StructValue(component)) = &components.values[0].kind else {
            panic!("component")
        };
        let Some(Kind::StructValue(operation)) = &component.fields["operation"].kind else {
            panic!("operation")
        };
        assert_eq!(
            operation.fields["value"].kind,
            Some(Kind::StringValue("9007199254740993".into()))
        );
        assert_eq!(operation.fields["gsm_name"].kind, Some(Kind::NullValue(0)));
    }
    #[test]
    fn call_independent_ss_keeps_sequence_and_component_diagnostics() {
        use prost_types::value::Kind;
        for (raw, status) in [
            (vec![0x8B, 0x7A, 5, 0xA2, 3, 2, 1, 7], DecodeStatus::Decoded),
            (
                vec![0x8B, 0x7B, 0x1C, 5, 0xA2, 3, 2, 1, 7, 0x7F, 1, 1],
                DecodeStatus::Partial,
            ),
            (vec![0x8B, 0x7B, 0x1C, 0, 0x7F, 0], DecodeStatus::Malformed),
            (vec![0x8B, 0xBA, 0], DecodeStatus::Unknown),
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, status as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
            if matches!(status, DecodeStatus::Decoded | DecodeStatus::Partial) {
                let fields = result.message.decoded.unwrap().fields;
                assert_eq!(fields["ss_sequence_bit"].kind, Some(Kind::BoolValue(true)));
                assert!(fields.contains_key("supplementary_services"));
            }
        }
    }
    #[test]
    fn emergency_and_congestion_messages_report_verified_fields_and_unknowns() {
        for (raw, status, name) in [
            (vec![3, 0x0E], DecodeStatus::Decoded, "Emergency Setup"),
            (
                vec![3, 0x0E, 4, 1, 0xA0],
                DecodeStatus::Decoded,
                "Emergency Setup",
            ),
            (
                vec![3, 0x0E, 4, 1, 0],
                DecodeStatus::Partial,
                "Emergency Setup",
            ),
            (
                vec![3, 0x39, 0],
                DecodeStatus::Decoded,
                "Congestion Control",
            ),
            (
                vec![3, 0x39, 15, 8, 2, 0x82, 0x90],
                DecodeStatus::Decoded,
                "Congestion Control",
            ),
            (
                vec![3, 0x39, 1],
                DecodeStatus::Partial,
                "Congestion Control",
            ),
            (vec![3, 0x39], DecodeStatus::Malformed, ""),
            (vec![3, 0x8E], DecodeStatus::Unknown, ""),
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, status as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
            if !name.is_empty() {
                assert_eq!(result.message.name, name);
            }
        }
    }
    #[test]
    fn user_information_shows_only_verified_text_without_identity_inference() {
        for (raw, status) in [
            (vec![3, 0x10, 3, 4, b'H', b'i', 0xA0], DecodeStatus::Decoded),
            (vec![3, 0x10, 2, 0, b'A'], DecodeStatus::Partial),
            (vec![3, 0x10, 2, 4, 0x80], DecodeStatus::Partial),
            (vec![3, 0x10, 0], DecodeStatus::Malformed),
            (vec![3, 5, 0x7E, 3, 4, b'H', b'i'], DecodeStatus::Decoded),
            (vec![3, 5, 0x7E, 2, 0, b'A'], DecodeStatus::Partial),
            (
                vec![3, 5, 0x7E, 2, 4, b'A', 0x7E, 2, 4, b'B'],
                DecodeStatus::Partial,
            ),
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, status as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
        }
    }
    #[test]
    fn call_and_setup_ss_versions_require_facility_and_keep_extensions_partial() {
        for kind in [1, 5] {
            for (suffix, status) in [
                (vec![0x7F, 1, 0], DecodeStatus::Decoded),
                (vec![0x7F, 1, 1], DecodeStatus::Partial),
                (vec![0x7F, 2, 0, 0], DecodeStatus::Partial),
                (vec![0x7F, 1, 0, 0x7F, 1, 0], DecodeStatus::Partial),
                (vec![0x7F, 0], DecodeStatus::Malformed),
            ] {
                let mut raw = vec![3, kind, 0x1C, 5, 0xA2, 3, 2, 1, 7];
                raw.extend(suffix);
                let result = decode(message(&raw));
                assert_eq!(result.message.decode_status, status as i32);
                assert_eq!(result.message.raw_pdu, raw);
                assert!(result.identity.is_none());
            }
            assert_eq!(
                decode(message(&[3, kind, 0x7F, 1, 0]))
                    .message
                    .decode_status,
                DecodeStatus::Partial as i32
            );
        }
    }
    #[test]
    fn call_capabilities_report_only_explicit_support_without_identity_inference() {
        for kind in [5, 8] {
            for (suffix, status) in [
                (vec![0x15, 1, 1], DecodeStatus::Decoded),
                (vec![0x15, 1, 0], DecodeStatus::Partial),
                (vec![0x15, 1, 3], DecodeStatus::Partial),
                (vec![0x15, 2, 1, 0], DecodeStatus::Partial),
                (vec![0x15, 1, 1, 0x15, 1, 1], DecodeStatus::Partial),
                (vec![0x95, 0x15, 1, 1], DecodeStatus::Partial),
                (vec![0x15, 0], DecodeStatus::Malformed),
            ] {
                let mut raw = vec![3, kind];
                raw.extend(suffix);
                let result = decode(message(&raw));
                assert_eq!(result.message.decode_status, status as i32);
                assert_eq!(result.message.raw_pdu, raw);
                assert!(result.identity.is_none());
            }
        }
    }
    #[test]
    fn auxiliary_status_fields_report_verified_states_without_identity_inference() {
        for (suffix, status) in [
            (vec![0xCA, 0x24, 1, 0x88], DecodeStatus::Decoded),
            (vec![0xCA, 0x24, 1, 0x80], DecodeStatus::Partial),
            (vec![0xC0, 0x24, 1, 0x88], DecodeStatus::Partial),
            (vec![0xCA, 0x24, 1, 0x08], DecodeStatus::Partial),
            (vec![0xCA, 0x24, 1, 0x98], DecodeStatus::Partial),
            (vec![0xCA, 0x24, 0], DecodeStatus::Malformed),
        ] {
            let mut raw = vec![3, 0x3D, 2, 0x82, 0x90];
            raw.extend(suffix);
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, status as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
        }
    }
    #[test]
    fn setup_clir_requests_are_known_but_conflicts_and_duplicates_stay_partial() {
        for (suffix, status) in [
            (vec![0xA1], DecodeStatus::Decoded),
            (vec![0xA2], DecodeStatus::Decoded),
            (vec![0xA1, 0xA2], DecodeStatus::Partial),
            (vec![0xA2, 0xA1], DecodeStatus::Partial),
            (vec![0xA1, 0xA1], DecodeStatus::Partial),
            (vec![0x95, 0xA1], DecodeStatus::Partial),
            (vec![0xA3], DecodeStatus::Partial),
        ] {
            let mut raw = vec![3, 5];
            raw.extend(suffix);
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, status as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
        }
    }
    #[test]
    fn repeat_diagnostics_identify_verified_pairs_and_retain_uncertain_payloads() {
        use prost_types::value::Kind;
        for kind in [2, 5, 8] {
            for (suffix, status) in [
                (vec![0xD1, 4, 1, 0xA0, 4, 1, 0xA0], DecodeStatus::Decoded),
                (vec![0xD3, 4, 1, 0xA0, 4, 1, 0xA0], DecodeStatus::Decoded),
                (vec![0xD0, 4, 1, 0xA0, 4, 1, 0xA0], DecodeStatus::Partial),
                (vec![4, 1, 0xA0, 4, 1, 0xA0], DecodeStatus::Partial),
                (vec![0xD1], DecodeStatus::Partial),
            ] {
                let mut raw = vec![3, kind];
                raw.extend(suffix);
                let result = decode(message(&raw));
                assert_eq!(result.message.decode_status, status as i32);
                assert_eq!(result.message.raw_pdu, raw);
                assert!(result.identity.is_none());
                let fields = result.message.decoded.unwrap().fields;
                assert!(matches!(
                    fields["repeat_fields"].kind,
                    Some(Kind::StructValue(_))
                ));
            }
        }
        let raw = [
            3, 5, 0xD1, 4, 1, 0xA0, 4, 1, 0xA0, 0xD1, 0x7C, 1, 0, 0x7C, 1, 0,
        ];
        assert_eq!(
            decode(message(&raw)).message.decode_status,
            DecodeStatus::Partial as i32
        );
    }
    #[test]
    fn reverse_setup_direction_is_known_only_in_defined_modify_messages() {
        for (raw, status) in [
            (vec![3, 0x17, 1, 0xA0, 0xA3], DecodeStatus::Decoded),
            (vec![3, 0x1F, 1, 0xA0, 0xA3], DecodeStatus::Decoded),
            (vec![3, 0x17, 1, 0xA0, 0xA3, 0xA3], DecodeStatus::Partial),
            (vec![3, 0x17, 1, 0xA0, 0x95, 0xA3], DecodeStatus::Partial),
            (
                vec![3, 0x13, 1, 0xA0, 2, 0x82, 0x90, 0xA3],
                DecodeStatus::Partial,
            ),
        ] {
            let result = decode(message(&raw));
            assert_eq!(result.message.decode_status, status as i32);
            assert_eq!(result.message.raw_pdu, raw);
            assert!(result.identity.is_none());
        }
    }
}
