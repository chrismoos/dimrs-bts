//! DCCH Layer 3 framing follows STD-32 §4.5.3 and GSM 04.08 §10. US MM $80/$81 retain their extension bit.

pub mod paging;
pub mod party;

mod assignment_details;
mod authentication;
pub use authentication::AuthenticationRequest;
mod mm_codec;
mod rr_codec;
mod rr_status;
pub use rr_status::RrStatus;

use serde::Serialize;

use crate::L3Error;
use crate::header::ProtocolDiscriminator;
use crate::ie::{Reader, high_nibble, low_nibble};

const NIBBLE_MASK: u8 = 0x0F;
const MESSAGE_TYPE_MASK: u8 = 0x3F;
const US_MESSAGE_TYPE_BIT: u8 = 0x80;
const CKSN_MASK: u8 = 0x07;
const CAUSE_MASK: u8 = 0x7F;
const BCD_FILLER: u8 = 0xF;
const EXTENSION_BIT: u8 = 0x80;
const CC_PD: u8 = 0x03;
const MM_SEQUENCE_BIT: u8 = 0x40;
const TMSI_IDENTITY_OCTET: u8 = 0xF4;

const MM_CM_SERVICE_ACCEPT: u8 = 0x21;
const MM_CM_SERVICE_REJECT: u8 = 0x22;
pub const MM_CM_SERVICE_REQUEST: u8 = 0x24;
const SERVICE_MO_CALL: u8 = 1;
const SERVICE_EMERGENCY_CALL: u8 = 2;
const SERVICE_SMS: u8 = 4;
const SERVICE_SUPPLEMENTARY: u8 = 8;
const MM_AUTHENTICATION_REQUEST: u8 = 0x12;
const MM_US_DISPATCH_REQUEST: u8 = 0x80;
const MM_US_DISPATCH_REPLY: u8 = 0x81;

pub const RR_CHANNEL_RELEASE: u8 = 0x0D;
pub const RR_PAGE_RESPONSE: u8 = 0x27;
const RR_ASSIGNMENT_COMMAND: u8 = 0x2E;
const RR_ASSIGNMENT_FAILURE: u8 = 0x2F;
// STD-32 §4.5.3.5 requires RR message-type bit 8 to be zero.
const RR_RESERVED_TYPE_BIT: u8 = 0x80;

const CC_SETUP: u8 = 0x05;
const CC_SEQUENCE_BIT: u8 = 0x40;

const SMS_CP_DATA: u8 = 0x01;
const SMS_CP_ACK: u8 = 0x04;
const SMS_CP_ERROR: u8 = 0x10;

const IEI_SIGNAL: u8 = 0x34;
const IEI_CLIR_SUPPRESSION: u8 = 0xA1;
const IEI_CLIR_INVOCATION: u8 = 0xA2;
const IEI_CALLING_PARTY: u8 = 0x5C;
const IEI_CALLED_PARTY: u8 = 0x5E;
const IDENTITY_TYPE_MASK: u8 = 0x07;
const TMSI_OCTETS: usize = 4;

const BCD_DIGITS: [char; 16] = [
    '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '*', '#', 'a', 'b', 'c', ' ',
];

/// CM service type (GSM 04.08 §10.5.3.3), the low nibble of the octet after CKSN.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceType {
    MobileOriginatedCall,
    EmergencyCall,
    Sms,
    SupplementaryService,
    Other(u8),
}

impl ServiceType {
    fn from_nibble(nibble: u8) -> Self {
        match nibble {
            SERVICE_MO_CALL => Self::MobileOriginatedCall,
            SERVICE_EMERGENCY_CALL => Self::EmergencyCall,
            SERVICE_SMS => Self::Sms,
            SERVICE_SUPPLEMENTARY => Self::SupplementaryService,
            other => Self::Other(other),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::MobileOriginatedCall => "MO call",
            Self::EmergencyCall => "emergency call",
            Self::Sms => "SMS",
            Self::SupplementaryService => "supplementary service",
            Self::Other(_) => "unknown",
        }
    }
}

/// RP message type (GSM 04.11 §7.3), the first octet of the RP header inside CP-DATA.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RpType {
    RpDataMobileToNetwork,
    RpDataNetworkToMobile,
    RpAckMobileToNetwork,
    RpAckNetworkToMobile,
    RpErrorMobileToNetwork,
    RpErrorNetworkToMobile,
    RpSmma,
    Other(u8),
}

impl RpType {
    fn from_octet(octet: u8) -> Self {
        match octet {
            0 => Self::RpDataMobileToNetwork,
            1 => Self::RpDataNetworkToMobile,
            2 => Self::RpAckMobileToNetwork,
            3 => Self::RpAckNetworkToMobile,
            4 => Self::RpErrorMobileToNetwork,
            5 => Self::RpErrorNetworkToMobile,
            6 => Self::RpSmma,
            other => Self::Other(other),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::RpDataMobileToNetwork => "RP-DATA (MS->N)",
            Self::RpDataNetworkToMobile => "RP-DATA (N->MS)",
            Self::RpAckMobileToNetwork => "RP-ACK (MS->N)",
            Self::RpAckNetworkToMobile => "RP-ACK (N->MS)",
            Self::RpErrorMobileToNetwork => "RP-ERROR (MS->N)",
            Self::RpErrorNetworkToMobile => "RP-ERROR (N->MS)",
            Self::RpSmma => "RP-SMMA",
            Self::Other(_) => "unknown",
        }
    }
}

/// The RP header inside a CP-DATA message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RpHeader {
    pub rp_type: RpType,
    pub mr: u8,
    /// Cause of an RP-ERROR, low 7 bits.
    pub cause: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CpData {
    pub rp: RpHeader,
    pub relay: crate::sms::RpMessage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum DcchMobileIdentity {
    Tmsi(u32),
    /// Preserves the header and one-to-four value octets (STD-32 Table 4.5.3.6-14).
    TmsiEncoded {
        tmsi: u32,
        octets: Vec<u8>,
    },
    Other {
        identity_type: u8,
        octets: Vec<u8>,
    },
}

impl DcchMobileIdentity {
    pub fn registration_identity(&self) -> Result<crate::registration::MobileIdentity, L3Error> {
        match self {
            Self::Tmsi(value) => Ok(crate::registration::MobileIdentity::Tmsi(*value)),
            Self::TmsiEncoded { tmsi, octets } => match paging::decode_identity(octets) {
                Some(crate::registration::MobileIdentity::Tmsi(value)) if value == *tmsi => {
                    Ok(crate::registration::MobileIdentity::Tmsi(value))
                }
                _ => Err(L3Error::NotEncodable {
                    field: "DCCH TMSI encoding",
                    value: octets.len() as u32,
                }),
            },
            Self::Other { octets, .. } => crate::registration::MobileIdentity::parse(octets),
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.registration_identity().is_err()
    }

    fn push_to(&self, out: &mut Vec<u8>) -> Result<(), L3Error> {
        let value = match self {
            Self::Tmsi(tmsi) => {
                let mut value = vec![TMSI_IDENTITY_OCTET];
                value.extend(tmsi.to_be_bytes());
                value
            }
            Self::TmsiEncoded { octets, .. } | Self::Other { octets, .. } => octets.clone(),
        };
        let mut encoded = Vec::new();
        crate::encode::push_length_value(&mut encoded, "DCCH mobile identity", &value)?;
        if Self::read(&mut Reader::new(&encoded))?.0 != *self {
            return Err(L3Error::NotEncodable {
                field: "DCCH mobile identity fields",
                value: value.len() as u32,
            });
        }
        out.extend(encoded);
        Ok(())
    }

    fn read(r: &mut Reader<'_>) -> Result<(Self, usize), L3Error> {
        let li = r.u8()? as usize;
        let value = r.take(li)?;
        let id = match paging::decode_identity(value) {
            Some(crate::registration::MobileIdentity::Tmsi(tmsi))
                if value.first() == Some(&TMSI_IDENTITY_OCTET)
                    && value.len() == TMSI_OCTETS + 1 =>
            {
                Self::Tmsi(tmsi)
            }
            Some(crate::registration::MobileIdentity::Tmsi(tmsi)) => Self::TmsiEncoded {
                tmsi,
                octets: value.to_vec(),
            },
            _ => Self::Other {
                identity_type: value.first().map_or(0, |o| o & IDENTITY_TYPE_MASK),
                octets: value.to_vec(),
            },
        };
        Ok((id, li))
    }
}

/// STD-32 Table 4.5.3.6-19 leaves the octets after Classmark 1 as options.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Classmark2 {
    pub mobile: crate::registration::MobileClassmark,
    pub options: Vec<u8>,
}
impl Classmark2 {
    pub fn has_undecoded_elements(&self) -> bool {
        self.mobile.has_undecoded_elements() || !self.options.is_empty()
    }

    pub(crate) fn parse(raw: &[u8]) -> Option<Self> {
        let (first, rest) = raw.split_first()?;
        Some(Self {
            mobile: crate::registration::MobileClassmark::from_octet(*first),
            options: rest.to_vec(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CmServiceRequest {
    pub cksn: u8,
    pub service: ServiceType,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub classmark2: Vec<u8>,
    pub classmark: Option<Classmark2>,
    pub mobile_identity: DcchMobileIdentity,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing_ies: Vec<u8>,
}

impl CmServiceRequest {
    pub fn has_undecoded_elements(&self) -> bool {
        self.cksn > CKSN_MASK
            || matches!(self.service, ServiceType::Other(_))
            || self.mobile_identity.has_undecoded_elements()
            || self
                .classmark
                .as_ref()
                .is_none_or(Classmark2::has_undecoded_elements)
            || !self.trailing_ies.is_empty()
    }

    pub fn encode(&self, sequence: bool) -> Result<Vec<u8>, L3Error> {
        let service = match self.service {
            ServiceType::MobileOriginatedCall => SERVICE_MO_CALL,
            ServiceType::EmergencyCall => SERVICE_EMERGENCY_CALL,
            ServiceType::Sms => SERVICE_SMS,
            ServiceType::SupplementaryService => SERVICE_SUPPLEMENTARY,
            ServiceType::Other(value) => value,
        };
        if self.cksn > NIBBLE_MASK
            || service > NIBBLE_MASK
            || ServiceType::from_nibble(service) != self.service
            || Classmark2::parse(&self.classmark2) != self.classmark
        {
            return Err(L3Error::NotEncodable {
                field: "CM service request fields",
                value: u32::from(service),
            });
        }
        let kind = MM_CM_SERVICE_REQUEST | if sequence { MM_SEQUENCE_BIT } else { 0 };
        let mut out = vec![
            ProtocolDiscriminator::MobilityManagement.wire(),
            kind,
            (self.cksn << NIBBLE_BITS) | service,
        ];
        crate::encode::push_length_value(&mut out, "mobile classmark 2", &self.classmark2)?;
        self.mobile_identity.push_to(&mut out)?;
        out.extend(&self.trailing_ies);
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PageResponse {
    /// STD-32 Table 4.5.2.1-31 does not define the mandatory option octet.
    pub option: u8,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub classmark2: Vec<u8>,
    pub classmark: Option<Classmark2>,
    pub mobile_identity: DcchMobileIdentity,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing_ies: Vec<u8>,
}

impl PageResponse {
    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        if Classmark2::parse(&self.classmark2) != self.classmark {
            return Err(L3Error::NotEncodable {
                field: "page response classmark",
                value: self.classmark2.len() as u32,
            });
        }
        let mut out = vec![
            ProtocolDiscriminator::RadioResource.wire(),
            RR_PAGE_RESPONSE,
            self.option,
        ];
        crate::encode::push_length_value(&mut out, "mobile classmark 2", &self.classmark2)?;
        self.mobile_identity.push_to(&mut out)?;
        out.extend(&self.trailing_ies);
        Ok(out)
    }
}

/// STD-32 Table 4.5.2.1-3 follows the channel descriptor with an undefined two-octet Option.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(into = "assignment_details::AssignmentCommandDetails")]
pub struct AssignmentCommand {
    /// Channel Descriptor IE octets 3-5: type nibble, 12-bit carrier, channel identifier.
    pub channel_type: u8,
    pub carrier: u16,
    pub channel_identifier: u8,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub option: Vec<u8>,
}

// GSM 04.08 §9.1.7 has a mandatory RR cause followed by optional elements.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelRelease {
    pub cause: u8,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub options: Vec<u8>,
}

impl ChannelRelease {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![
            ProtocolDiscriminator::RadioResource.wire(),
            RR_CHANNEL_RELEASE,
            self.cause,
        ];
        out.extend_from_slice(&self.options);
        out
    }
}

impl AssignmentCommand {
    pub fn channel_descriptor(&self) -> Result<crate::ie::ChannelDescriptor, L3Error> {
        let value = crate::ie::ChannelDescriptorParams {
            channel_type: crate::ie::ChannelType::from_nibble(self.channel_type),
            carrier: self.carrier,
            channel_identifier: self.channel_identifier,
        }
        .octets()?;
        crate::ie::ChannelDescriptor::read(&mut Reader::new(&value))
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.option.is_empty()
            || match self.channel_descriptor() {
                Ok(descriptor) => {
                    crate::optional_ie::channel_description_has_undecoded_elements(&descriptor)
                }
                Err(_) => true,
            }
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let channel_type = crate::encode::fits(
            "assignment channel type",
            u32::from(self.channel_type),
            crate::encode::NIBBLE_MAX,
        )?;
        let (high, low) = crate::encode::carrier_halves("assignment carrier", self.carrier)?;
        let mut octets = vec![
            crate::ProtocolDiscriminator::RadioResource.wire(),
            RR_ASSIGNMENT_COMMAND,
            crate::encode::nibbles(channel_type, high),
            low,
            self.channel_identifier,
        ];
        octets.extend_from_slice(&self.option);
        Ok(octets)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SetupIe {
    Repeat(crate::call_control::RepeatIndicator),
    ClirSuppression,
    ClirInvocation,
    Capabilities(crate::call_control::CallControlCapabilities),
    SsVersion(crate::supplementary::version::SsVersionIndicator),
    UserUser(crate::call_control::UserUser),
    Facility {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
    CodesetShift(crate::codeset::ShiftedFields),
    ShiftedElement(crate::codeset::ShiftedElement),
    BearerCapability(crate::bearer::BearerCapability),
    Signal {
        value: u8,
    },
    CallingPartyBcd {
        digits: String,
        #[serde(serialize_with = "crate::hex::serialize")]
        type_plan: Vec<u8>,
        metadata: party::PartyMetadata,
    },
    CalledPartyBcd {
        digits: String,
        #[serde(serialize_with = "crate::hex::serialize")]
        type_plan: Vec<u8>,
        metadata: party::PartyMetadata,
    },
    Other {
        iei: u8,
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
}

impl SetupIe {
    pub fn signal(&self) -> Option<crate::call_control::GsmSignal> {
        match self {
            Self::Signal { value } => Some(crate::call_control::GsmSignal::from_wire(*value)),
            _ => None,
        }
    }

    pub fn calling_party(digits: String, type_plan: Vec<u8>) -> Result<Self, L3Error> {
        let metadata = party::PartyMetadata::parse(&type_plan, party::PartyKind::Calling)?;
        Ok(Self::CallingPartyBcd {
            digits,
            type_plan,
            metadata,
        })
    }

    pub fn called_party(digits: String, type_plan: Vec<u8>) -> Result<Self, L3Error> {
        let metadata = party::PartyMetadata::parse(&type_plan, party::PartyKind::Called)?;
        Ok(Self::CalledPartyBcd {
            digits,
            type_plan,
            metadata,
        })
    }
}

/// CC Setup (type $05), with the calling and called party numbers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Setup {
    pub ies: Vec<SetupIe>,
}

impl Setup {
    pub fn repeat_diagnostics(&self) -> crate::call_control::RepeatDiagnostics {
        use crate::call_control::repeat::{
            HIGH_COMPATIBILITY_IEI, LOW_COMPATIBILITY_IEI, RepeatElement, RepeatedFieldKind,
        };
        let elements: Vec<_> = self
            .ies
            .iter()
            .map(|ie| match ie {
                SetupIe::Repeat(indicator) => RepeatElement::Indicator(*indicator),
                SetupIe::BearerCapability(_) => {
                    RepeatElement::Field(RepeatedFieldKind::BearerCapability)
                }
                SetupIe::Other {
                    iei: LOW_COMPATIBILITY_IEI,
                    ..
                } => RepeatElement::Field(RepeatedFieldKind::LowLayerCompatibility),
                SetupIe::Other {
                    iei: HIGH_COMPATIBILITY_IEI,
                    ..
                } => RepeatElement::Field(RepeatedFieldKind::HighLayerCompatibility),
                _ => RepeatElement::Other,
            })
            .collect();
        crate::call_control::repeat::analyze(&elements)
    }

    /// `ti` includes the transaction direction flag in bit 3 (GSM 04.08 §10.3.2).
    pub fn encode(&self, ti: u8) -> Result<Vec<u8>, L3Error> {
        self.encode_with_sequence(ti, false)
    }

    /// GSM 04.08 §10.4 places N(SD) in message-type bit 7.
    pub fn encode_with_sequence(&self, ti: u8, sequence: bool) -> Result<Vec<u8>, L3Error> {
        crate::encode::fits("call transaction identifier", u32::from(ti), 0x0F)?;
        let kind = CC_SETUP | if sequence { CC_SEQUENCE_BIT } else { 0 };
        let mut out = vec![(ti << NIBBLE_BITS) | CC_PD, kind];
        let mut codesets = crate::codeset::CodesetState::default();
        for (index, ie) in self.ies.iter().enumerate() {
            if !matches!(ie, SetupIe::CodesetShift(_) | SetupIe::ShiftedElement(_)) {
                codesets.encode_default()?;
            }
            match ie {
                SetupIe::CodesetShift(fields) => {
                    out.extend(codesets.encode_shift(fields, index + 1 == self.ies.len())?)
                }
                SetupIe::ShiftedElement(element) => {
                    out.extend(codesets.encode_unknown(element, index + 1 == self.ies.len())?)
                }
                SetupIe::Repeat(indicator) => out.push(indicator.wire()),
                SetupIe::ClirSuppression => out.push(IEI_CLIR_SUPPRESSION),
                SetupIe::ClirInvocation => out.push(IEI_CLIR_INVOCATION),
                SetupIe::Capabilities(value) => {
                    out.push(crate::call_control::capabilities::IEI);
                    crate::encode::push_length_value(
                        &mut out,
                        "Setup call-control capabilities",
                        &value.encode(),
                    )?;
                }
                SetupIe::SsVersion(value) => {
                    out.push(crate::supplementary::version::IEI);
                    crate::encode::push_length_value(
                        &mut out,
                        "Setup SS version",
                        &value.encode()?,
                    )?;
                }
                SetupIe::UserUser(value) => {
                    out.push(crate::call_control::user_user::IEI);
                    crate::encode::push_length_value(
                        &mut out,
                        "Setup User-user contents",
                        &value.encode(),
                    )?;
                }
                SetupIe::Facility { octets } => {
                    out.push(crate::call_control::IE_FACILITY);
                    crate::encode::push_length_value(&mut out, "Setup facility payload", octets)?;
                }
                SetupIe::BearerCapability(capability) => {
                    out.push(crate::bearer::IEI);
                    crate::encode::push_length_value(
                        &mut out,
                        "bearer capability",
                        &capability.encode()?,
                    )?;
                }
                SetupIe::Signal { value } => out.extend([IEI_SIGNAL, *value]),
                SetupIe::CallingPartyBcd {
                    digits,
                    type_plan,
                    metadata,
                }
                | SetupIe::CalledPartyBcd {
                    digits,
                    type_plan,
                    metadata,
                } => {
                    let calling = matches!(ie, SetupIe::CallingPartyBcd { .. });
                    let kind = if calling {
                        party::PartyKind::Calling
                    } else {
                        party::PartyKind::Called
                    };
                    if party::PartyMetadata::parse(type_plan, kind)? != *metadata
                        || !metadata.extension_complete
                    {
                        return Err(L3Error::NotEncodable {
                            field: "party header projections",
                            value: type_plan.len() as u32,
                        });
                    }
                    let first = *type_plan.first().ok_or(L3Error::NotEncodable {
                        field: "party type and numbering plan",
                        value: 0,
                    })?;
                    let expected = if calling && first & EXTENSION_BIT == 0 {
                        2
                    } else {
                        1
                    };
                    if type_plan.len() != expected {
                        return Err(L3Error::NotEncodable {
                            field: "party type and numbering plan length",
                            value: type_plan.len() as u32,
                        });
                    }
                    let mut value = type_plan.clone();
                    let mut nibbles = Vec::with_capacity(digits.len());
                    for digit in digits.chars() {
                        let nibble = BCD_DIGITS[..usize::from(BCD_FILLER)]
                            .iter()
                            .position(|&candidate| candidate == digit)
                            .ok_or(L3Error::NotEncodable {
                                field: "party digit",
                                value: u32::from(digit),
                            })?;
                        nibbles.push(nibble as u8);
                    }
                    for pair in nibbles.chunks(2) {
                        value.push(
                            pair[0] | (pair.get(1).copied().unwrap_or(BCD_FILLER) << NIBBLE_BITS),
                        );
                    }
                    out.push(if calling {
                        IEI_CALLING_PARTY
                    } else {
                        IEI_CALLED_PARTY
                    });
                    crate::encode::push_length_value(&mut out, "party number", &value)?;
                }
                SetupIe::Other { iei, octets } => {
                    if crate::codeset::CodesetShift::from_wire(*iei).is_some() {
                        return Err(L3Error::NotEncodable {
                            field: "Setup codeset shift requires typed fields",
                            value: u32::from(*iei),
                        });
                    }
                    out.push(*iei);
                    if iei & EXTENSION_BIT != 0 {
                        if !octets.is_empty() {
                            return Err(L3Error::NotEncodable {
                                field: "single-octet Setup element length",
                                value: octets.len() as u32,
                            });
                        }
                    } else {
                        crate::encode::push_length_value(&mut out, "Setup element", octets)?;
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn calling(&self) -> Option<&str> {
        self.ies.iter().find_map(|ie| match ie {
            SetupIe::CallingPartyBcd { digits, .. } => Some(digits.as_str()),
            _ => None,
        })
    }

    pub fn called(&self) -> Option<&str> {
        self.ies.iter().find_map(|ie| match ie {
            SetupIe::CalledPartyBcd { digits, .. } => Some(digits.as_str()),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DcchL3Message {
    pub pd: ProtocolDiscriminator,
    pub ti: u8,
    #[serde(flatten)]
    pub body: DcchL3Body,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "message", rename_all = "snake_case")]
#[non_exhaustive]
pub enum DcchL3Body {
    DispatchControl(crate::dispatch_control::DispatchControlMessage),
    PageResponse2(paging::PageResponse2),
    RadioResource(crate::radio_resource::RadioResourceMessage),
    RadioResourceStatus(RrStatus),
    /// STD-32 Table 4.5.2.1-11 has no body after the L3 header.
    GroupCallEndOfTransmission,
    PrivateCallEndOfTransmission,
    CmServiceRequest(CmServiceRequest),
    ImsiDetachIndication(crate::registration::ImsiDetachIndication),
    AuthenticationRequest(AuthenticationRequest),
    Mobility(crate::mobility::MobilityMessage),
    CmServiceAccept {
        #[serde(serialize_with = "crate::hex::serialize")]
        trailing: Vec<u8>,
    },
    CmServiceReject {
        cause: u8,
        #[serde(serialize_with = "crate::hex::serialize")]
        trailing: Vec<u8>,
    },
    /// MM type $80, US dispatch registration request (echoed).
    UsDispatchRegistrationRequest {
        #[serde(serialize_with = "crate::hex::serialize")]
        body: Vec<u8>,
    },
    /// MM type $81, US dispatch registration reply.
    UsDispatchRegistrationReply {
        #[serde(serialize_with = "crate::hex::serialize")]
        body: Vec<u8>,
    },
    PageResponse(PageResponse),
    AssignmentCommand(AssignmentCommand),
    ChannelRelease(ChannelRelease),
    AssignmentFailure {
        cause: u8,
        #[serde(serialize_with = "crate::hex::serialize")]
        trailing_ies: Vec<u8>,
    },
    Setup(Setup),
    CallControl(crate::call_control::CallControl),
    SupplementaryServices(crate::supplementary::message::SsMessage),
    CpData(CpData),
    CpAck,
    CpError {
        cause: u8,
    },
    /// Any message with a body that is not decoded, with its name and raw octets after the header.
    Unknown {
        name: String,
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
}

impl DcchL3Message {
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        if octets.is_empty() {
            return Ok(Self {
                pd: ProtocolDiscriminator::Null,
                ti: 0,
                body: DcchL3Body::Unknown {
                    name: "empty".to_string(),
                    octets: Vec::new(),
                },
            });
        }
        if octets.len() < 2 {
            return Err(L3Error::Truncated {
                at: 0,
                needed: 2,
                available: octets.len(),
            });
        }
        let first = octets[0];
        let pd = ProtocolDiscriminator::from_nibble(first);
        let ti = first >> NIBBLE_BITS;
        let mt = *octets.get(1).unwrap_or(&0);
        let body = match pd {
            ProtocolDiscriminator::DispatchCallControl => {
                match crate::dispatch_control::DispatchControlMessage::parse(mt, &octets[2..])? {
                    Some(message) => DcchL3Body::DispatchControl(message),
                    None => DcchL3Body::Unknown {
                        name: format!("PD ${:X} type ${mt:02X}", pd.wire()),
                        octets: octets[2..].to_vec(),
                    },
                }
            }
            ProtocolDiscriminator::MobilityManagement => Self::parse_mm(octets, mt)?,
            ProtocolDiscriminator::RadioResource => Self::parse_rr(octets, mt)?,
            ProtocolDiscriminator::CallControl => Self::parse_cc(octets, mt)?,
            ProtocolDiscriminator::Sms => Self::parse_sms(octets, mt)?,
            ProtocolDiscriminator::SupplementaryServices => {
                match crate::supplementary::message::SsMessage::parse(
                    mt,
                    &octets[crate::header::HEADER_OCTETS..],
                )? {
                    Some(message) => DcchL3Body::SupplementaryServices(message),
                    None => DcchL3Body::Unknown {
                        name: format!("SS type ${mt:02X}"),
                        octets: octets[crate::header::HEADER_OCTETS..].to_vec(),
                    },
                }
            }
            ProtocolDiscriminator::RadioResource2 if mt == paging::PAGE_RESPONSE_2 => {
                DcchL3Body::PageResponse2(paging::PageResponse2::parse(octets)?)
            }
            ProtocolDiscriminator::RadioResource2
                if first == ProtocolDiscriminator::RadioResource2.wire()
                    && mt == crate::private_call::END_OF_TRANSMISSION
                    && octets.len() == crate::header::HEADER_OCTETS =>
            {
                DcchL3Body::PrivateCallEndOfTransmission
            }
            ProtocolDiscriminator::RadioResource2
                if mt == RR2_GROUP_CALL_EOT && octets.len() == crate::header::HEADER_OCTETS =>
            {
                DcchL3Body::GroupCallEndOfTransmission
            }
            _ => DcchL3Body::Unknown {
                name: format!("PD ${:X} type ${mt:02X}", pd.wire()),
                octets: octets[2..].to_vec(),
            },
        };
        Ok(Self { pd, ti, body })
    }

    fn parse_mm(octets: &[u8], mt: u8) -> Result<DcchL3Body, L3Error> {
        if mt & US_MESSAGE_TYPE_BIT != 0 {
            return Ok(match mt & (US_MESSAGE_TYPE_BIT | MESSAGE_TYPE_MASK) {
                MM_US_DISPATCH_REQUEST => DcchL3Body::UsDispatchRegistrationRequest {
                    body: octets[2..].to_vec(),
                },
                MM_US_DISPATCH_REPLY => DcchL3Body::UsDispatchRegistrationReply {
                    body: octets[2..].to_vec(),
                },
                _ => DcchL3Body::Unknown {
                    name: format!("MM type ${mt:02X} (US extension)"),
                    octets: octets[2..].to_vec(),
                },
            });
        }
        if let Some(message) = crate::mobility::MobilityMessage::parse(mt, &octets[2..])? {
            return Ok(DcchL3Body::Mobility(message));
        }
        let masked = mt & MESSAGE_TYPE_MASK;
        Ok(match masked {
            crate::registration::IMSI_DETACH_INDICATION => DcchL3Body::ImsiDetachIndication(
                crate::registration::ImsiDetachIndication::parse_with_trailing(octets)?,
            ),
            MM_CM_SERVICE_REQUEST => Self::cm_service_request(octets)?,
            MM_AUTHENTICATION_REQUEST => Self::authentication_request(octets)?,
            MM_CM_SERVICE_ACCEPT => DcchL3Body::CmServiceAccept {
                trailing: octets[crate::header::HEADER_OCTETS..].to_vec(),
            },
            MM_CM_SERVICE_REJECT => {
                let mut reader = Reader::new(&octets[crate::header::HEADER_OCTETS..]);
                DcchL3Body::CmServiceReject {
                    cause: reader.u8()?,
                    trailing: reader.rest().to_vec(),
                }
            }
            _ => DcchL3Body::Unknown {
                name: format!("MM type ${mt:02X} (not GSM)"),
                octets: octets[2..].to_vec(),
            },
        })
    }

    fn cm_service_request(octets: &[u8]) -> Result<DcchL3Body, L3Error> {
        let mut r = Reader::new(octets);
        r.take(2)?;
        let service_octet = r.u8()?;
        let cksn = service_octet >> NIBBLE_BITS;
        let service = ServiceType::from_nibble(service_octet & NIBBLE_MASK);
        let classmark_len = r.u8()? as usize;
        let classmark2 = r.take(classmark_len)?.to_vec();
        let (mobile_identity, _) = DcchMobileIdentity::read(&mut r)?;
        let trailing_ies = r.rest().to_vec();
        Ok(DcchL3Body::CmServiceRequest(CmServiceRequest {
            cksn,
            service,
            classmark: Classmark2::parse(&classmark2),
            classmark2,
            mobile_identity,
            trailing_ies,
        }))
    }

    fn authentication_request(octets: &[u8]) -> Result<DcchL3Body, L3Error> {
        let mut r = Reader::new(octets);
        r.take(2)?;
        Ok(DcchL3Body::AuthenticationRequest(
            AuthenticationRequest::read(&mut r)?,
        ))
    }

    fn parse_rr(octets: &[u8], mt: u8) -> Result<DcchL3Body, L3Error> {
        if mt & RR_RESERVED_TYPE_BIT != 0 {
            return Ok(DcchL3Body::Unknown {
                name: format!("RR type ${mt:02X}"),
                octets: octets[crate::header::HEADER_OCTETS..].to_vec(),
            });
        }
        let masked = mt & MESSAGE_TYPE_MASK;
        if let Some(status) = RrStatus::parse(octets)? {
            return Ok(DcchL3Body::RadioResourceStatus(status));
        }
        if let Some(message) = crate::radio_resource::RadioResourceMessage::parse(
            masked,
            &octets[crate::header::HEADER_OCTETS..],
        )? {
            return Ok(DcchL3Body::RadioResource(message));
        }
        Ok(match masked {
            RR_CHANNEL_RELEASE => {
                let mut reader = Reader::new(octets);
                reader.take(crate::header::HEADER_OCTETS)?;
                DcchL3Body::ChannelRelease(ChannelRelease {
                    cause: reader.u8()?,
                    options: reader.rest().to_vec(),
                })
            }
            RR_PAGE_RESPONSE => Self::page_response(octets)?,
            RR_ASSIGNMENT_COMMAND => Self::assignment_command(octets)?,
            RR_ASSIGNMENT_FAILURE => {
                let mut reader = Reader::new(octets);
                reader.take(crate::header::HEADER_OCTETS)?;
                DcchL3Body::AssignmentFailure {
                    cause: reader.u8()?,
                    trailing_ies: reader.rest().to_vec(),
                }
            }
            _ => DcchL3Body::Unknown {
                name: format!("RR type ${mt:02X}"),
                octets: octets[2..].to_vec(),
            },
        })
    }

    fn page_response(octets: &[u8]) -> Result<DcchL3Body, L3Error> {
        let mut r = Reader::new(octets);
        r.take(crate::header::HEADER_OCTETS)?;
        let option = r.u8()?;
        let classmark_len = r.u8()? as usize;
        let classmark2 = r.take(classmark_len)?.to_vec();
        let (mobile_identity, _) = DcchMobileIdentity::read(&mut r)?;
        let trailing_ies = r.rest().to_vec();
        Ok(DcchL3Body::PageResponse(PageResponse {
            option,
            classmark: Classmark2::parse(&classmark2),
            classmark2,
            mobile_identity,
            trailing_ies,
        }))
    }

    fn assignment_command(octets: &[u8]) -> Result<DcchL3Body, L3Error> {
        let mut r = Reader::new(octets);
        r.take(2)?;
        let [cd0, cd1, cd2] = r.array()?;
        let option = r.rest().to_vec();
        Ok(DcchL3Body::AssignmentCommand(AssignmentCommand {
            channel_type: high_nibble(cd0),
            carrier: (u16::from(low_nibble(cd0)) << 8) | u16::from(cd1),
            channel_identifier: cd2,
            option,
        }))
    }

    fn parse_cc(octets: &[u8], mt: u8) -> Result<DcchL3Body, L3Error> {
        if mt & crate::call_control::TYPE_EXTENSION_BIT != 0 {
            return Ok(DcchL3Body::Unknown {
                name: format!("CC type ${mt:02X} (unsupported extension)"),
                octets: octets[2..].to_vec(),
            });
        }
        let masked = mt & MESSAGE_TYPE_MASK;
        Ok(match masked {
            CC_SETUP => DcchL3Body::Setup(Self::setup(octets)?),
            _ if let Some(message) = crate::call_control::CallControl::parse(mt, &octets[2..])? => {
                DcchL3Body::CallControl(message)
            }
            _ => DcchL3Body::Unknown {
                name: format!("CC type ${mt:02X}"),
                octets: octets[2..].to_vec(),
            },
        })
    }

    fn setup(octets: &[u8]) -> Result<Setup, L3Error> {
        let mut ies = Vec::new();
        let mut i = 2;
        let mut codesets = crate::codeset::CodesetState::default();
        while i < octets.len() {
            let iei = octets[i];
            if let Some(shift) = crate::codeset::CodesetShift::from_wire(iei) {
                let fields = codesets.shift(shift, &octets[i + 1..]);
                let stop = fields.has_undecoded_elements();
                ies.push(SetupIe::CodesetShift(fields));
                i += 1;
                if stop {
                    break;
                }
                continue;
            }
            if !codesets.uses_default_codeset() {
                let (element, consumed) = codesets.unknown(&octets[i..]);
                let stop = element.is_unparsed();
                i += consumed;
                ies.push(SetupIe::ShiftedElement(element));
                if stop {
                    break;
                }
                continue;
            }
            codesets.finish_element();
            if let Some(indicator) = crate::call_control::RepeatIndicator::from_wire(iei) {
                ies.push(SetupIe::Repeat(indicator));
                i += 1;
                continue;
            }
            if iei & EXTENSION_BIT != 0 {
                ies.push(match iei {
                    IEI_CLIR_SUPPRESSION => SetupIe::ClirSuppression,
                    IEI_CLIR_INVOCATION => SetupIe::ClirInvocation,
                    _ => SetupIe::Other {
                        iei,
                        octets: Vec::new(),
                    },
                });
                i += 1;
                continue;
            }
            if iei == IEI_SIGNAL {
                let Some(&value) = octets.get(i + 1) else {
                    return Err(L3Error::Truncated {
                        at: i + 1,
                        needed: 1,
                        available: octets.len().saturating_sub(i + 1),
                    });
                };
                ies.push(SetupIe::Signal { value });
                i += 2;
                continue;
            }
            let Some(&len_octet) = octets.get(i + 1) else {
                return Err(L3Error::Truncated {
                    at: i + 1,
                    needed: 1,
                    available: octets.len().saturating_sub(i + 1),
                });
            };
            let n = len_octet as usize;
            let start = i + 2;
            let end = start + n;
            if end > octets.len() {
                return Err(L3Error::Truncated {
                    at: start,
                    needed: n,
                    available: octets.len().saturating_sub(start),
                });
            }
            let ie_octets = &octets[start..end];
            match iei {
                crate::bearer::IEI => ies.push(SetupIe::BearerCapability(
                    crate::bearer::BearerCapability::parse(ie_octets)?,
                )),
                crate::call_control::IE_FACILITY => ies.push(SetupIe::Facility {
                    octets: ie_octets.to_vec(),
                }),
                crate::call_control::capabilities::IEI => ies.push(SetupIe::Capabilities(
                    crate::call_control::CallControlCapabilities::parse(ie_octets)?,
                )),
                crate::supplementary::version::IEI => ies.push(SetupIe::SsVersion(
                    crate::supplementary::version::SsVersionIndicator::parse(ie_octets)?,
                )),
                crate::call_control::user_user::IEI => ies.push(SetupIe::UserUser(
                    crate::call_control::UserUser::parse(ie_octets)?,
                )),
                IEI_CALLING_PARTY => ies.push(Self::bcd_party(ie_octets, true)?),
                IEI_CALLED_PARTY => ies.push(Self::bcd_party(ie_octets, false)?),
                _ => ies.push(SetupIe::Other {
                    iei,
                    octets: ie_octets.to_vec(),
                }),
            }
            i = end;
        }
        Ok(Setup { ies })
    }

    fn bcd_party(value: &[u8], calling: bool) -> Result<SetupIe, L3Error> {
        let mut reader = Reader::new(value);
        let first = reader.u8()?;
        // GSM 04.08 §10.5.4.9 includes presentation/screening only when octet 3 extends.
        let skip = if calling && first & EXTENSION_BIT == 0 {
            reader.u8()?;
            2
        } else {
            1
        };
        let type_plan = value[..skip].to_vec();
        let kind = if calling {
            party::PartyKind::Calling
        } else {
            party::PartyKind::Called
        };
        let metadata = party::PartyMetadata::parse(&type_plan, kind)?;
        let opaque = || SetupIe::Other {
            iei: if calling {
                IEI_CALLING_PARTY
            } else {
                IEI_CALLED_PARTY
            },
            octets: value.to_vec(),
        };
        if !metadata.extension_complete {
            return Ok(opaque());
        }
        let mut digits = String::new();
        for (index, &octet) in reader.rest().iter().enumerate() {
            let low = low_nibble(octet);
            let high = high_nibble(octet);
            if low == BCD_FILLER || (high == BCD_FILLER && index + 1 != reader.rest().len()) {
                return Ok(opaque());
            }
            digits.push(BCD_DIGITS[usize::from(low)]);
            if high != BCD_FILLER {
                digits.push(BCD_DIGITS[usize::from(high)]);
            }
        }
        Ok(if calling {
            SetupIe::CallingPartyBcd {
                digits,
                type_plan,
                metadata,
            }
        } else {
            SetupIe::CalledPartyBcd {
                digits,
                type_plan,
                metadata,
            }
        })
    }

    fn parse_sms(octets: &[u8], mt: u8) -> Result<DcchL3Body, L3Error> {
        Ok(match mt {
            SMS_CP_DATA => Self::cp_data(octets)?,
            SMS_CP_ACK => {
                crate::sms::parse(octets)?;
                DcchL3Body::CpAck
            }
            SMS_CP_ERROR => {
                let crate::sms::CpMessage::Error { cause, .. } = crate::sms::parse(octets)? else {
                    unreachable!()
                };
                DcchL3Body::CpError { cause }
            }
            _ => DcchL3Body::Unknown {
                name: format!("SMS CP type ${mt:02X}"),
                octets: octets[2..].to_vec(),
            },
        })
    }

    fn cp_data(octets: &[u8]) -> Result<DcchL3Body, L3Error> {
        let crate::sms::CpMessage::Data { rp: relay, .. } = crate::sms::parse(octets)? else {
            unreachable!()
        };
        let mut r = Reader::new(octets);
        r.take(2)?;
        let rp_len = r.u8()? as usize;
        let rp = r.take(rp_len)?;
        let rp_type = RpType::from_octet(rp.first().copied().unwrap_or(0));
        let mr = rp.get(1).copied().unwrap_or(0);
        let cause = rp
            .first()
            .filter(|&&t| matches!(t, 4 | 5))
            .and_then(|_| rp.get(3))
            .map(|&c| c & CAUSE_MASK);
        Ok(DcchL3Body::CpData(CpData {
            rp: RpHeader { rp_type, mr, cause },
            relay,
        }))
    }
}

const NIBBLE_BITS: u32 = 4;
const RR2_GROUP_CALL_EOT: u8 = 0x15;

impl DcchL3Body {
    pub fn name(&self) -> &str {
        match self {
            Self::GroupCallEndOfTransmission => "Group Call End of Transmission",
            Self::PrivateCallEndOfTransmission => "Private Call End of Transmission",
            Self::ImsiDetachIndication(_) => "IMSI Detach Indication",
            Self::CmServiceRequest(_) => "CM Service Request",
            Self::AuthenticationRequest(_) => "Authentication Request",
            Self::Mobility(message) => message.name(),
            Self::CmServiceAccept { .. } => "CM Service Accept",
            Self::CmServiceReject { .. } => "CM Service Reject",
            Self::UsDispatchRegistrationRequest { .. } => {
                "MM type $80 (US, dispatch registration request, echoed)"
            }
            Self::UsDispatchRegistrationReply { .. } => {
                "MM type $81 (US, dispatch registration reply)"
            }
            Self::RadioResource(message) => message.name(),
            Self::DispatchControl(message) => message.name(),
            Self::PageResponse(_) => "Page Response",
            Self::PageResponse2(_) => "Page Response-2",
            Self::AssignmentCommand(_) => "Assignment Command",
            Self::ChannelRelease(_) => "Channel Release",
            Self::AssignmentFailure { .. } => "Assignment Failure",
            Self::RadioResourceStatus(_) => "RR Status",
            Self::Setup(_) => "Setup",
            Self::CallControl(message) => message.kind.name(),
            Self::SupplementaryServices(message) => message.kind.name(),
            Self::CpData(_) => "CP-DATA",
            Self::CpAck => "CP-ACK",
            Self::CpError { .. } => "CP-ERROR",
            Self::Unknown { name, .. } => name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn octets(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn setup_encoder_round_trips_and_preserves_single_octet_options() {
        let raw = octets("03050401001E02E48134075C04008301105E06A15555551000");
        let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
            panic!("Setup expected")
        };
        assert_eq!(setup.encode(0).unwrap(), raw);
        let mut numbered = raw.clone();
        numbered[1] |= CC_SEQUENCE_BIT;
        assert_eq!(setup.encode_with_sequence(0, true).unwrap(), numbered);
        let raw = octets("8305A15C038121F3");
        let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
            panic!("Setup expected")
        };
        assert_eq!(setup.calling(), Some("123"));
        assert_eq!(setup.encode(8).unwrap(), raw);
        assert!(setup.encode(16).is_err());
    }

    #[test]
    fn party_metadata_and_bcd_filler_preserve_wire_values_without_guessing_invalid_digits() {
        for (raw, digits) in [
            ("03055C0400830120", Some("1002")),
            ("03055C0481A1B2F3", Some("1*2#3")),
            ("03055E038121F3", Some("123")),
            ("03055E0381F123", None),
            ("03055E02811F", None),
            ("03055C0400030120", None),
            ("03055E020121", None),
        ] {
            let raw = octets(raw);
            let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
                panic!("Setup");
            };
            assert_eq!(setup.calling().or_else(|| setup.called()), digits);
            assert_eq!(setup.encode(0).unwrap(), raw);
        }
        let mut number = SetupIe::calling_party("1002".into(), vec![0, 0x83]).unwrap();
        let SetupIe::CallingPartyBcd { metadata, .. } = &mut number else {
            panic!("number");
        };
        assert_eq!(metadata.screening, Some(party::Screening::NetworkProvided));
        metadata.presentation = Some(party::Presentation::Restricted);
        assert!(Setup { ies: vec![number] }.encode(0).is_err());
    }

    #[test]
    fn setup_with_truncated_party_number_returns_an_error_without_panicking() {
        for raw in [
            vec![3, 5, 0x5C, 0],
            vec![3, 5, 0x5C, 1, 0],
            vec![3, 5, 0x5E, 0],
        ] {
            assert!(DcchL3Message::parse(&raw).is_err());
        }
    }

    #[test]
    fn every_single_octet_message_is_truncated_without_panicking() {
        for octet in u8::MIN..=u8::MAX {
            assert!(matches!(
                DcchL3Message::parse(&[octet]),
                Err(L3Error::Truncated { .. })
            ));
        }
    }

    #[test]
    fn cm_service_request_reads_service_tmsi_and_trailing() {
        let m = DcchL3Message::parse(&octets("0524040305098005F4ABCDEF102003000440")).unwrap();
        let DcchL3Body::CmServiceRequest(r) = m.body else {
            panic!("{m:?}");
        };
        assert_eq!(r.cksn, 0);
        assert_eq!(r.service, ServiceType::Sms);
        assert_eq!(r.classmark2, [0x05, 0x09, 0x80]);
        let DcchMobileIdentity::Tmsi(tmsi) = r.mobile_identity else {
            panic!("{:?}", r.mobile_identity);
        };
        assert_eq!(tmsi, 0xABCD_EF10);
        assert_eq!(r.trailing_ies, [0x20, 0x03, 0x00, 0x04, 0x40]);
    }

    #[test]
    fn service_and_page_encoders_preserve_unknown_options_and_reject_inconsistent_fields() {
        for value in [
            "05247102050805F470000002",
            "0564710305098005F4ABCDEF102003000440",
            "06270702050805F470000001",
            "0627030305098005F4ABCDEF1120030004402103150105",
            "0627A50105030819325499",
        ] {
            let raw = octets(value);
            let decoded = DcchL3Message::parse(&raw).unwrap();
            match decoded.body {
                DcchL3Body::CmServiceRequest(request) => {
                    assert_eq!(request.encode(raw[1] & MM_SEQUENCE_BIT != 0).unwrap(), raw);
                    let mut invalid = request.clone();
                    invalid.cksn = NIBBLE_MASK + 1;
                    assert!(invalid.encode(false).is_err());
                    let mut invalid = request;
                    invalid.classmark2.push(0);
                    assert!(invalid.encode(false).is_err());
                }
                DcchL3Body::PageResponse(response) => {
                    assert_eq!(response.option, raw[2]);
                    assert_eq!(response.encode().unwrap(), raw);
                    let mut invalid = response;
                    invalid.classmark = None;
                    assert!(invalid.encode().is_err());
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn authentication_request_reads_cksn_and_rand() {
        let m = DcchL3Message::parse(&octets("051201000102030405060708090A0B0C0D0E0F")).unwrap();
        let DcchL3Body::AuthenticationRequest(a) = m.body else {
            panic!("{m:?}");
        };
        assert_eq!(a.cksn, 1);
        assert_eq!(
            a.rand,
            *b"\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D\x0E\x0F"
        );
    }

    #[test]
    fn page_response_reads_classmark_tmsi_and_trailing() {
        let m = DcchL3Message::parse(&octets("0627030305098005F4ABCDEF1120030004402103150105"))
            .unwrap();
        let DcchL3Body::PageResponse(p) = m.body else {
            panic!("{m:?}");
        };
        assert_eq!(p.classmark2, [0x05, 0x09, 0x80]);
        let DcchMobileIdentity::Tmsi(tmsi) = p.mobile_identity else {
            panic!("{:?}", p.mobile_identity);
        };
        assert_eq!(tmsi, 0xABCD_EF11);
        assert_eq!(
            p.trailing_ies,
            [0x20, 0x03, 0x00, 0x04, 0x40, 0x21, 0x03, 0x15, 0x01, 0x05]
        );
    }

    #[test]
    fn assignment_command_accepts_absent_options_and_preserves_all_optional_octets() {
        for raw in ["062E815931", "062E81593166", "062E81593166157400"] {
            let bytes = octets(raw);
            let message = DcchL3Message::parse(&bytes).unwrap();
            let DcchL3Body::AssignmentCommand(command) = message.body else {
                panic!("expected assignment command");
            };
            assert_eq!(command.option, bytes[5..]);
            assert_eq!(command.encode().unwrap(), bytes);
        }
        for raw in ["062E", "062E81", "062E8159"] {
            assert!(DcchL3Message::parse(&octets(raw)).is_err());
        }
    }

    #[test]
    fn assignment_command_reads_channel_descriptor_and_option() {
        let m = DcchL3Message::parse(&octets("062E8159316615")).unwrap();
        let DcchL3Body::AssignmentCommand(a) = m.body else {
            panic!("{m:?}");
        };
        assert_eq!(
            (a.channel_type, a.carrier, a.channel_identifier),
            (8, 345, 0x31)
        );
        assert_eq!(a.option, [0x66, 0x15]);
        assert_eq!(a.encode().unwrap(), octets("062E8159316615"));
        let mut invalid = a.clone();
        invalid.carrier = 4096;
        assert!(invalid.encode().is_err());
        invalid = a;
        invalid.channel_type = 16;
        assert!(invalid.encode().is_err());
    }

    #[test]
    fn setup_reads_calling_and_called_bcd_numbers() {
        let m = DcchL3Message::parse(&octets(
            "03050401001E02E48134075C04008301105E06A15555551000",
        ))
        .unwrap();
        let DcchL3Body::Setup(s) = m.body else {
            panic!("{m:?}");
        };
        assert_eq!(s.calling(), Some("1001"));
        assert_eq!(s.called(), Some("5555550100"));
    }

    #[test]
    fn cp_data_reads_rp_error_cause() {
        let m = DcchL3Message::parse(&octets("89010405FF0126")).unwrap();
        let DcchL3Body::CpData(d) = m.body else {
            panic!("{m:?}");
        };
        assert_eq!(d.rp.rp_type, RpType::RpErrorNetworkToMobile);
        assert_eq!((d.rp.mr, d.rp.cause), (255, Some(38)));
    }

    #[test]
    fn cp_ack_has_no_rp() {
        let m = DcchL3Message::parse(&octets("8904")).unwrap();
        assert_eq!(m.body, DcchL3Body::CpAck);
    }

    #[test]
    fn us_dispatch_registration_keeps_the_body() {
        let m = DcchL3Message::parse(&octets("05800508396110103254769864F552024F40")).unwrap();
        let DcchL3Body::UsDispatchRegistrationRequest { body } = m.body else {
            panic!("{m:?}");
        };
        assert_eq!(body, octets("0508396110103254769864F552024F40"));
    }
    #[test]
    fn assignment_failure_requires_the_rf_cause_and_preserves_extensions() {
        assert!(DcchL3Message::parse(&[6, 0x2F]).is_err());
        for cause in [0, 1, 0x80, 0xFF] {
            let message = DcchL3Message::parse(&[6, 0x2F, cause, 0x66, 0x15]).unwrap();
            assert_eq!(
                message.body,
                DcchL3Body::AssignmentFailure {
                    cause,
                    trailing_ies: vec![0x66, 0x15],
                }
            );
            assert_eq!(message.body.name(), "Assignment Failure");
        }
    }

    #[test]
    fn cm_service_and_page_responses_preserve_standard_and_short_tmsi_encodings() {
        for first in [0x04, 0xF4] {
            for count in 1..=4 {
                let mut identity = vec![first];
                identity.extend(vec![0x12; count]);
                let expected = (0..count).fold(0u32, |value, _| (value << 8) | 0x12);
                for sequence in [false, true] {
                    let mut raw = vec![
                        5,
                        if sequence { 0x64 } else { 0x24 },
                        1,
                        1,
                        3,
                        identity.len() as u8,
                    ];
                    raw.extend(&identity);
                    let DcchL3Body::CmServiceRequest(request) =
                        DcchL3Message::parse(&raw).unwrap().body
                    else {
                        panic!("CM service")
                    };
                    assert_eq!(
                        request.mobile_identity.registration_identity().unwrap(),
                        crate::registration::MobileIdentity::Tmsi(expected)
                    );
                    assert!(!request.mobile_identity.has_undecoded_elements());
                    assert_eq!(request.encode(sequence).unwrap(), raw);
                    assert_eq!(
                        matches!(request.mobile_identity, DcchMobileIdentity::Tmsi(_)),
                        first == 0xF4 && count == 4
                    );
                }
                let mut raw = vec![6, 0x27, 0, 1, 3, identity.len() as u8];
                raw.extend(&identity);
                let DcchL3Body::PageResponse(response) = DcchL3Message::parse(&raw).unwrap().body
                else {
                    panic!("page response")
                };
                assert_eq!(response.encode().unwrap(), raw);
                assert_eq!(
                    response.mobile_identity.registration_identity().unwrap(),
                    crate::registration::MobileIdentity::Tmsi(expected)
                );
            }
        }
    }

    #[test]
    fn invalid_binary_identity_headers_remain_opaque_and_do_not_invent_tmsis() {
        for identity in [
            vec![0xFC, 1, 2, 3, 4],
            vec![0x0C, 1, 2, 3, 4],
            vec![0xFD, 1, 2, 3],
            vec![0x0D, 1, 2, 3],
            vec![0x04],
            vec![0x04, 1, 2, 3, 4, 5],
        ] {
            let mut raw = vec![5, 0x24, 1, 1, 3, identity.len() as u8];
            raw.extend(&identity);
            let DcchL3Body::CmServiceRequest(request) = DcchL3Message::parse(&raw).unwrap().body
            else {
                panic!("CM service")
            };
            assert!(
                matches!(&request.mobile_identity, DcchMobileIdentity::Other { octets, .. } if octets == &identity)
            );
            assert!(request.mobile_identity.registration_identity().is_err());
            assert!(request.mobile_identity.has_undecoded_elements());
            assert_eq!(request.encode(false).unwrap(), raw);
        }
        let inconsistent = DcchMobileIdentity::TmsiEncoded {
            tmsi: 2,
            octets: vec![4, 1],
        };
        assert!(inconsistent.registration_identity().is_err());
        assert!(inconsistent.push_to(&mut Vec::new()).is_err());
    }
    #[test]
    fn unsupported_cm_service_fields_are_partial_but_preserve_their_original_encoding() {
        for (service, partial) in [(0x71, false), (0x81, true), (0x79, true)] {
            let raw = [5, 0x24, service, 1, 3, 5, 0xF4, 0x70, 0, 0, 1];
            let DcchL3Body::CmServiceRequest(request) = DcchL3Message::parse(&raw).unwrap().body
            else {
                panic!("CM service")
            };
            assert_eq!(request.has_undecoded_elements(), partial);
            assert_eq!(request.encode(false).unwrap(), raw);
        }
    }
    #[test]
    fn setup_clir_indicators_round_trip_with_every_transaction_and_sequence() {
        for iei in [IEI_CLIR_SUPPRESSION, IEI_CLIR_INVOCATION] {
            for ti in 0..=15 {
                for sequence in [false, true] {
                    let raw = [
                        ti << NIBBLE_BITS | CC_PD,
                        CC_SETUP | if sequence { CC_SEQUENCE_BIT } else { 0 },
                        iei,
                    ];
                    let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
                        panic!("Setup")
                    };
                    assert_eq!(
                        setup.ies,
                        [if iei == IEI_CLIR_SUPPRESSION {
                            SetupIe::ClirSuppression
                        } else {
                            SetupIe::ClirInvocation
                        }]
                    );
                    assert_eq!(setup.encode_with_sequence(ti, sequence).unwrap(), raw);
                }
            }
        }
    }

    #[test]
    fn clir_markers_do_not_escape_payload_or_codeset_boundaries() {
        for raw in [
            vec![3, 5, 0xA1, 0x20, 2, 0xA2, 0x95],
            vec![3, 5, 0x95, 0xA1, 0x98, 0xA2],
            vec![3, 5, 0xA1, 0xA2],
            vec![3, 5, 0xA3],
        ] {
            let DcchL3Body::Setup(setup) = DcchL3Message::parse(&raw).unwrap().body else {
                panic!("Setup")
            };
            assert_eq!(setup.encode(0).unwrap(), raw);
            match raw[2] {
                0x95 => {
                    assert!(matches!(setup.ies[1], SetupIe::ShiftedElement(_)));
                    assert!(
                        !setup
                            .ies
                            .iter()
                            .any(|ie| matches!(ie, SetupIe::ClirSuppression))
                    );
                    assert!(matches!(setup.ies[3], SetupIe::ClirInvocation));
                }
                0xA3 => assert!(matches!(setup.ies[0], SetupIe::Other { iei: 0xA3, .. })),
                _ if raw[3] == 0x20 => {
                    assert_eq!(setup.ies.len(), 2);
                    assert!(
                        matches!(&setup.ies[1], SetupIe::Other {iei: 0x20, octets} if octets == &[0xA2, 0x95])
                    );
                }
                _ => assert_eq!(
                    setup.ies,
                    [SetupIe::ClirSuppression, SetupIe::ClirInvocation]
                ),
            }
        }
        assert!(DcchL3Message::parse(&[3, 5, 0xA1, 0x20, 2, 0xA2]).is_err());
        let DcchL3Body::CallControl(call) = DcchL3Message::parse(&[3, 1, 0xA1]).unwrap().body
        else {
            panic!("Alerting")
        };
        assert!(call.has_undecoded_elements());
        assert!(matches!(
            call.ies[0],
            crate::call_control::CallControlIe::SingleOctet { value: 0xA1 }
        ));
    }
}
