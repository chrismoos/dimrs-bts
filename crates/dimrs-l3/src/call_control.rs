//! GSM 04.08 §9.3 call-control bodies used on the US iDEN DCCH.
//! Optional elements retain their wire values when their semantics are unknown.
//! STD-32 Table 4.5.3.5-1 sets message-type bit 8 to zero and assigns bit 7 to N(S).

pub mod auxiliary;
pub mod capabilities;
pub mod cause;
pub mod congestion;
pub mod notification;
pub mod repeat;
pub mod signal;
pub mod user_user;
pub use auxiliary::{AuxiliaryStates, HoldAuxiliaryState, MultipartyAuxiliaryState};
pub use capabilities::CallControlCapabilities;
pub use cause::{CallCause, CauseDiagnostic};
pub use congestion::{CongestionIndicator, ReceiverReadiness};
pub use notification::{NotificationDescription, NotificationIndicator};
pub use repeat::{RepeatDiagnostics, RepeatIndicator};
pub use signal::{GsmSignal, GsmSignalMeaning};
pub use user_user::{UserUser, UserUserProtocol};

use serde::Serialize;

use crate::L3Error;
use crate::ie::Reader;

const TYPE_MASK: u8 = 0x3F;
pub(crate) const TYPE_EXTENSION_BIT: u8 = 0x80;
const EXTENSION: u8 = 0x80;
const VALUE_MASK: u8 = 0x7F;
const CODING_MASK: u8 = 0x60;
const LOCATION_MASK: u8 = 0x0F;
const IE_CAUSE: u8 = 0x08;
pub(crate) const IE_FACILITY: u8 = 0x1C;
const IE_SIGNAL: u8 = 0x34;
const IE_PROGRESS: u8 = 0x1E;
const IE_KEYPAD: u8 = 0x2C;
const IE_MORE_DATA: u8 = 0xA0;
const IE_REVERSE_CALL_SETUP: u8 = 0xA3;
const STATE_VALUE_MASK: u8 = 0x3F;
const STATE_CODING_SHIFT: u32 = 6;
const GSM_STATE_CODING: u8 = 3;
const STANDARDIZED_CODING: u8 = 0;
const PROGRESS_SPARE: u8 = 0x10;
const SEQUENCE_BIT: u8 = 0x40;
const TI_MASK: u8 = 0x0F;
const TI_SHIFT: u32 = 4;
const CALL_STATE_ACTIVE: u8 = 10;
const CALL_STATE_MO_MODIFY: u8 = 26;

/// GSM 04.08 §10.4 call-control message types.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum CallControlKind {
    Alerting = 0x01,
    CallProceeding = 0x02,
    CallConfirmed = 0x08,
    Connect = 0x07,
    ConnectAcknowledge = 0x0F,
    Disconnect = 0x25,
    Release = 0x2D,
    ReleaseComplete = 0x2A,
    Hold = 0x18,
    HoldAcknowledge = 0x19,
    HoldReject = 0x1A,
    Retrieve = 0x1C,
    RetrieveAcknowledge = 0x1D,
    RetrieveReject = 0x1E,
    StartDtmf = 0x35,
    StartDtmfAcknowledge = 0x36,
    StartDtmfReject = 0x37,
    StopDtmf = 0x31,
    StopDtmfAcknowledge = 0x32,
    Progress = 0x03,
    Status = 0x3D,
    StatusEnquiry = 0x34,
    Notify = 0x3E,
    Modify = 0x17,
    ModifyComplete = 0x1F,
    ModifyReject = 0x13,
    Facility = 0x3A,
    EmergencySetup = 0x0E,
    CongestionControl = 0x39,
    UserInformation = 0x10,
}

impl CallControlKind {
    fn from_octet(value: u8) -> Option<Self> {
        if value & TYPE_EXTENSION_BIT != 0 {
            return None;
        }
        Some(match value & TYPE_MASK {
            0x01 => Self::Alerting,
            0x02 => Self::CallProceeding,
            0x08 => Self::CallConfirmed,
            0x07 => Self::Connect,
            0x0F => Self::ConnectAcknowledge,
            0x25 => Self::Disconnect,
            0x2D => Self::Release,
            0x2A => Self::ReleaseComplete,
            0x18 => Self::Hold,
            0x19 => Self::HoldAcknowledge,
            0x1A => Self::HoldReject,
            0x1C => Self::Retrieve,
            0x1D => Self::RetrieveAcknowledge,
            0x1E => Self::RetrieveReject,
            0x35 => Self::StartDtmf,
            0x36 => Self::StartDtmfAcknowledge,
            0x37 => Self::StartDtmfReject,
            0x31 => Self::StopDtmf,
            0x32 => Self::StopDtmfAcknowledge,
            0x03 => Self::Progress,
            0x3D => Self::Status,
            0x34 => Self::StatusEnquiry,
            0x3E => Self::Notify,
            0x17 => Self::Modify,
            0x1F => Self::ModifyComplete,
            0x13 => Self::ModifyReject,
            0x3A => Self::Facility,
            0x0E => Self::EmergencySetup,
            0x39 => Self::CongestionControl,
            0x10 => Self::UserInformation,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Alerting => "Alerting",
            Self::CallProceeding => "Call Proceeding",
            Self::CallConfirmed => "Call Confirmed",
            Self::Connect => "Connect",
            Self::ConnectAcknowledge => "Connect Acknowledge",
            Self::Disconnect => "Disconnect",
            Self::Release => "Release",
            Self::ReleaseComplete => "Release Complete",
            Self::Hold => "Hold",
            Self::HoldAcknowledge => "Hold Acknowledge",
            Self::HoldReject => "Hold Reject",
            Self::Retrieve => "Retrieve",
            Self::RetrieveAcknowledge => "Retrieve Acknowledge",
            Self::RetrieveReject => "Retrieve Reject",
            Self::StartDtmf => "Start DTMF",
            Self::StartDtmfAcknowledge => "Start DTMF Acknowledge",
            Self::StartDtmfReject => "Start DTMF Reject",
            Self::StopDtmf => "Stop DTMF",
            Self::StopDtmfAcknowledge => "Stop DTMF Acknowledge",
            Self::Progress => "Progress",
            Self::Status => "Status",
            Self::StatusEnquiry => "Status Enquiry",
            Self::Notify => "Notify",
            Self::Modify => "Modify",
            Self::ModifyComplete => "Modify Complete",
            Self::ModifyReject => "Modify Reject",
            Self::Facility => "Facility",
            Self::EmergencySetup => "Emergency Setup",
            Self::CongestionControl => "Congestion Control",
            Self::UserInformation => "User Information",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "element", rename_all = "snake_case")]
pub enum CallControlIe {
    /// GSM 04.08 §10.5.4.22a indicates data direction opposite to call setup.
    ReverseCallSetupDirection,
    Repeat(RepeatIndicator),
    AuxiliaryStates(AuxiliaryStates),
    Capabilities(CallControlCapabilities),
    BearerCapability(crate::bearer::BearerCapability),
    Cause(CallCause),
    Facility {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
    Notification(NotificationIndicator),
    Congestion(CongestionIndicator),
    UserUser(UserUser),
    MoreData,
    SsVersion(crate::supplementary::version::SsVersionIndicator),
    CodesetShift(crate::codeset::ShiftedFields),
    ShiftedElement(crate::codeset::ShiftedElement),
    CallState {
        coding_standard: u8,
        value: u8,
    },
    Progress {
        coding_standard: u8,
        location: u8,
        description: u8,
        octets: Vec<u8>,
    },
    Signal {
        value: u8,
    },
    Keypad {
        value: u8,
    },
    Opaque {
        iei: u8,
        octets: Vec<u8>,
    },
    SingleOctet {
        value: u8,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CallControl {
    pub kind: CallControlKind,
    pub ies: Vec<CallControlIe>,
}

impl CallControl {
    pub(crate) fn parse(message_type: u8, body: &[u8]) -> Result<Option<Self>, L3Error> {
        let Some(kind) = CallControlKind::from_octet(message_type) else {
            return Ok(None);
        };
        let mut reader = Reader::new(body);
        let mut ies = Vec::new();
        // GSM 04.08 Table 9.78 omits the mandatory User-user IEI.
        if kind == CallControlKind::UserInformation {
            ies.push(CallControlIe::UserUser(UserUser::parse(
                reader.length_value()?,
            )?));
        }
        // GSM 04.08 Tables 9.62a–b omit the mandatory Facility IEI and permit an empty payload.
        if kind == CallControlKind::Facility {
            ies.push(CallControlIe::Facility {
                octets: reader.length_value()?.to_vec(),
            });
        }
        // GSM 04.08 Table 9.58 packs the mandatory congestion nibble below a spare nibble.
        if kind == CallControlKind::CongestionControl {
            ies.push(CallControlIe::Congestion(CongestionIndicator::from_octet(
                reader.u8()?,
            )));
        }
        // GSM 04.08 Table 9.66 omits the mandatory notification IEI.
        if kind == CallControlKind::Notify {
            ies.push(CallControlIe::Notification(
                NotificationIndicator::from_octet(reader.u8()?),
            ));
        }
        // GSM 04.08 Tables 9.63–9.65 put the untagged bearer LV before the reject cause LV.
        if mandatory_bearer(kind) {
            ies.push(CallControlIe::BearerCapability(
                crate::bearer::BearerCapability::parse(reader.length_value()?)?,
            ));
        }
        // GSM 04.08 §§9.3.7, 9.3.12, 9.3.15, 9.3.22, 9.3.26–27 use an untagged mandatory cause.
        if mandatory_cause_index(kind).is_some() {
            ies.push(CallControlIe::Cause(CallCause::parse(
                reader.length_value()?,
            )?));
        }
        // GSM 04.08 §9.3.27 puts the call-state V octet immediately after the cause LV.
        if kind == CallControlKind::Status {
            let state = reader.u8()?;
            ies.push(CallControlIe::CallState {
                coding_standard: state >> STATE_CODING_SHIFT,
                value: state & STATE_VALUE_MASK,
            });
        }
        if kind == CallControlKind::Progress {
            ies.push(progress_indicator(reader.length_value()?)?);
        }
        // GSM 04.08 §§9.3.24–25 require the keypad TV element before any optional elements.
        if matches!(
            kind,
            CallControlKind::StartDtmf | CallControlKind::StartDtmfAcknowledge
        ) {
            let iei = reader.u8()?;
            if iei != IE_KEYPAD {
                return Err(L3Error::NotEncodable {
                    field: "mandatory DTMF keypad IEI",
                    value: u32::from(iei),
                });
            }
            ies.push(CallControlIe::Keypad {
                value: reader.u8()?,
            });
        }
        let mut codesets = crate::codeset::CodesetState::default();
        while !reader.rest().is_empty() {
            if let Some(shift) = reader
                .peek()
                .and_then(crate::codeset::CodesetShift::from_wire)
            {
                reader.u8()?;
                let fields = codesets.shift(shift, reader.rest());
                let stop = fields.has_undecoded_elements();
                ies.push(CallControlIe::CodesetShift(fields));
                if stop {
                    break;
                }
                continue;
            }
            if !codesets.uses_default_codeset() {
                let (element, consumed) = codesets.unknown(reader.rest());
                let stop = element.is_unparsed();
                reader.take(consumed)?;
                ies.push(CallControlIe::ShiftedElement(element));
                if stop {
                    break;
                }
                continue;
            }
            codesets.finish_element();
            let iei = reader.u8()?;
            let element = match iei {
                _ if matches!(
                    kind,
                    CallControlKind::CallConfirmed | CallControlKind::CallProceeding
                ) && RepeatIndicator::from_wire(iei).is_some() =>
                {
                    CallControlIe::Repeat(
                        RepeatIndicator::from_wire(iei).expect("repeat prefix checked"),
                    )
                }
                IE_REVERSE_CALL_SETUP
                    if matches!(
                        kind,
                        CallControlKind::Modify | CallControlKind::ModifyComplete
                    ) =>
                {
                    CallControlIe::ReverseCallSetupDirection
                }
                IE_MORE_DATA if kind == CallControlKind::UserInformation => CallControlIe::MoreData,
                IE_SIGNAL => CallControlIe::Signal {
                    value: reader.u8()?,
                },
                IE_KEYPAD => CallControlIe::Keypad {
                    value: reader.u8()?,
                },
                _ if iei & EXTENSION != 0 => CallControlIe::SingleOctet { value: iei },
                _ => {
                    let value = reader.length_value()?;
                    match iei {
                        crate::bearer::IEI => CallControlIe::BearerCapability(
                            crate::bearer::BearerCapability::parse(value)?,
                        ),
                        auxiliary::IEI if kind == CallControlKind::Status => {
                            CallControlIe::AuxiliaryStates(AuxiliaryStates::parse(value)?)
                        }
                        capabilities::IEI if kind == CallControlKind::CallConfirmed => {
                            CallControlIe::Capabilities(CallControlCapabilities::parse(value)?)
                        }
                        crate::supplementary::version::IEI if ss_version_allowed(kind) => {
                            CallControlIe::SsVersion(
                                crate::supplementary::version::SsVersionIndicator::parse(value)?,
                            )
                        }
                        user_user::IEI if user_user_allowed(kind) => {
                            CallControlIe::UserUser(UserUser::parse(value)?)
                        }
                        IE_CAUSE => CallControlIe::Cause(CallCause::parse(value)?),
                        IE_FACILITY => CallControlIe::Facility {
                            octets: value.to_vec(),
                        },
                        IE_PROGRESS => progress_indicator(value)?,
                        _ => CallControlIe::Opaque {
                            iei,
                            octets: value.to_vec(),
                        },
                    }
                }
            };
            ies.push(element);
        }
        Ok(Some(Self { kind, ies }))
    }

    /// `ti` includes the transaction direction flag in bit 3 (GSM 04.08 §10.3.2).
    pub fn encode(&self, ti: u8, sequence: bool) -> Result<Vec<u8>, L3Error> {
        crate::encode::fits(
            "call transaction identifier",
            u32::from(ti),
            u32::from(TI_MASK),
        )?;
        let message_type = self.kind as u8 | if sequence { SEQUENCE_BIT } else { 0 };
        let mut out = vec![
            (ti << TI_SHIFT) | crate::header::ProtocolDiscriminator::CallControl.wire(),
            message_type,
        ];
        let mut codesets = crate::codeset::CodesetState::default();
        for (index, ie) in self.ies.iter().enumerate() {
            if !matches!(
                ie,
                CallControlIe::CodesetShift(_) | CallControlIe::ShiftedElement(_)
            ) {
                codesets.encode_default()?;
            }
            match ie {
                CallControlIe::CodesetShift(fields) => {
                    out.extend(codesets.encode_shift(fields, index + 1 == self.ies.len())?)
                }
                CallControlIe::ShiftedElement(element) => {
                    out.extend(codesets.encode_unknown(element, index + 1 == self.ies.len())?)
                }
                CallControlIe::ReverseCallSetupDirection => out.push(IE_REVERSE_CALL_SETUP),
                CallControlIe::Repeat(indicator) => out.push(indicator.wire()),
                CallControlIe::AuxiliaryStates(value) => {
                    out.push(auxiliary::IEI);
                    crate::encode::push_length_value(
                        &mut out,
                        "auxiliary states",
                        &value.encode(),
                    )?;
                }
                CallControlIe::Capabilities(value) => {
                    out.push(capabilities::IEI);
                    crate::encode::push_length_value(
                        &mut out,
                        "call-control capabilities",
                        &value.encode(),
                    )?;
                }
                CallControlIe::UserUser(value) => {
                    if index != 0 || self.kind != CallControlKind::UserInformation {
                        out.push(user_user::IEI);
                    }
                    crate::encode::push_length_value(
                        &mut out,
                        "User-user contents",
                        &value.encode(),
                    )?;
                }
                CallControlIe::MoreData => out.push(IE_MORE_DATA),
                CallControlIe::SsVersion(value) => {
                    out.push(crate::supplementary::version::IEI);
                    crate::encode::push_length_value(&mut out, "SS version", &value.encode()?)?;
                }
                CallControlIe::Congestion(indicator) => {
                    if index != 0 || self.kind != CallControlKind::CongestionControl {
                        return Err(L3Error::NotEncodable {
                            field: "mandatory congestion position",
                            value: index as u32,
                        });
                    }
                    out.push(indicator.octet());
                }
                CallControlIe::Notification(indicator) => {
                    if index != 0 || self.kind != CallControlKind::Notify {
                        return Err(L3Error::NotEncodable {
                            field: "mandatory notification position",
                            value: index as u32,
                        });
                    }
                    out.push(indicator.octet()?);
                }
                CallControlIe::Facility { octets } => {
                    if index != 0 || self.kind != CallControlKind::Facility {
                        out.push(IE_FACILITY);
                    }
                    crate::encode::push_length_value(&mut out, "facility payload", octets)?;
                }
                CallControlIe::BearerCapability(capability) => {
                    if index != 0 || !mandatory_bearer(self.kind) {
                        out.push(crate::bearer::IEI);
                    }
                    crate::encode::push_length_value(
                        &mut out,
                        "bearer capability",
                        &capability.encode()?,
                    )?;
                }
                CallControlIe::Cause(cause) => {
                    if Some(index) != mandatory_cause_index(self.kind) {
                        out.push(IE_CAUSE);
                    }
                    crate::encode::push_length_value(&mut out, "call cause", &cause.encode()?)?;
                }
                CallControlIe::CallState {
                    coding_standard,
                    value,
                } => {
                    crate::encode::fits(
                        "call state coding",
                        u32::from(*coding_standard),
                        u32::from(GSM_STATE_CODING),
                    )?;
                    crate::encode::fits(
                        "call state",
                        u32::from(*value),
                        u32::from(STATE_VALUE_MASK),
                    )?;
                    out.push((*coding_standard << STATE_CODING_SHIFT) | value);
                }
                CallControlIe::Progress { octets, .. } => {
                    if index != 0 || self.kind != CallControlKind::Progress {
                        out.push(IE_PROGRESS);
                    }
                    crate::encode::push_length_value(&mut out, "progress indicator", octets)?;
                }
                CallControlIe::Signal { value } => out.extend([IE_SIGNAL, *value]),
                CallControlIe::Keypad { value } => out.extend([IE_KEYPAD, *value]),
                CallControlIe::Opaque { iei, octets } => {
                    out.push(*iei);
                    crate::encode::push_length_value(
                        &mut out,
                        "call control optional element",
                        octets,
                    )?;
                }
                CallControlIe::SingleOctet { value } => out.push(*value),
            }
        }
        if Self::parse(message_type, &out[crate::header::HEADER_OCTETS..])?.as_ref() != Some(self) {
            return Err(L3Error::NotEncodable {
                field: "call control field layout",
                value: out.len() as u32,
            });
        }
        Ok(out)
    }

    pub fn repeat_diagnostics(&self) -> Option<RepeatDiagnostics> {
        if !matches!(
            self.kind,
            CallControlKind::CallConfirmed | CallControlKind::CallProceeding
        ) {
            return None;
        }
        let elements: Vec<_> = self
            .ies
            .iter()
            .map(|ie| match ie {
                CallControlIe::Repeat(indicator) => repeat::RepeatElement::Indicator(*indicator),
                CallControlIe::BearerCapability(_) => {
                    repeat::RepeatElement::Field(repeat::RepeatedFieldKind::BearerCapability)
                }
                _ => repeat::RepeatElement::Other,
            })
            .collect();
        Some(repeat::analyze(&elements))
    }

    pub fn has_undecoded_elements(&self) -> bool {
        if self
            .repeat_diagnostics()
            .is_some_and(|diagnostics| diagnostics.has_undecoded_elements)
        {
            return true;
        }
        if self.kind == CallControlKind::UserInformation {
            return !matches!(self.ies.first(), Some(CallControlIe::UserUser(_)))
                || self.ies.len() > 2
                || self.ies.iter().enumerate().any(|(index, ie)| match ie {
                    CallControlIe::UserUser(value) if index == 0 => value.has_undecoded_elements(),
                    CallControlIe::MoreData if index == 1 => false,
                    _ => true,
                });
        }
        if self.kind == CallControlKind::EmergencySetup {
            return self.ies.len() > 1
                || self.ies.iter().any(|ie| match ie {
                    CallControlIe::BearerCapability(capability) => {
                        capability.has_undecoded_elements()
                    }
                    _ => true,
                });
        }
        if self.kind == CallControlKind::CongestionControl {
            return !matches!(self.ies.first(), Some(CallControlIe::Congestion(_)))
                || self.ies.len() > 2
                || self.ies.iter().enumerate().any(|(index, ie)| match ie {
                    CallControlIe::Congestion(indicator) if index == 0 => {
                        indicator.has_undecoded_elements()
                    }
                    CallControlIe::Cause(cause) if index == 1 => cause.has_undecoded_elements(),
                    _ => true,
                });
        }
        if self
            .ies
            .iter()
            .filter(|ie| matches!(ie, CallControlIe::UserUser(_)))
            .count()
            > 1
        {
            return true;
        }
        if self
            .ies
            .iter()
            .filter(|ie| matches!(ie, CallControlIe::Capabilities(_)))
            .count()
            > 1
        {
            return true;
        }
        let versions = self
            .ies
            .iter()
            .filter(|ie| matches!(ie, CallControlIe::SsVersion(_)))
            .count();
        if versions > 1
            || (versions != 0
                && !self
                    .ies
                    .iter()
                    .any(|ie| matches!(ie, CallControlIe::Facility { .. })))
        {
            return true;
        }
        let mut auxiliary = self.ies.iter().filter_map(|ie| match ie {
            CallControlIe::AuxiliaryStates(value) => Some(value),
            _ => None,
        });
        let first_auxiliary = auxiliary.next();
        if auxiliary.next().is_some()
            || first_auxiliary.is_some_and(|states| {
                (states.hold() == HoldAuxiliaryState::Idle
                    && states.multiparty() == MultipartyAuxiliaryState::Idle)
                    || !self.ies.iter().any(|ie| {
                        matches!(
                            ie,
                            CallControlIe::CallState {
                                coding_standard: GSM_STATE_CODING,
                                value: CALL_STATE_ACTIVE | CALL_STATE_MO_MODIFY
                            }
                        )
                    })
            })
        {
            return true;
        }
        if self
            .ies
            .iter()
            .filter(|ie| matches!(ie, CallControlIe::ReverseCallSetupDirection))
            .count()
            > 1
        {
            return true;
        }
        let expected = match self.kind {
            CallControlKind::Hold
            | CallControlKind::HoldAcknowledge
            | CallControlKind::Retrieve
            | CallControlKind::RetrieveAcknowledge
            | CallControlKind::StopDtmf
            | CallControlKind::StopDtmfAcknowledge
            | CallControlKind::StatusEnquiry => Some(0),
            CallControlKind::HoldReject
            | CallControlKind::RetrieveReject
            | CallControlKind::StartDtmf
            | CallControlKind::StartDtmfAcknowledge
            | CallControlKind::StartDtmfReject
            | CallControlKind::Progress
            | CallControlKind::Notify
            | CallControlKind::Modify
            | CallControlKind::ModifyComplete
            | CallControlKind::Facility => Some(1),
            CallControlKind::Status | CallControlKind::ModifyReject => Some(2),
            _ => None,
        };
        if matches!(self.ies.last(), Some(CallControlIe::CodesetShift(_))) {
            return true;
        }
        if expected.is_some_and(|count| {
            self.ies
                .iter()
                .filter(|ie| {
                    !matches!(ie, CallControlIe::CodesetShift(_))
                        && !(matches!(
                            self.kind,
                            CallControlKind::Modify | CallControlKind::ModifyComplete
                        ) && matches!(ie, CallControlIe::ReverseCallSetupDirection))
                        && !(self.kind == CallControlKind::Status
                            && matches!(ie, CallControlIe::AuxiliaryStates(_)))
                        && !(self.kind == CallControlKind::Facility
                            && matches!(ie, CallControlIe::SsVersion(_)))
                })
                .count()
                != count
        }) {
            return true;
        }
        self.ies.iter().any(|ie| {
            matches!(
                ie,
                CallControlIe::Opaque { .. } | CallControlIe::SingleOctet { .. } | CallControlIe::ShiftedElement(_)
            ) || matches!(ie, CallControlIe::Cause(cause) if cause.has_undecoded_elements())
                || matches!(ie, CallControlIe::Facility { octets } if crate::supplementary::FacilityComponents::parse(octets).has_undecoded_elements())
                || matches!(ie, CallControlIe::CodesetShift(fields) if fields.has_undecoded_elements())
                || matches!(ie, CallControlIe::Notification(indicator) if indicator.has_undecoded_elements())
                || matches!(ie, CallControlIe::Signal { value } if !GsmSignal::from_wire(*value).is_defined())
                || matches!(ie, CallControlIe::Keypad { value } if !is_dtmf_digit(*value))
                || matches!(ie, CallControlIe::CallState { coding_standard, .. } if *coding_standard != GSM_STATE_CODING)
                || matches!(ie, CallControlIe::Progress { octets, coding_standard, .. }
                    if octets.len() != 2 || *coding_standard != STANDARDIZED_CODING
                        || octets.iter().any(|octet| octet & EXTENSION == 0)
                        || octets[0] & PROGRESS_SPARE != 0)
                || matches!(ie, CallControlIe::UserUser(value) if value.has_undecoded_elements() || value.information().len() > user_user::MAX_CALL_INFORMATION_OCTETS)
                || matches!(ie, CallControlIe::AuxiliaryStates(value) if value.has_undecoded_elements())
                || matches!(ie, CallControlIe::Capabilities(value) if value.has_undecoded_elements())
                || matches!(ie, CallControlIe::SsVersion(value) if value.has_undecoded_elements())
                || matches!(ie, CallControlIe::MoreData)
                || matches!(ie, CallControlIe::BearerCapability(capability) if capability.has_undecoded_elements())
        })
    }
}

fn ss_version_allowed(kind: CallControlKind) -> bool {
    matches!(
        kind,
        CallControlKind::Alerting
            | CallControlKind::Connect
            | CallControlKind::Disconnect
            | CallControlKind::Release
            | CallControlKind::ReleaseComplete
            | CallControlKind::Facility
    )
}

fn user_user_allowed(kind: CallControlKind) -> bool {
    matches!(
        kind,
        CallControlKind::UserInformation
            | CallControlKind::Alerting
            | CallControlKind::Connect
            | CallControlKind::Disconnect
            | CallControlKind::Release
            | CallControlKind::ReleaseComplete
    )
}

fn mandatory_bearer(kind: CallControlKind) -> bool {
    matches!(
        kind,
        CallControlKind::Modify | CallControlKind::ModifyComplete | CallControlKind::ModifyReject
    )
}

fn mandatory_cause_index(kind: CallControlKind) -> Option<usize> {
    match kind {
        CallControlKind::ModifyReject => Some(1),
        CallControlKind::Disconnect
        | CallControlKind::HoldReject
        | CallControlKind::RetrieveReject
        | CallControlKind::StartDtmfReject
        | CallControlKind::Status => Some(0),
        _ => None,
    }
}

// GSM 04.08 §10.5.4.21 has two progress octets, each with an extension bit.
fn progress_indicator(value: &[u8]) -> Result<CallControlIe, L3Error> {
    let mut reader = Reader::new(value);
    let first = reader.u8()?;
    let description = reader.u8()? & VALUE_MASK;
    Ok(CallControlIe::Progress {
        coding_standard: (first & CODING_MASK) >> 5,
        location: first & LOCATION_MASK,
        description,
        octets: value.to_vec(),
    })
}

/// GSM 04.08 §§9.3.17 and 9.3.27–28 use mandatory LV fields rather than optional TLVs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticMessage {
    Progress { location: u8, description: u8 },
    Status { cause: u8, call_state: u8 },
    StatusEnquiry,
}

impl DiagnosticMessage {
    /// `ti` includes the transaction direction flag in bit 3 (GSM 04.08 §10.3.2).
    pub fn encode(self, ti: u8) -> Result<Vec<u8>, L3Error> {
        crate::encode::fits("call transaction identifier", u32::from(ti), 0x0F)?;
        let kind = match self {
            Self::Progress { .. } => CallControlKind::Progress,
            Self::Status { .. } => CallControlKind::Status,
            Self::StatusEnquiry => CallControlKind::StatusEnquiry,
        };
        let mut out = vec![
            (ti << 4) | crate::ProtocolDiscriminator::CallControl.wire(),
            kind as u8,
        ];
        match self {
            Self::Progress {
                location,
                description,
            } => {
                crate::encode::fits(
                    "progress location",
                    u32::from(location),
                    u32::from(LOCATION_MASK),
                )?;
                crate::encode::fits(
                    "progress description",
                    u32::from(description),
                    u32::from(VALUE_MASK),
                )?;
                out.extend([2, EXTENSION | location, EXTENSION | description]);
            }
            Self::Status { cause, call_state } => {
                crate::encode::fits("call cause", u32::from(cause), u32::from(VALUE_MASK))?;
                crate::encode::fits(
                    "call state",
                    u32::from(call_state),
                    u32::from(STATE_VALUE_MASK),
                )?;
                // GSM 04.08 §10.5.4.11 location 2 is the public network serving the local user.
                const NETWORK_LOCATION: u8 = 2;
                out.extend([
                    2,
                    EXTENSION | NETWORK_LOCATION,
                    EXTENSION | cause,
                    (GSM_STATE_CODING << STATE_CODING_SHIFT) | call_state,
                ]);
            }
            Self::StatusEnquiry => {}
        }
        Ok(out)
    }
}

fn is_dtmf_digit(value: u8) -> bool {
    matches!(value, b'0'..=b'9' | b'A'..=b'D' | b'*' | b'#')
}

/// GSM 04.08 §§9.3.10–12, 9.3.20–22 and 9.3.24–30 define these fixed supplementary bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplementaryMessage {
    Hold,
    HoldAcknowledge,
    HoldReject { cause: u8 },
    Retrieve,
    RetrieveAcknowledge,
    RetrieveReject { cause: u8 },
    StartDtmf { digit: u8 },
    StartDtmfAcknowledge { digit: u8 },
    StartDtmfReject { cause: u8 },
    StopDtmf,
    StopDtmfAcknowledge,
}

impl SupplementaryMessage {
    /// `ti` includes the transaction direction flag in bit 3 (GSM 04.08 §10.3.2).
    pub fn encode(self, ti: u8) -> Result<Vec<u8>, L3Error> {
        crate::encode::fits("call transaction identifier", u32::from(ti), 0x0F)?;
        let (kind, cause, digit) = match self {
            Self::Hold => (CallControlKind::Hold, None, None),
            Self::HoldAcknowledge => (CallControlKind::HoldAcknowledge, None, None),
            Self::HoldReject { cause } => (CallControlKind::HoldReject, Some(cause), None),
            Self::Retrieve => (CallControlKind::Retrieve, None, None),
            Self::RetrieveAcknowledge => (CallControlKind::RetrieveAcknowledge, None, None),
            Self::RetrieveReject { cause } => (CallControlKind::RetrieveReject, Some(cause), None),
            Self::StartDtmf { digit } => (CallControlKind::StartDtmf, None, Some(digit)),
            Self::StartDtmfAcknowledge { digit } => {
                (CallControlKind::StartDtmfAcknowledge, None, Some(digit))
            }
            Self::StartDtmfReject { cause } => {
                (CallControlKind::StartDtmfReject, Some(cause), None)
            }
            Self::StopDtmf => (CallControlKind::StopDtmf, None, None),
            Self::StopDtmfAcknowledge => (CallControlKind::StopDtmfAcknowledge, None, None),
        };
        let mut out = vec![
            (ti << 4) | crate::ProtocolDiscriminator::CallControl.wire(),
            kind as u8,
        ];
        if let Some(cause) = cause {
            crate::encode::fits("call cause", u32::from(cause), u32::from(VALUE_MASK))?;
            // GSM 04.08 §10.5.4.11 location 2 is the public network serving the local user.
            const NETWORK_LOCATION: u8 = 2;
            out.extend([2, EXTENSION | NETWORK_LOCATION, EXTENSION | cause]);
        }
        if let Some(digit) = digit {
            if !is_dtmf_digit(digit) {
                return Err(L3Error::NotEncodable {
                    field: "DTMF digit",
                    value: u32::from(digit),
                });
            }
            out.extend([IE_KEYPAD, digit]);
        }
        Ok(out)
    }
}

/// GSM 04.08 §9.3 network messages with no optional elements except the clearing cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkCallMessage {
    CallProceeding,
    Alerting,
    Connect,
    ConnectAcknowledge,
    Disconnect { cause: u8 },
    Release { cause: Option<u8> },
    ReleaseComplete { cause: Option<u8> },
}

impl NetworkCallMessage {
    /// `ti` includes the direction flag in bit 3 (GSM 04.08 §10.3.2).
    pub fn encode(self, ti: u8) -> Result<Vec<u8>, L3Error> {
        crate::encode::fits("call transaction identifier", u32::from(ti), 0x0F)?;
        let (kind, cause) = match self {
            Self::CallProceeding => (CallControlKind::CallProceeding, None),
            Self::Alerting => (CallControlKind::Alerting, None),
            Self::Connect => (CallControlKind::Connect, None),
            Self::ConnectAcknowledge => (CallControlKind::ConnectAcknowledge, None),
            Self::Disconnect { cause } => (CallControlKind::Disconnect, Some(cause)),
            Self::Release { cause } => (CallControlKind::Release, cause),
            Self::ReleaseComplete { cause } => (CallControlKind::ReleaseComplete, cause),
        };
        let mut out = vec![
            (ti << 4) | crate::header::ProtocolDiscriminator::CallControl.wire(),
            kind as u8,
        ];
        if let Some(cause) = cause {
            crate::encode::fits("call cause", u32::from(cause), u32::from(VALUE_MASK))?;
            if kind != CallControlKind::Disconnect {
                out.push(IE_CAUSE);
            }
            // GSM 04.08 §10.5.4.11 location 2 denotes the public network serving the local user.
            const NETWORK_LOCATION: u8 = 2;
            out.extend([2, EXTENSION | NETWORK_LOCATION, EXTENSION | cause]);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_encoders_preserve_mandatory_and_optional_element_order_and_sequence_bits() {
        let fixtures = [
            vec![0x01],
            vec![0x02],
            vec![0x08, 4, 1, 0x80],
            vec![0x07],
            vec![0x0F],
            vec![0x25, 2, 0x82, 0x90, 0x1C, 2, 0xAA, 0xBB],
            vec![0x2D, 8, 2, 0x82, 0x90, 8, 2, 0xE2, 0x91],
            vec![0x2A, 8, 2, 0x82, 0x90],
            vec![0x18],
            vec![0x19],
            vec![0x1A, 2, 0x82, 0x90],
            vec![0x1C],
            vec![0x1D],
            vec![0x1E, 2, 0x82, 0x90],
            vec![0x35, 0x2C, b'5'],
            vec![0x36, 0x2C, b'5'],
            vec![0x37, 2, 0x82, 0x90],
            vec![0x31],
            vec![0x32],
            vec![0x03, 2, 0x82, 0x88],
            vec![0x3D, 5, 0xE2, 0xE6, b'3', b'0', b'8', 0xC1],
            vec![0x34],
            vec![0x01, 0x34, 0x40, 0x1E, 2, 0x82, 0x88, 0xA1, 0x7E, 1, 0xAB],
        ];
        for fixture in fixtures {
            let parsed = CallControl::parse(fixture[0], &fixture[1..])
                .unwrap()
                .unwrap();
            for ti in 0..=TI_MASK {
                for sequence in [false, true] {
                    let raw = parsed.encode(ti, sequence).unwrap();
                    assert_eq!(raw[0], (ti << TI_SHIFT) | 3);
                    assert_eq!(raw[1], fixture[0] | if sequence { SEQUENCE_BIT } else { 0 });
                    assert_eq!(raw[2..], fixture[1..]);
                }
            }
        }
        let mut parsed = CallControl::parse(0x25, &[2, 0x82, 0x90]).unwrap().unwrap();
        assert!(parsed.encode(TI_MASK + 1, false).is_err());
        parsed.ies.clear();
        assert!(parsed.encode(0, false).is_err());
        parsed.ies.push(CallControlIe::CallState {
            coding_standard: 0,
            value: 0,
        });
        assert!(parsed.encode(0, false).is_err());
    }

    #[test]
    fn network_call_clearing_uses_lv_for_disconnect_and_tlv_for_release() {
        let disconnect = NetworkCallMessage::Disconnect { cause: 16 }
            .encode(8)
            .unwrap();
        let release = NetworkCallMessage::Release { cause: Some(16) }
            .encode(8)
            .unwrap();
        assert_eq!(disconnect, [0x83, 0x25, 2, 0x82, 0x90]);
        assert_eq!(release, [0x83, 0x2D, IE_CAUSE, 2, 0x82, 0x90]);
        for raw in [&disconnect, &release] {
            assert!(matches!(
                crate::DcchL3Message::parse(raw).unwrap().body,
                crate::DcchL3Body::CallControl(_)
            ));
        }
        assert!(
            NetworkCallMessage::Disconnect { cause: 128 }
                .encode(0)
                .is_err()
        );
        assert!(NetworkCallMessage::Connect.encode(16).is_err());
    }

    #[test]
    fn disconnect_reads_mandatory_cause_and_release_reads_tagged_cause() {
        for (message_type, body) in [
            (0x25, vec![2, 0x80, 0x90]),
            (0x2D, vec![IE_CAUSE, 2, 0x80, 0x90]),
        ] {
            let message = CallControl::parse(message_type, &body).unwrap().unwrap();
            let CallControlIe::Cause(cause) = &message.ies[0] else {
                panic!("cause expected")
            };
            assert_eq!(
                (cause.coding_standard, cause.location, cause.value),
                (0, 0, 16)
            );
            assert!(!message.has_undecoded_elements());
        }
    }

    #[test]
    fn cause_recommendation_does_not_replace_cause_and_diagnostics_are_retained() {
        let cause = CallCause::parse(&[0x02, 0x80, 0x95, 0x01, 0x02]).unwrap();
        assert_eq!(
            (cause.location, cause.recommendation, cause.value),
            (2, Some(0), 21)
        );
        assert_eq!(cause.diagnostics, [1, 2]);
        assert_eq!(cause.octets, [0x02, 0x80, 0x95, 0x01, 0x02]);
    }

    #[test]
    fn truncated_cause_and_optional_elements_fail_without_panicking() {
        for body in [
            vec![],
            vec![0],
            vec![1, 0x80],
            vec![3, 0x80, 0x90],
            vec![2, 0x80, 0x90, IE_SIGNAL],
            vec![2, 0x80, 0x90, IE_PROGRESS, 1, 0x80],
        ] {
            assert!(CallControl::parse(0x25, &body).is_err(), "{body:02X?}");
        }
    }

    #[test]
    fn unknown_elements_are_retained_and_marked_partial() {
        let message = CallControl::parse(0x08, &[0x05, 2, 0x60, 0x02, 0xA1])
            .unwrap()
            .unwrap();
        assert_eq!(
            message.ies,
            [
                CallControlIe::Opaque {
                    iei: 5,
                    octets: vec![0x60, 2]
                },
                CallControlIe::SingleOctet { value: 0xA1 }
            ]
        );
        assert!(message.has_undecoded_elements());
    }

    #[test]
    fn alerting_progress_and_signal_decode_and_sequence_bit_is_ignored() {
        let message = CallControl::parse(0x41, &[IE_PROGRESS, 2, 0x82, 0x88, IE_SIGNAL, 0x40])
            .unwrap()
            .unwrap();
        assert_eq!(message.kind, CallControlKind::Alerting);
        assert!(matches!(
            message.ies[0],
            CallControlIe::Progress {
                location: 2,
                description: 8,
                ..
            }
        ));
        assert_eq!(message.ies[1], CallControlIe::Signal { value: 0x40 });
        assert!(message.has_undecoded_elements());
    }
    #[test]
    fn supplementary_messages_match_specification_octets_in_both_ti_directions() {
        let cases = [
            (SupplementaryMessage::Hold, vec![0x18]),
            (SupplementaryMessage::HoldAcknowledge, vec![0x19]),
            (
                SupplementaryMessage::HoldReject { cause: 29 },
                vec![0x1A, 2, 0x82, 0x9D],
            ),
            (SupplementaryMessage::Retrieve, vec![0x1C]),
            (SupplementaryMessage::RetrieveAcknowledge, vec![0x1D]),
            (
                SupplementaryMessage::RetrieveReject { cause: 29 },
                vec![0x1E, 2, 0x82, 0x9D],
            ),
            (
                SupplementaryMessage::StartDtmf { digit: b'5' },
                vec![0x35, 0x2C, 0x35],
            ),
            (
                SupplementaryMessage::StartDtmfAcknowledge { digit: b'#' },
                vec![0x36, 0x2C, 0x23],
            ),
            (
                SupplementaryMessage::StartDtmfReject { cause: 29 },
                vec![0x37, 2, 0x82, 0x9D],
            ),
            (SupplementaryMessage::StopDtmf, vec![0x31]),
            (SupplementaryMessage::StopDtmfAcknowledge, vec![0x32]),
        ];
        for ti in [0, 8, 7, 15] {
            for (message, expected) in &cases {
                let raw = message.encode(ti).unwrap();
                assert_eq!(raw[0], (ti << 4) | 3);
                assert_eq!(&raw[1..], expected);
                let parsed = crate::DcchL3Message::parse(&raw).unwrap();
                assert_eq!(parsed.ti, ti);
                let crate::DcchL3Body::CallControl(call) = parsed.body else {
                    panic!("call control expected")
                };
                assert!(!call.has_undecoded_elements());
            }
        }
    }

    #[test]
    fn dtmf_requires_its_mandatory_tv_and_reject_requires_an_untagged_cause() {
        for raw in [
            vec![3, 0x35],
            vec![3, 0x35, 0x2C],
            vec![3, 0x35, 0x34, b'5'],
            vec![3, 0x36],
            vec![3, 0x37],
            vec![3, 0x1A, 1, 0x82],
            vec![3, 0x1E, 3, 0x82, 0x9D],
        ] {
            assert!(crate::DcchL3Message::parse(&raw).is_err(), "{raw:02X?}");
        }
        assert!(
            SupplementaryMessage::StartDtmf { digit: b'X' }
                .encode(0)
                .is_err()
        );
        assert!(
            SupplementaryMessage::HoldReject { cause: 128 }
                .encode(0)
                .is_err()
        );
        assert!(SupplementaryMessage::Hold.encode(16).is_err());
        let crate::DcchL3Body::CallControl(call) =
            crate::DcchL3Message::parse(&[3, 0x35, 0x2C, b'X'])
                .unwrap()
                .body
        else {
            panic!("call expected")
        };
        assert!(call.has_undecoded_elements());
        assert_eq!(call.ies, [CallControlIe::Keypad { value: b'X' }]);
    }
    #[test]
    fn diagnostics_encode_mandatory_lv_then_state_and_decode_their_fields() {
        for (message, expected) in [
            (
                DiagnosticMessage::Progress {
                    location: 2,
                    description: 8,
                },
                vec![0x83, 0x03, 2, 0x82, 0x88],
            ),
            (
                DiagnosticMessage::Status {
                    cause: 98,
                    call_state: 10,
                },
                vec![0x83, 0x3D, 2, 0x82, 0xE2, 0xCA],
            ),
            (DiagnosticMessage::StatusEnquiry, vec![0x83, 0x34]),
        ] {
            let raw = message.encode(8).unwrap();
            assert_eq!(raw, expected);
            let crate::DcchL3Body::CallControl(call) =
                crate::DcchL3Message::parse(&raw).unwrap().body
            else {
                panic!("call expected")
            };
            assert!(!call.has_undecoded_elements());
            if call.kind == CallControlKind::Status {
                let CallControlIe::Cause(cause) = &call.ies[0] else {
                    panic!("cause expected")
                };
                assert_eq!(cause.value, 98);
                assert_eq!(
                    call.ies[1],
                    CallControlIe::CallState {
                        coding_standard: 3,
                        value: 10
                    }
                );
            }
        }
        assert!(
            DiagnosticMessage::Status {
                cause: 128,
                call_state: 10
            }
            .encode(0)
            .is_err()
        );
        assert!(
            DiagnosticMessage::Status {
                cause: 98,
                call_state: 64
            }
            .encode(0)
            .is_err()
        );
        assert!(
            DiagnosticMessage::Progress {
                location: 16,
                description: 8
            }
            .encode(0)
            .is_err()
        );
        assert!(
            DiagnosticMessage::Progress {
                location: 2,
                description: 128
            }
            .encode(0)
            .is_err()
        );
        assert!(DiagnosticMessage::StatusEnquiry.encode(16).is_err());
    }

    #[test]
    fn diagnostics_reject_missing_mandatory_fields_and_retain_unknown_extensions() {
        for raw in [
            vec![3, 3],
            vec![3, 3, 1, 0x82],
            vec![3, 0x3D],
            vec![3, 0x3D, 2, 0x82, 0xE2],
        ] {
            assert!(crate::DcchL3Message::parse(&raw).is_err());
        }
        for raw in [
            vec![3, 0x3D, 2, 0x82, 0xE2, 0xCA, 0x24, 1, 0x80],
            vec![3, 0x3D, 2, 0x82, 0xE2, 0x4A],
            vec![3, 3, 2, 0x02, 0x88],
            vec![3, 3, 3, 0x82, 0x88, 0xFF],
            vec![3, 0x34, 0xA1],
        ] {
            let crate::DcchL3Body::CallControl(call) =
                crate::DcchL3Message::parse(&raw).unwrap().body
            else {
                panic!("call expected")
            };
            assert!(call.has_undecoded_elements(), "{raw:02X?}");
        }
    }
    #[test]
    fn unsupported_call_control_type_bit_never_aliases_a_known_standard_message() {
        use crate::{DcchL3Body, DcchL3Message};
        for kind in 0..=0x3F {
            for sequence in [0, 0x40] {
                let unsupported = kind | sequence | 0x80;
                assert!(CallControl::parse(unsupported, &[0xFF]).unwrap().is_none());
                for ti in 0..=0x0F {
                    let raw = [ti << 4 | 3, unsupported, 0xFF];
                    let parsed = DcchL3Message::parse(&raw).unwrap();
                    assert_eq!(parsed.ti, ti);
                    let DcchL3Body::Unknown { octets, .. } = parsed.body else {
                        panic!("unsupported CC type decoded")
                    };
                    assert_eq!(octets, raw[2..]);
                }
            }
        }
    }

    #[test]
    fn standard_call_control_sequence_bits_and_transaction_ids_still_reencode_exactly() {
        use crate::{DcchL3Body, DcchL3Message};
        for base in [
            vec![3, 1],
            vec![3, 7],
            vec![3, 0x0F],
            vec![3, 0x18],
            vec![3, 0x34],
            vec![3, 0x25, 2, 0xE0, 0x90],
        ] {
            for sequence in [false, true] {
                for ti in 0..=0x0F {
                    let mut raw = base.clone();
                    raw[0] = ti << 4 | 3;
                    if sequence {
                        raw[1] |= 0x40;
                    }
                    let parsed = DcchL3Message::parse(&raw).unwrap();
                    let DcchL3Body::CallControl(call) = parsed.body else {
                        panic!("standard CC type")
                    };
                    assert_eq!(call.encode(ti, sequence).unwrap(), raw);
                }
            }
        }
    }
    #[test]
    fn notify_preserves_every_indicator_header_and_sequence_without_guessing_reserved_values() {
        use crate::{DcchL3Body, DcchL3Message};
        for indicator in 0..=u8::MAX {
            for ti in 0..=0x0F {
                for sequence in [false, true] {
                    let raw = [ti << 4 | 3, if sequence { 0x7E } else { 0x3E }, indicator];
                    let parsed = DcchL3Message::parse(&raw).unwrap();
                    let DcchL3Body::CallControl(call) = parsed.body else {
                        panic!("Notify must be recognized")
                    };
                    assert_eq!(call.kind, CallControlKind::Notify);
                    assert_eq!(call.kind.name(), "Notify");
                    assert_eq!(call.encode(ti, sequence).unwrap(), raw);
                    assert_eq!(
                        call.has_undecoded_elements(),
                        !matches!(indicator, 0x80..=0x82)
                    );
                    let CallControlIe::Notification(value) = call.ies[0] else {
                        panic!("mandatory indicator")
                    };
                    assert_eq!(
                        value.description,
                        match indicator & 0x7F {
                            0 => Some(NotificationDescription::UserSuspended),
                            1 => Some(NotificationDescription::UserResumed),
                            2 => Some(NotificationDescription::BearerChange),
                            _ => None,
                        }
                    );
                }
            }
        }
    }

    #[test]
    fn notify_rejects_missing_or_misplaced_indicator_and_inconsistent_projections() {
        assert!(CallControl::parse(0x3E, &[]).is_err());
        for alias in [0xBE, 0xFE] {
            assert!(CallControl::parse(alias, &[0x80]).unwrap().is_none());
        }
        let mut call = CallControl {
            kind: CallControlKind::Notify,
            ies: Vec::new(),
        };
        assert!(call.encode(0, false).is_err());
        call.ies.push(CallControlIe::Notification(
            NotificationIndicator::from_octet(0x80),
        ));
        assert_eq!(call.encode(0, false).unwrap(), [3, 0x3E, 0x80]);
        assert!(call.encode(16, false).is_err());
        call.kind = CallControlKind::Connect;
        assert!(call.encode(0, false).is_err());
        call.kind = CallControlKind::Notify;
        call.ies
            .insert(0, CallControlIe::SingleOctet { value: 0xA1 });
        assert!(call.encode(0, false).is_err());
        let mut inconsistent = NotificationIndicator::from_octet(0x80);
        inconsistent.description = Some(NotificationDescription::UserResumed);
        assert!(inconsistent.octet().is_err());
        inconsistent = NotificationIndicator::from_octet(0x80);
        inconsistent.fixed_bit_set = false;
        assert!(inconsistent.octet().is_err());
    }

    #[test]
    fn notify_keeps_opaque_extensions_partial_and_byte_exact() {
        let body = [0x82, 0x20, 3, 0x12, 0x34, 0x56, 0xA1];
        let call = CallControl::parse(0x3E, &body).unwrap().unwrap();
        assert!(call.has_undecoded_elements());
        let mut expected = vec![3, 0x3E];
        expected.extend(body);
        assert_eq!(call.encode(0, false).unwrap(), expected);
    }
    #[test]
    fn modify_family_matches_specification_mandatory_lv_layouts_with_every_header() {
        use crate::{DcchL3Body, DcchL3Message};
        for (base, kind, name) in [
            (vec![3, 0x17, 1, 0xA0], CallControlKind::Modify, "Modify"),
            (
                vec![3, 0x1F, 1, 0xA0],
                CallControlKind::ModifyComplete,
                "Modify Complete",
            ),
            (
                vec![3, 0x13, 1, 0xA0, 2, 0x82, 0x90],
                CallControlKind::ModifyReject,
                "Modify Reject",
            ),
        ] {
            for ti in 0..=15 {
                for sequence in [false, true] {
                    let mut raw = base.clone();
                    raw[0] = ti << 4 | 3;
                    raw[1] |= if sequence { 0x40 } else { 0 };
                    let DcchL3Body::CallControl(call) = DcchL3Message::parse(&raw).unwrap().body
                    else {
                        panic!("Modify")
                    };
                    assert_eq!(call.kind, kind);
                    assert_eq!(call.kind.name(), name);
                    assert!(!call.has_undecoded_elements());
                    assert!(matches!(call.ies[0], CallControlIe::BearerCapability(_)));
                    if kind == CallControlKind::ModifyReject {
                        let CallControlIe::Cause(cause) = &call.ies[1] else {
                            panic!("mandatory reject cause")
                        };
                        assert_eq!(cause.value, 16);
                    }
                    assert_eq!(call.encode(ti, sequence).unwrap(), raw);
                }
            }
        }
    }

    #[test]
    fn modify_preserves_partial_bearers_and_opaque_optional_fields_in_wire_order() {
        for message_type in [0x17, 0x1F, 0x13] {
            for bearer in [vec![0], vec![0x20, 1, 0x82], vec![0x20, 0xC0]] {
                let mut body = vec![bearer.len() as u8];
                body.extend(&bearer);
                if message_type == 0x13 {
                    body.extend([2, 0x82, 0x90]);
                }
                let call = CallControl::parse(message_type, &body).unwrap().unwrap();
                assert_eq!(call.has_undecoded_elements(), bearer != [0x20, 1, 0x82]);
                body.extend([0x7C, 2, 0x95, 0x98, 0x7D, 1, 0xAA, 0xA3]);
                let call = CallControl::parse(message_type, &body).unwrap().unwrap();
                assert!(call.has_undecoded_elements());
                let mut expected = vec![3, message_type];
                expected.extend(&body);
                assert_eq!(call.encode(0, false).unwrap(), expected);
                if message_type == 0x13 {
                    assert!(matches!(
                        call.ies.last(),
                        Some(CallControlIe::SingleOctet { value: 0xA3 })
                    ));
                } else {
                    assert!(matches!(
                        call.ies.last(),
                        Some(CallControlIe::ReverseCallSetupDirection)
                    ));
                }
            }
        }
        let raw = [1, 0xA0, 2, 0x82, 0x90, 8, 2, 0x82, 0x91];
        let call = CallControl::parse(0x13, &raw).unwrap().unwrap();
        assert_eq!(call.ies.len(), 3);
        assert_eq!(&call.encode(0, false).unwrap()[2..], raw);
    }

    #[test]
    fn modify_family_rejects_truncated_fields_type_extensions_and_misplaced_mandatory_values() {
        for message_type in [0x17, 0x1F, 0x13] {
            for body in [vec![], vec![0], vec![2, 0xA0]] {
                assert!(CallControl::parse(message_type, &body).is_err());
            }
            for alias in [message_type | 0x80, message_type | 0xC0] {
                assert!(CallControl::parse(alias, &[0xFF]).unwrap().is_none());
            }
        }
        for body in [
            vec![1, 0xA0],
            vec![1, 0xA0, 0],
            vec![1, 0xA0, 1, 0x82],
            vec![1, 0xA0, 2, 0x82],
        ] {
            assert!(CallControl::parse(0x13, &body).is_err());
        }
        let mut call = CallControl::parse(0x13, &[1, 0xA0, 2, 0x82, 0x90])
            .unwrap()
            .unwrap();
        call.ies.swap(0, 1);
        assert!(call.encode(0, false).is_err());
        call.ies.swap(0, 1);
        call.ies.pop();
        assert!(call.encode(0, false).is_err());
        call.ies.clear();
        assert!(call.encode(0, false).is_err());
    }

    #[test]
    fn modify_optional_codesets_cannot_change_the_mandatory_bearer_or_cause_namespace() {
        let body = [
            1, 0xA0, 2, 0x82, 0x90, 0x95, 0x34, 1, 0xFF, 0x98, 0x34, 0x3F,
        ];
        let call = CallControl::parse(0x13, &body).unwrap().unwrap();
        assert!(matches!(call.ies[0], CallControlIe::BearerCapability(_)));
        assert!(matches!(call.ies[1], CallControlIe::Cause(_)));
        assert!(call.has_undecoded_elements());
        assert_eq!(&call.encode(0, false).unwrap()[2..], body);
    }
    #[test]
    fn facility_mandatory_payload_reencodes_with_every_header_without_interpreting_payload_bytes() {
        use crate::{DcchL3Body, DcchL3Message};
        for payload in [vec![], vec![0x95, 0x98, 0x5E, 0xFF], vec![0xA1, 3, 2, 1, 1]] {
            for ti in 0..=15 {
                for sequence in [false, true] {
                    let mut raw = vec![
                        ti << 4 | 3,
                        if sequence { 0x7A } else { 0x3A },
                        payload.len() as u8,
                    ];
                    raw.extend(&payload);
                    let DcchL3Body::CallControl(call) = DcchL3Message::parse(&raw).unwrap().body
                    else {
                        panic!("Facility")
                    };
                    assert_eq!(call.kind, CallControlKind::Facility);
                    assert_eq!(call.kind.name(), "Facility");
                    assert_eq!(
                        call.ies,
                        [CallControlIe::Facility {
                            octets: payload.clone()
                        }]
                    );
                    assert!(call.has_undecoded_elements());
                    assert_eq!(call.encode(ti, sequence).unwrap(), raw);
                }
            }
        }
    }

    #[test]
    fn facility_tagged_payloads_reencode_in_setup_and_other_call_messages_for_every_payload_byte() {
        use crate::dcch::SetupIe;
        use crate::{DcchL3Body, DcchL3Message};
        let mut payloads = (0..=u8::MAX).map(|byte| vec![byte]).collect::<Vec<_>>();
        payloads.extend([vec![], vec![0; 127], vec![0x95; 128], vec![0xFF; 255]]);
        for payload in payloads {
            for message_type in [1, 5, 7] {
                let mut raw = vec![0xB3, message_type | 0x40, 0x1C, payload.len() as u8];
                raw.extend(&payload);
                let parsed = DcchL3Message::parse(&raw).unwrap();
                let encoded = match parsed.body {
                    DcchL3Body::Setup(setup) => {
                        assert_eq!(
                            setup.ies,
                            [SetupIe::Facility {
                                octets: payload.clone()
                            }]
                        );
                        assert!(setup.calling().is_none());
                        assert!(setup.called().is_none());
                        setup.encode_with_sequence(11, true).unwrap()
                    }
                    DcchL3Body::CallControl(call) => {
                        assert_eq!(
                            call.ies,
                            [CallControlIe::Facility {
                                octets: payload.clone()
                            }]
                        );
                        assert!(call.has_undecoded_elements());
                        call.encode(11, true).unwrap()
                    }
                    _ => panic!("call message"),
                };
                assert_eq!(encoded, raw);
            }
        }
    }

    #[test]
    fn facility_preserves_optional_fields_duplicates_and_codeset_boundaries() {
        let body = [
            2, 0x95, 0x98, 0x1C, 1, 0xFF, 0x7F, 1, 0, 0x95, 0x1C, 1, 0xAA, 0x98, 0x1C, 1, 0xBB,
        ];
        let call = CallControl::parse(0x3A, &body).unwrap().unwrap();
        let facilities = call
            .ies
            .iter()
            .filter_map(|ie| match ie {
                CallControlIe::Facility { octets } => Some(octets.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(facilities, [vec![0x95, 0x98], vec![0xFF], vec![0xBB]]);
        assert!(call.has_undecoded_elements());
        assert_eq!(&call.encode(0, false).unwrap()[2..], body);
    }

    #[test]
    fn facility_rejects_missing_or_truncated_lengths_and_inconsistent_encoder_layouts() {
        for body in [vec![], vec![1], vec![2, 0xAA], vec![0, 0x1C, 2, 0xAA]] {
            assert!(CallControl::parse(0x3A, &body).is_err());
        }
        for alias in [0xBA, 0xFA] {
            assert!(CallControl::parse(alias, &[0xFF]).unwrap().is_none());
        }
        let mut call = CallControl {
            kind: CallControlKind::Facility,
            ies: vec![],
        };
        assert!(call.encode(0, false).is_err());
        call.ies = vec![
            CallControlIe::Signal { value: 1 },
            CallControlIe::Facility { octets: vec![] },
        ];
        assert!(call.encode(0, false).is_err());
        call.ies = vec![CallControlIe::Facility {
            octets: vec![0; 256],
        }];
        assert!(call.encode(0, false).is_err());
        call.kind = CallControlKind::Connect;
        call.ies = vec![CallControlIe::Opaque {
            iei: 0x1C,
            octets: vec![],
        }];
        assert!(call.encode(0, false).is_err());
    }
    #[test]
    fn emergency_setup_preserves_optional_tagged_bearer_and_every_header() {
        use crate::{DcchL3Body, DcchL3Message};
        for body in [
            vec![],
            vec![4, 1, 0xA0],
            vec![4, 1, 0],
            vec![4, 1, 0xA0, 4, 1, 0xA0],
            vec![0x20, 1, 0x95],
        ] {
            for ti in 0..=TI_MASK {
                for sequence in [false, true] {
                    let mut raw = vec![
                        ti << TI_SHIFT | 3,
                        0x0E | if sequence { SEQUENCE_BIT } else { 0 },
                    ];
                    raw.extend(&body);
                    let DcchL3Body::CallControl(call) = DcchL3Message::parse(&raw).unwrap().body
                    else {
                        panic!("Emergency Setup")
                    };
                    assert_eq!(call.kind, CallControlKind::EmergencySetup);
                    assert_eq!(call.kind.name(), "Emergency Setup");
                    assert_eq!(
                        call.has_undecoded_elements(),
                        !body.is_empty() && body != [4, 1, 0xA0]
                    );
                    assert_eq!(call.encode(ti, sequence).unwrap(), raw);
                }
            }
        }
        for body in [&[4][..], &[4, 2, 0xA0], &[4, 0]] {
            assert!(CallControl::parse(0x0E, body).is_err());
        }
        assert!(CallControl::parse(0x8E, &[]).unwrap().is_none());
    }

    #[test]
    fn congestion_preserves_every_mandatory_octet_and_optional_cause() {
        for raw in u8::MIN..=u8::MAX {
            for cause in [false, true] {
                let mut body = vec![raw];
                if cause {
                    body.extend([8, 2, 0x82, 0x90]);
                }
                let call = CallControl::parse(0x39, &body).unwrap().unwrap();
                assert_eq!(call.kind, CallControlKind::CongestionControl);
                assert_eq!(call.has_undecoded_elements(), !matches!(raw, 0 | 15));
                for ti in 0..=TI_MASK {
                    for sequence in [false, true] {
                        let mut expected = vec![
                            ti << TI_SHIFT | 3,
                            0x39 | if sequence { SEQUENCE_BIT } else { 0 },
                        ];
                        expected.extend(&body);
                        assert_eq!(call.encode(ti, sequence).unwrap(), expected);
                    }
                }
            }
        }
        for body in [&[][..], &[0, 8], &[0, 8, 2, 0x82]] {
            assert!(CallControl::parse(0x39, body).is_err());
        }
        assert!(CallControl::parse(0xB9, &[0]).unwrap().is_none());
        let missing = CallControl {
            kind: CallControlKind::CongestionControl,
            ies: vec![],
        };
        assert!(missing.encode(0, false).is_err());
        let misplaced = CallControl {
            kind: CallControlKind::EmergencySetup,
            ies: vec![CallControlIe::Congestion(CongestionIndicator::from_octet(
                0,
            ))],
        };
        assert!(misplaced.encode(0, false).is_err());
        for body in [
            &[0, 8, 2, 0x82, 0x90, 8, 2, 0x82, 0x90][..],
            &[0, 4, 1, 0xA0],
            &[0, 0x95, 8, 2, 0x82, 0x90],
        ] {
            let call = CallControl::parse(0x39, body).unwrap().unwrap();
            assert!(call.has_undecoded_elements());
            assert_eq!(&call.encode(0, false).unwrap()[2..], body);
        }
    }
    #[test]
    fn user_information_lv_and_more_data_round_trip_for_every_header() {
        use crate::{DcchL3Body, DcchL3Message};
        for body in [
            vec![1, 4],
            vec![3, 4, b'H', b'i'],
            vec![3, 4, b'H', b'i', IE_MORE_DATA],
            vec![2, 0, 0xFF],
            vec![2, 4, 0x80],
            vec![1, 4, IE_MORE_DATA, IE_MORE_DATA],
        ] {
            for ti in 0..=TI_MASK {
                for sequence in [false, true] {
                    let mut raw = vec![
                        ti << TI_SHIFT | 3,
                        0x10 | if sequence { SEQUENCE_BIT } else { 0 },
                    ];
                    raw.extend(&body);
                    let DcchL3Body::CallControl(call) = DcchL3Message::parse(&raw).unwrap().body
                    else {
                        panic!("User Information")
                    };
                    assert_eq!(call.kind, CallControlKind::UserInformation);
                    assert_eq!(call.kind.name(), "User Information");
                    assert_eq!(
                        call.has_undecoded_elements(),
                        body[1] != 4
                            || body.contains(&0x80)
                            || body.iter().filter(|&&b| b == IE_MORE_DATA).count() > 1
                    );
                    assert_eq!(call.encode(ti, sequence).unwrap(), raw);
                }
            }
        }
        for body in [&[][..], &[0], &[2, 4]] {
            assert!(CallControl::parse(0x10, body).is_err());
        }
        assert!(CallControl::parse(0x90, &[1, 4]).unwrap().is_none());
        let missing = CallControl {
            kind: CallControlKind::UserInformation,
            ies: vec![],
        };
        assert!(missing.encode(0, false).is_err());
    }

    #[test]
    fn user_user_optional_fields_preserve_context_limits_and_codesets() {
        use crate::{DcchL3Body, DcchL3Message};
        for (kind, prefix) in [
            (0x01, vec![]),
            (0x07, vec![]),
            (0x25, vec![2, 0x82, 0x90]),
            (0x2D, vec![]),
            (0x2A, vec![]),
        ] {
            for count in [0, 32, 33, 128] {
                let mut body = prefix.clone();
                body.extend([0x7E, (count + 1) as u8, 4]);
                body.extend(vec![b'A'; count]);
                let call = CallControl::parse(kind, &body).unwrap().unwrap();
                assert_eq!(
                    call.has_undecoded_elements(),
                    count > user_user::MAX_CALL_INFORMATION_OCTETS
                );
                assert_eq!(&call.encode(0, false).unwrap()[2..], body);
            }
        }
        let raw = [3, 5, 0x7E, 3, 4, b'H', b'i'];
        let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
            panic!("Setup")
        };
        let crate::dcch::SetupIe::UserUser(value) = &setup.ies[0] else {
            panic!("User-user")
        };
        assert_eq!(value.ia5_text(), Some("Hi"));
        assert_eq!(setup.encode(0).unwrap(), raw);
        let shifted = CallControl::parse(0x01, &[0x95, 0x7E, 3, 4, b'H', b'i'])
            .unwrap()
            .unwrap();
        assert!(shifted.has_undecoded_elements());
        assert!(
            !shifted
                .ies
                .iter()
                .any(|ie| matches!(ie, CallControlIe::UserUser(_)))
        );
        assert_eq!(
            &shifted.encode(0, false).unwrap()[2..],
            &[0x95, 0x7E, 3, 4, b'H', b'i']
        );
        let unknown = CallControl::parse(0x01, &[IE_MORE_DATA]).unwrap().unwrap();
        assert!(matches!(unknown.ies[0], CallControlIe::SingleOctet { .. }));
        assert!(unknown.has_undecoded_elements());
        let oversized = CallControl {
            kind: CallControlKind::UserInformation,
            ies: vec![CallControlIe::UserUser(UserUser::new(4, vec![0; 255]))],
        };
        assert!(oversized.encode(0, false).is_err());
    }
    #[test]
    fn user_user_lengths_own_marker_bytes_and_duplicates_remain_partial() {
        let body = [5, 0, IE_MORE_DATA, 0x95, 0x7E, 0];
        let call = CallControl::parse(0x10, &body).unwrap().unwrap();
        assert_eq!(call.ies.len(), 1);
        let CallControlIe::UserUser(value) = &call.ies[0] else {
            panic!("User-user")
        };
        assert_eq!(value.information(), &[IE_MORE_DATA, 0x95, 0x7E, 0]);
        assert_eq!(&call.encode(0, false).unwrap()[2..], body);
        let duplicate = [0x7E, 2, 4, b'A', 0x7E, 2, 4, b'B'];
        let call = CallControl::parse(0x01, &duplicate).unwrap().unwrap();
        assert!(call.has_undecoded_elements());
        assert_eq!(&call.encode(0, false).unwrap()[2..], duplicate);
    }
    #[test]
    fn call_ss_versions_preserve_all_values_and_headers() {
        for kind in [0x01, 0x07, 0x25, 0x2D, 0x2A, 0x3A] {
            for version in u8::MIN..=u8::MAX {
                let mut body = if kind == 0x25 {
                    vec![2, 0x82, 0x90]
                } else {
                    vec![]
                };
                if kind != 0x3A {
                    body.push(IE_FACILITY);
                }
                body.extend([5, 0xA2, 3, 2, 1, 7, 0x7F, 1, version]);
                let call = CallControl::parse(kind, &body).unwrap().unwrap();
                assert!(matches!(call.ies.last(), Some(CallControlIe::SsVersion(_))));
                assert_eq!(call.has_undecoded_elements(), version != 0);
                for ti in 0..=TI_MASK {
                    for sequence in [false, true] {
                        let encoded = call.encode(ti, sequence).unwrap();
                        assert_eq!(encoded[0], ti << TI_SHIFT | 3);
                        assert_eq!(encoded[1], kind | if sequence { SEQUENCE_BIT } else { 0 });
                        assert_eq!(&encoded[2..], body);
                    }
                }
            }
        }
    }

    #[test]
    fn call_ss_versions_require_facility_and_keep_unknown_namespaces_opaque() {
        for body in [
            &[0x7F, 1, 0][..],
            &[0x1C, 5, 0xA2, 3, 2, 1, 7, 0x7F, 1, 0, 0x7F, 1, 0],
            &[0x1C, 5, 0xA2, 3, 2, 1, 7, 0x7F, 2, 0, 0],
        ] {
            let call = CallControl::parse(0x01, body).unwrap().unwrap();
            assert!(call.has_undecoded_elements());
            assert_eq!(&call.encode(0, false).unwrap()[2..], body);
        }
        for body in [&[0x7F, 0][..], &[0x7F, 2, 0]] {
            assert!(CallControl::parse(0x01, body).is_err());
        }
        let unknown = CallControl::parse(0x02, &[0x7F, 0]).unwrap().unwrap();
        assert!(matches!(
            unknown.ies[0],
            CallControlIe::Opaque { iei: 0x7F, .. }
        ));
        assert_eq!(&unknown.encode(0, false).unwrap()[2..], &[0x7F, 0]);
        let shifted = CallControl::parse(0x01, &[0x95, 0x7F, 1, 0])
            .unwrap()
            .unwrap();
        assert!(
            !shifted
                .ies
                .iter()
                .any(|ie| matches!(ie, CallControlIe::SsVersion(_)))
        );
        assert!(shifted.has_undecoded_elements());
        assert_eq!(&shifted.encode(0, false).unwrap()[2..], &[0x95, 0x7F, 1, 0]);
        let alias = CallControl {
            kind: CallControlKind::Alerting,
            ies: vec![CallControlIe::Opaque {
                iei: 0x7F,
                octets: vec![0],
            }],
        };
        assert!(alias.encode(0, false).is_err());
    }

    #[test]
    fn setup_ss_versions_reencode_all_values_and_sequence_bits() {
        use crate::{DcchL3Body, DcchL3Message};
        for version in u8::MIN..=u8::MAX {
            let raw = [3, 5, 0x1C, 5, 0xA2, 3, 2, 1, 7, 0x7F, 1, version];
            let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
                panic!("Setup")
            };
            let crate::dcch::SetupIe::SsVersion(indicator) = &setup.ies[1] else {
                panic!("SS version")
            };
            assert_eq!(indicator.version_octet, version);
            assert_eq!(indicator.has_undecoded_elements(), version != 0);
            for ti in 0..=TI_MASK {
                for sequence in [false, true] {
                    let mut expected = raw;
                    expected[0] = ti << TI_SHIFT | 3;
                    expected[1] |= if sequence { SEQUENCE_BIT } else { 0 };
                    assert_eq!(setup.encode_with_sequence(ti, sequence).unwrap(), expected);
                }
            }
        }
        for raw in [&[3, 5, 0x7F, 0][..], &[3, 5, 0x7F, 2, 0]] {
            assert!(DcchL3Message::parse(raw).is_err());
        }
    }
    #[test]
    fn capabilities_round_trip_in_confirmed_and_setup_with_every_header() {
        use crate::{DcchL3Body, DcchL3Message};
        for kind in [5, 8] {
            for value in u8::MIN..=u8::MAX {
                for ti in 0..=TI_MASK {
                    for sequence in [false, true] {
                        let raw = [
                            ti << TI_SHIFT | 3,
                            kind | if sequence { SEQUENCE_BIT } else { 0 },
                            0x15,
                            1,
                            value,
                        ];
                        match DcchL3Message::parse(&raw).unwrap().body {
                            DcchL3Body::CallControl(call) => {
                                let CallControlIe::Capabilities(capabilities) = &call.ies[0] else {
                                    panic!("capabilities")
                                };
                                assert_eq!(capabilities.dtmf_support_explicit(), value & 1 != 0);
                                assert_eq!(call.has_undecoded_elements(), value != 1);
                                assert_eq!(call.encode(ti, sequence).unwrap(), raw);
                            }
                            DcchL3Body::Setup(setup) => {
                                assert!(matches!(
                                    setup.ies[0],
                                    crate::dcch::SetupIe::Capabilities(_)
                                ));
                                assert_eq!(setup.encode_with_sequence(ti, sequence).unwrap(), raw);
                            }
                            _ => panic!("call message"),
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn capability_lengths_duplicates_and_codeset_boundaries_remain_explicit() {
        use crate::DcchL3Message;
        for kind in [5, 8] {
            for suffix in [&[0x15][..], &[0x15, 0], &[0x15, 2, 1]] {
                let mut raw = vec![3, kind];
                raw.extend(suffix);
                assert!(DcchL3Message::parse(&raw).is_err());
            }
        }
        for body in [
            &[0x15, 1, 1, 0x15, 1, 1][..],
            &[0x15, 2, 1, 0],
            &[0x95, 0x15, 1, 1],
        ] {
            let call = CallControl::parse(8, body).unwrap().unwrap();
            assert!(call.has_undecoded_elements());
            assert_eq!(&call.encode(0, false).unwrap()[2..], body);
        }
        let unknown = CallControl::parse(1, &[0x15, 0]).unwrap().unwrap();
        assert!(matches!(
            unknown.ies[0],
            CallControlIe::Opaque { iei: 0x15, .. }
        ));
        assert_eq!(&unknown.encode(0, false).unwrap()[2..], &[0x15, 0]);
        let alias = CallControl {
            kind: CallControlKind::CallConfirmed,
            ies: vec![CallControlIe::Opaque {
                iei: 0x15,
                octets: vec![1],
            }],
        };
        assert!(alias.encode(0, false).is_err());
        let shifted = CallControl::parse(8, &[0x95, 0x15, 1, 1]).unwrap().unwrap();
        assert!(
            !shifted
                .ies
                .iter()
                .any(|ie| matches!(ie, CallControlIe::Capabilities(_)))
        );
    }
    #[test]
    fn status_auxiliary_states_preserve_all_octets_and_headers() {
        for octet in u8::MIN..=u8::MAX {
            let body = [2, 0x82, 0x90, 0xCA, 0x24, 1, octet];
            let call = CallControl::parse(0x3D, &body).unwrap().unwrap();
            let CallControlIe::AuxiliaryStates(states) = &call.ies[2] else {
                panic!("auxiliary states")
            };
            assert_eq!(
                call.has_undecoded_elements(),
                states.has_undecoded_elements() || octet & 0x0F == 0
            );
            for ti in 0..=TI_MASK {
                for sequence in [false, true] {
                    let encoded = call.encode(ti, sequence).unwrap();
                    assert_eq!(encoded[0], ti << TI_SHIFT | 3);
                    assert_eq!(encoded[1], 0x3D | if sequence { SEQUENCE_BIT } else { 0 });
                    assert_eq!(&encoded[2..], body);
                }
            }
        }
        for state in [0xCA, 0xDA] {
            let call = CallControl::parse(0x3D, &[2, 0x82, 0x90, state, 0x24, 1, 0x88])
                .unwrap()
                .unwrap();
            assert!(!call.has_undecoded_elements());
        }
    }

    #[test]
    fn auxiliary_context_lengths_duplicates_and_codesets_do_not_hide_unknowns() {
        for body in [
            &[2, 0x82, 0x90, 0xCA, 0x24][..],
            &[2, 0x82, 0x90, 0xCA, 0x24, 0],
            &[2, 0x82, 0x90, 0xCA, 0x24, 2, 0x88],
        ] {
            assert!(CallControl::parse(0x3D, body).is_err());
        }
        for body in [
            &[2, 0x82, 0x90, 0xC0, 0x24, 1, 0x88][..],
            &[2, 0x82, 0x90, 0x0A, 0x24, 1, 0x88],
            &[2, 0x82, 0x90, 0xCA, 0x24, 2, 0x88, 0],
            &[2, 0x82, 0x90, 0xCA, 0x24, 1, 0x88, 0x24, 1, 0x88],
            &[2, 0x82, 0x90, 0xCA, 0x95, 0x24, 1, 0x88],
        ] {
            let call = CallControl::parse(0x3D, body).unwrap().unwrap();
            assert!(call.has_undecoded_elements());
            assert_eq!(&call.encode(0, false).unwrap()[2..], body);
        }
        let unknown = CallControl::parse(1, &[0x24, 0]).unwrap().unwrap();
        assert!(matches!(
            unknown.ies[0],
            CallControlIe::Opaque { iei: 0x24, .. }
        ));
        assert_eq!(&unknown.encode(0, false).unwrap()[2..], &[0x24, 0]);
        let alias = CallControl {
            kind: CallControlKind::Status,
            ies: vec![
                CallControlIe::Cause(CallCause::parse(&[0x82, 0x90]).unwrap()),
                CallControlIe::CallState {
                    coding_standard: 3,
                    value: 10,
                },
                CallControlIe::Opaque {
                    iei: 0x24,
                    octets: vec![0x88],
                },
            ],
        };
        assert!(alias.encode(0, false).is_err());
    }
    #[test]
    fn repeated_bearers_preserve_every_repeat_value_and_header() {
        use crate::{DcchL3Body, DcchL3Message};
        for kind in [2, 5, 8] {
            for value in 0xD0..=0xDF {
                for ti in 0..=TI_MASK {
                    for sequence in [false, true] {
                        let raw = [
                            ti << TI_SHIFT | 3,
                            kind | if sequence { SEQUENCE_BIT } else { 0 },
                            value,
                            4,
                            1,
                            0xA0,
                            4,
                            1,
                            0xA0,
                        ];
                        let (diagnostics, encoded) = match DcchL3Message::parse(&raw).unwrap().body
                        {
                            DcchL3Body::Setup(setup) => (
                                setup.repeat_diagnostics(),
                                setup.encode_with_sequence(ti, sequence).unwrap(),
                            ),
                            DcchL3Body::CallControl(call) => {
                                assert_eq!(
                                    call.has_undecoded_elements(),
                                    !matches!(value, 0xD1 | 0xD3)
                                );
                                (
                                    call.repeat_diagnostics().unwrap(),
                                    call.encode(ti, sequence).unwrap(),
                                )
                            }
                            _ => panic!("call message"),
                        };
                        assert_eq!(
                            diagnostics.has_undecoded_elements,
                            !matches!(value, 0xD1 | 0xD3)
                        );
                        assert_eq!(
                            diagnostics.associations,
                            [repeat::RepeatAssociation {
                                indicator_index: 0,
                                field: repeat::RepeatedFieldKind::BearerCapability,
                                first_index: 1,
                                second_index: 2
                            }]
                        );
                        assert_eq!(encoded, raw);
                    }
                }
            }
        }
    }

    #[test]
    fn repeat_markers_respect_payload_codeset_and_message_boundaries() {
        use crate::{DcchL3Body, DcchL3Message};
        let raw = [
            3, 5, 0xD1, 4, 1, 0xA0, 4, 1, 0xA0, 0xD1, 0x7C, 1, 0, 0x7C, 1, 0, 0xD1, 0x7D, 1, 0,
            0x7D, 1, 0,
        ];
        let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
            panic!("Setup")
        };
        assert_eq!(setup.repeat_diagnostics().associations.len(), 3);
        assert!(!setup.repeat_diagnostics().has_undecoded_elements);
        assert_eq!(setup.encode(0).unwrap(), raw);
        for raw in [
            vec![3, 5, 0xD1],
            vec![3, 5, 4, 1, 0xA0, 4, 1, 0xA0],
            vec![3, 5, 0xD1, 4, 1, 0xA0],
            vec![3, 5, 0xD1, 0x98, 4, 1, 0xA0, 4, 1, 0xA0],
        ] {
            let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
                panic!("Setup")
            };
            assert!(setup.repeat_diagnostics().has_undecoded_elements);
            assert_eq!(setup.encode(0).unwrap(), raw);
        }
        for raw in [vec![3, 5, 0x20, 2, 0xD1, 0xD3], vec![3, 5, 0x95, 0xD1]] {
            let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
                panic!("Setup")
            };
            assert!(
                !setup
                    .ies
                    .iter()
                    .any(|ie| matches!(ie, crate::dcch::SetupIe::Repeat(_)))
            );
            assert_eq!(setup.encode(0).unwrap(), raw);
        }
        let unknown = CallControl::parse(1, &[0xD1]).unwrap().unwrap();
        assert!(matches!(
            unknown.ies[0],
            CallControlIe::SingleOctet { value: 0xD1 }
        ));
        assert!(unknown.has_undecoded_elements());
        let alias = CallControl {
            kind: CallControlKind::CallConfirmed,
            ies: vec![CallControlIe::SingleOctet { value: 0xD1 }],
        };
        assert!(alias.encode(0, false).is_err());
    }
    #[test]
    fn reverse_call_setup_flag_round_trips_in_modify_and_complete() {
        for kind in [0x17, 0x1F] {
            let body = [1, 0xA0, 0xA3];
            let call = CallControl::parse(kind, &body).unwrap().unwrap();
            assert!(matches!(
                call.ies[1],
                CallControlIe::ReverseCallSetupDirection
            ));
            assert!(!call.has_undecoded_elements());
            for ti in 0..=TI_MASK {
                for sequence in [false, true] {
                    let encoded = call.encode(ti, sequence).unwrap();
                    assert_eq!(encoded[0], ti << TI_SHIFT | 3);
                    assert_eq!(encoded[1], kind | if sequence { SEQUENCE_BIT } else { 0 });
                    assert_eq!(&encoded[2..], body);
                }
            }
            for suffix in [&[0xA3, 0xA3][..], &[0x95, 0xA3], &[0x7C, 1, 0xA3]] {
                let mut body = vec![1, 0xA0];
                body.extend(suffix);
                let call = CallControl::parse(kind, &body).unwrap().unwrap();
                assert!(call.has_undecoded_elements());
                assert_eq!(&call.encode(0, false).unwrap()[2..], body);
                if suffix[0] != 0xA3 {
                    assert!(
                        !call
                            .ies
                            .iter()
                            .any(|ie| matches!(ie, CallControlIe::ReverseCallSetupDirection))
                    );
                }
            }
            let call = CallControl::parse(kind, &[1, 0xA3]).unwrap().unwrap();
            assert_eq!(call.ies.len(), 1);
            assert!(matches!(call.ies[0], CallControlIe::BearerCapability(_)));
        }
    }

    #[test]
    fn reverse_flag_is_not_assigned_to_reject_or_other_message_types() {
        let reject = CallControl::parse(0x13, &[1, 0xA0, 2, 0x82, 0x90, 0xA3])
            .unwrap()
            .unwrap();
        assert!(matches!(
            reject.ies[2],
            CallControlIe::SingleOctet { value: 0xA3 }
        ));
        assert!(reject.has_undecoded_elements());
        assert_eq!(
            reject.encode(0, false).unwrap(),
            [3, 0x13, 1, 0xA0, 2, 0x82, 0x90, 0xA3]
        );
        let wrong = CallControl {
            kind: CallControlKind::Alerting,
            ies: vec![CallControlIe::ReverseCallSetupDirection],
        };
        assert!(wrong.encode(0, false).is_err());
        let alias = CallControl {
            kind: CallControlKind::Modify,
            ies: vec![
                CallControlIe::BearerCapability(
                    crate::bearer::BearerCapability::parse(&[0xA0]).unwrap(),
                ),
                CallControlIe::SingleOctet { value: 0xA3 },
            ],
        };
        assert!(alias.encode(0, false).is_err());
        assert!(CallControl::parse(0x17, &[1, 0xA0, 0xA3, 0x20, 2, 0]).is_err());
    }
}
