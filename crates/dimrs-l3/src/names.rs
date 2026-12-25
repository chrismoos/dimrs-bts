//! Message names by PD and type (STD-32 Tables 4.5.3.5-2/-3/-5, and the US types). PD $7 follows
//! Rev A. US iDEN calls $11 Group Call Incoming Request, $12 Incoming Response, $13 Accept, $15
//! End and $16 Floor Request.

use crate::header::ProtocolDiscriminator;

const RR_NAMES: [(u8, &str); 19] = [
    (0x0D, "Channel Release"),
    (0x12, "RR Status"),
    (0x14, "Measurement Request"),
    (0x15, "Measurement Report"),
    (0x18, "System Information Type 0"),
    (0x19, "System Information Type 1"),
    (0x1D, "System Information Type 5"),
    (0x1F, "TCCH System Information (US)"),
    (0x21, "Page Request"),
    (0x27, "Page Response"),
    (0x28, "Handover Failure"),
    (0x29, "Assignment Access"),
    (0x2A, "Handover Access"),
    (0x2B, "Handover Command"),
    (0x2E, "Assignment Command"),
    (0x2F, "Assignment Failure"),
    (0x39, "Channel Request"),
    (0x3A, "Immediate Assignment Reject"),
    (0x3F, "Immediate Assignment"),
];

const RR2_NAMES: [(u8, &str); 46] = [
    (0x01, "type $01 (option, US)"),
    (0x02, "Page Request-2"),
    (0x03, "Page Response-2"),
    (0x04, "type $04 (option, US)"),
    (0x08, "Registration Renewal Request"),
    (0x09, "Registration Renewal Request Echo"),
    (0x0A, "Registration Renewal Accept"),
    (0x0B, "Registration Renewal Reject"),
    (0x0C, "De-activate Request"),
    (0x0D, "De-activate Request Echo"),
    (0x10, "Group Call Request"),
    (0x11, "Group Call Paging Request"),
    (0x12, "Group Call Paging Response"),
    (0x13, "Group Call Proceeding"),
    (0x14, "Group Call Grant"),
    (0x15, "Group Call End of Transmission"),
    (0x16, "Group Call Update Request"),
    (0x17, "Group Call Complete"),
    (crate::private_call::REQUEST, "Private Call Request"),
    (
        crate::private_call::PROCEEDING_ORIGINATOR,
        "Private Call Proceeding-Originator",
    ),
    (0x1A, "Individual Call Grant (calling)"),
    (
        crate::private_call::PAGING_REQUEST,
        "Private Call Paging Request",
    ),
    (
        crate::private_call::PAGING_RESPONSE,
        "Private Call Paging Response",
    ),
    (
        crate::private_call::PROCEEDING_TARGET,
        "Private Call Proceeding-Target",
    ),
    (0x1E, "Individual Call Grant (called)"),
    (
        crate::private_call::END_OF_TRANSMISSION,
        "Private Call End of Transmission",
    ),
    (0x20, "Individual Call Floor Request"),
    (
        crate::private_call::COMPLETE_ORIGINATOR,
        "Private Call Complete-Originator",
    ),
    (
        crate::private_call::COMPLETE_TARGET,
        "Private Call Complete-Target",
    ),
    (crate::call_abort::PRIVATE_ABORT, "Private Call Abort"),
    (
        crate::call_abort::PRIVATE_ABORT_ECHO,
        "Private Call Abort Echo",
    ),
    (
        crate::reconnect::PRIVATE_REQUEST,
        "Private Call Reconnect Request",
    ),
    (
        crate::reconnect::PRIVATE_ECHO,
        "Private Call Reconnect Request Echo",
    ),
    (
        crate::reconnect::PRIVATE_ACCEPT,
        "Private Call Reconnect Accept",
    ),
    (
        crate::reconnect::PRIVATE_REJECT,
        "Private Call Reconnect Reject",
    ),
    (crate::call_abort::GROUP_ABORT, "Group Call Abort"),
    (crate::call_abort::GROUP_ABORT_ECHO, "Group Call Abort Echo"),
    (
        crate::reconnect::GROUP_REQUEST,
        "Group Call Reconnect Request",
    ),
    (
        crate::reconnect::GROUP_ECHO,
        "Group Call Reconnect Request Echo",
    ),
    (
        crate::reconnect::GROUP_ACCEPT,
        "Group Call Reconnect Accept",
    ),
    (
        crate::reconnect::GROUP_REJECT,
        "Group Call Reconnect Reject",
    ),
    (0x39, "type $39 (option, US)"),
    (0x3A, "type $3A (option, US)"),
    (0x00, "type $00 (option)"),
    (0x0E, "type $0E (option)"),
    (0x0F, "type $0F (option)"),
];

const DISPATCH_CONTROL_NAMES: [(u8, &str); 2] = [
    (
        crate::dispatch_control::TALKER_IDENTIFICATION,
        "Talker Identification",
    ),
    (
        crate::dispatch_control::EMERGENCY_CALL_INDICATION,
        "Emergency Call Indication",
    ),
];

/// The message name, `None` for a type the tables do not define.
pub fn message_name(pd: ProtocolDiscriminator, message_type: u8) -> Option<&'static str> {
    let table: &[(u8, &str)] = match pd {
        ProtocolDiscriminator::RadioResource => &RR_NAMES,
        ProtocolDiscriminator::RadioResource2 => &RR2_NAMES,
        ProtocolDiscriminator::DispatchCallControl => &DISPATCH_CONTROL_NAMES,
        _ => &[],
    };
    table
        .iter()
        .find(|(t, _)| *t == message_type)
        .map(|(_, name)| *name)
}
