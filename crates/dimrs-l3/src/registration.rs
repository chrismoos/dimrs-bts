//! MM registration layouts from STD-32 §4.5.2.2 and the US $80/$81 exchange.
//! Table 4.5.3.6-15 requires bit 4 to be zero for a binary Individual ID.

mod control_pdu;
mod identity_response_pdu;
pub use control_pdu::RegistrationControlPdu;
pub use identity_response_pdu::IdentityResponsePdu;

use serde::Serialize;

use crate::L3Error;
use crate::ie::{NetworkCode, Reader};

pub const MM_PD: u8 = 0x05;
pub const IMSI_DETACH_INDICATION: u8 = 0x01;
pub const US_REGISTRATION_REQUEST: u8 = 0x80;
pub const US_REGISTRATION_ACCEPT: u8 = 0x81;
pub const US_REGISTRATION_COMPLETE: u8 = 0x82;
pub const STD_REGISTRATION_REQUEST: u8 = 0x30;
pub const STD_REGISTRATION_ACCEPT: u8 = 0x31;
pub const STD_REGISTRATION_COMPLETE: u8 = 0x32;
// STD-32 Tables 4.5.3.5-4 and 4.5.2.2-4 define a header-only Registration Required.
pub const STD_REGISTRATION_REQUIRED: u8 = 0x34;
pub const LOCATION_UPDATE_REQUEST: u8 = 0x08;
pub const LOCATION_UPDATE_ACCEPT: u8 = 0x02;
pub const LOCATION_UPDATE_REJECT: u8 = 0x04;
pub const IDENTITY_REQUEST: u8 = 0x18;
pub const IDENTITY_RESPONSE: u8 = 0x19;
pub const TMSI_REALLOCATION_COMPLETE: u8 = 0x1B;
pub const REGISTRATION_REJECT: u8 = 0x33;
pub const US_REGISTRATION_REJECT: u8 = 0x83;
pub const IE_GROUP_ID: u8 = 0x15;
pub const IE_INDIVIDUAL_ID: u8 = 0x16;
pub const IE_MOBILE_IDENTITY: u8 = 0x17;
const ID_TYPE_MASK: u8 = 0x07;
const ID_IMSI: u8 = 1;
const ID_IMEI: u8 = 2;
const ID_TMSI: u8 = 4;
const ID_INDIVIDUAL: u8 = 5;
const ID_ODD: u8 = 0x08;
const BCD_FILLER: u8 = 0x0F;
const ID_MAX_DIGITS: usize = 15;
const HEADER_OCTETS: usize = 2;
const MM_SEQUENCE_BIT: u8 = 0x40;
const NIBBLE_BITS: u32 = 4;
const NIBBLE_MASK: u8 = 0x0F;
const ID_MAX: u32 = 0xFF_FFFF;
const TMSI_HEADER_MASK: u8 = 0x0F;
const TMSI_STANDARD_HEADER: u8 = 0x04;
const TMSI_US_HEADER: u8 = 0xF4;
const TMSI_VALUE_OCTETS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum MobileIdentity {
    Imsi(String),
    Imei(String),
    Tmsi(u32),
    TmsiEncoded {
        tmsi: u32,
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
    Individual(u32),
    IndividualEncoded {
        individual_id: u32,
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
}

impl MobileIdentity {
    pub fn parse(value: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(value);
        let first = r.u8()?;
        let kind = first & ID_TYPE_MASK;
        match kind {
            ID_TMSI
                if first & TMSI_HEADER_MASK == TMSI_STANDARD_HEADER
                    && (1..=TMSI_VALUE_OCTETS).contains(&r.rest().len()) =>
            {
                // STD-32 Table 4.5.3.6-14 permits one to four value octets. §4.5.3.6(A) ignores gray spare bits.
                let mut padded = [0; TMSI_VALUE_OCTETS];
                padded[TMSI_VALUE_OCTETS - r.rest().len()..].copy_from_slice(r.rest());
                let tmsi = u32::from_be_bytes(padded);
                Ok(
                    if first == TMSI_US_HEADER && r.rest().len() == TMSI_VALUE_OCTETS {
                        Self::Tmsi(tmsi)
                    } else {
                        Self::TmsiEncoded {
                            tmsi,
                            octets: value.to_vec(),
                        }
                    },
                )
            }
            ID_INDIVIDUAL if value.len() == 4 && first & ID_ODD == 0 => {
                // STD-32 Table 4.5.3.6-15 fixes the binary value at three octets.
                let individual_id = r.u24()?;
                Ok(if first == ID_INDIVIDUAL {
                    Self::Individual(individual_id)
                } else {
                    Self::IndividualEncoded {
                        individual_id,
                        octets: value.to_vec(),
                    }
                })
            }
            ID_IMSI | ID_IMEI => {
                let mut digits = String::new();
                let mut nibbles = vec![first >> NIBBLE_BITS];
                for octet in r.rest() {
                    nibbles.extend([octet & NIBBLE_MASK, octet >> NIBBLE_BITS]);
                }
                let odd = first & ID_ODD != 0;
                if !odd && nibbles.pop() != Some(BCD_FILLER) {
                    return Err(L3Error::NotEncodable {
                        field: "mobile identity filler",
                        value: u32::from(first),
                    });
                }
                if nibbles.is_empty()
                    || nibbles.len() > ID_MAX_DIGITS
                    || (kind == ID_IMEI && nibbles.len() != ID_MAX_DIGITS)
                {
                    return Err(L3Error::NotEncodable {
                        field: "mobile identity digits",
                        value: nibbles.len() as u32,
                    });
                }
                for digit in nibbles {
                    if digit > 9 {
                        return Err(L3Error::NotEncodable {
                            field: "mobile identity BCD",
                            value: u32::from(digit),
                        });
                    }
                    digits.push(char::from(b'0' + digit));
                }
                Ok(if kind == ID_IMSI {
                    Self::Imsi(digits)
                } else {
                    Self::Imei(digits)
                })
            }
            _ => Err(L3Error::NotEncodable {
                field: "mobile identity type or length",
                value: u32::from(kind),
            }),
        }
    }
    pub fn tmsi(&self) -> Option<u32> {
        match self {
            Self::Tmsi(value) | Self::TmsiEncoded { tmsi: value, .. } => Some(*value),
            _ => None,
        }
    }

    pub fn individual_id(&self) -> Option<u32> {
        match self {
            Self::Individual(value)
            | Self::IndividualEncoded {
                individual_id: value,
                ..
            } => Some(*value),
            _ => None,
        }
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let (kind, digits) = match self {
            Self::Tmsi(value) => {
                let mut out = vec![0xF0 | ID_TMSI];
                out.extend(value.to_be_bytes());
                return Ok(out);
            }
            Self::TmsiEncoded { octets, .. } | Self::IndividualEncoded { octets, .. } => {
                if Self::parse(octets)? != *self {
                    return Err(L3Error::NotEncodable {
                        field: "mobile identity wire fields",
                        value: octets.len() as u32,
                    });
                }
                return Ok(octets.clone());
            }
            Self::Individual(value) => {
                crate::encode::fits("individual ID", *value, ID_MAX)?;
                let mut out = vec![ID_INDIVIDUAL];
                out.extend(&value.to_be_bytes()[1..]);
                return Ok(out);
            }
            Self::Imsi(digits) => (ID_IMSI, digits),
            Self::Imei(digits) => (ID_IMEI, digits),
        };
        if digits.is_empty()
            || digits.len() > ID_MAX_DIGITS
            || !digits.bytes().all(|b| b.is_ascii_digit())
            || (kind == ID_IMEI && digits.len() != ID_MAX_DIGITS)
        {
            return Err(L3Error::NotEncodable {
                field: "mobile identity digits",
                value: digits.len() as u32,
            });
        }
        let odd = !digits.len().is_multiple_of(2);
        let mut bytes = digits.bytes();
        let first = bytes.next().expect("identity is nonempty");
        let mut out = vec![((first - b'0') << NIBBLE_BITS) | if odd { ID_ODD } else { 0 } | kind];
        while let Some(low) = bytes.next() {
            let high = bytes.next().map_or(BCD_FILLER, |b| b - b'0');
            out.push((low - b'0') | (high << NIBBLE_BITS));
        }
        Ok(out)
    }
}

/// STD-32 Tables 4.5.3.6-16 through 4.5.3.6-18.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MobileClassmark {
    pub revision_level: u8,
    pub rf_power_capability: u8,
    pub max_tx_milliwatts: Option<u32>,
    pub reserved_bits: u8,
}
impl MobileClassmark {
    pub fn has_undecoded_elements(&self) -> bool {
        const REVISION_0: u8 = 0;
        self.revision_level != REVISION_0
            || self.reserved_bits != 0
            || self.max_tx_milliwatts.is_none()
    }

    pub fn octet(&self) -> Result<u8, L3Error> {
        const REVISION_SHIFT: u32 = 5;
        const THREE_BIT_MAX: u32 = 0x07;
        const RESERVED_MASK: u8 = 0x18;
        crate::encode::fits(
            "classmark revision",
            u32::from(self.revision_level),
            THREE_BIT_MAX,
        )?;
        crate::encode::fits(
            "classmark power code",
            u32::from(self.rf_power_capability),
            THREE_BIT_MAX,
        )?;
        if self.reserved_bits & !RESERVED_MASK != 0 {
            return Err(L3Error::NotEncodable {
                field: "classmark reserved bits",
                value: u32::from(self.reserved_bits),
            });
        }
        let value =
            (self.revision_level << REVISION_SHIFT) | self.reserved_bits | self.rf_power_capability;
        if Self::from_octet(value) != *self {
            return Err(L3Error::NotEncodable {
                field: "classmark power projection",
                value: u32::from(value),
            });
        }
        Ok(value)
    }

    pub fn from_octet(value: u8) -> Self {
        const POWER_MASK: u8 = 0x07;
        const RESERVED_MASK: u8 = 0x18;
        let power = value & POWER_MASK;
        let max_tx_milliwatts = match power {
            0 => Some(20_000),
            1 => Some(10_000),
            2 => Some(5_000),
            3 => Some(2_000),
            4 => Some(1_000),
            5 => Some(500),
            _ => None,
        };
        Self {
            revision_level: value >> 5,
            rf_power_capability: power,
            max_tx_milliwatts,
            reserved_bits: value & RESERVED_MASK,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DispatchRequest {
    pub us_format: bool,
    pub classmark1: u8,
    pub classmark: MobileClassmark,
    pub identity: MobileIdentity,
    pub options: Vec<u8>,
}

impl DispatchRequest {
    pub fn has_undecoded_elements(&self) -> bool {
        self.classmark.has_undecoded_elements() || !self.options.is_empty()
    }

    /// `sequence` is the uplink MM N(S) bit in header octet 2.
    pub fn encode(&self, sequence: bool) -> Result<Vec<u8>, L3Error> {
        if self.classmark != MobileClassmark::from_octet(self.classmark1) {
            return Err(L3Error::NotEncodable {
                field: "dispatch classmark fields",
                value: u32::from(self.classmark1),
            });
        }
        let kind = if self.us_format {
            US_REGISTRATION_REQUEST
        } else {
            STD_REGISTRATION_REQUEST
        };
        let mut out = vec![MM_PD, sequence_type(kind, sequence), self.classmark1];
        push_identity(&mut out, &self.identity)?;
        out.extend(&self.options);
        Ok(out)
    }

    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(raw);
        let pd = r.u8()?;
        let mt = r.u8()? & !MM_SEQUENCE_BIT;
        if pd & NIBBLE_MASK != MM_PD
            || ![US_REGISTRATION_REQUEST, STD_REGISTRATION_REQUEST].contains(&mt)
        {
            return Err(L3Error::NotEncodable {
                field: "registration message type",
                value: u32::from(mt),
            });
        }
        let classmark1 = r.u8()?;
        let identity = MobileIdentity::parse(r.length_value()?)?;
        Ok(Self {
            us_format: mt == US_REGISTRATION_REQUEST,
            classmark1,
            classmark: MobileClassmark::from_octet(classmark1),
            identity,
            options: r.rest().to_vec(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DispatchAccept {
    pub us_format: bool,
    pub network: NetworkCode,
    pub location_area: u16,
    pub groups: Vec<u32>,
    pub individual_id: Option<u32>,
    pub trailing: Vec<u8>,
}

impl DispatchAccept {
    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(raw);
        let pd = r.u8()?;
        let mt = r.u8()? & !MM_SEQUENCE_BIT;
        if pd & NIBBLE_MASK != MM_PD
            || ![US_REGISTRATION_ACCEPT, STD_REGISTRATION_ACCEPT].contains(&mt)
        {
            return Err(L3Error::NotEncodable {
                field: "registration accept type",
                value: u32::from(mt),
            });
        }
        let network = NetworkCode::from_octets(r.array()?);
        let location_area = r.u16()?;
        let mut groups = Vec::new();
        let mut individual_id = None;
        while let Some(iei) = r.peek() {
            match iei {
                IE_GROUP_ID => {
                    r.u8()?;
                    groups.push(r.u24()?);
                }
                IE_INDIVIDUAL_ID => {
                    r.u8()?;
                    individual_id = Some(r.u24()?);
                }
                _ => break,
            }
        }
        Ok(Self {
            us_format: mt == US_REGISTRATION_ACCEPT,
            network,
            location_area,
            groups,
            individual_id,
            trailing: r.rest().to_vec(),
        })
    }
    pub fn optional_elements(&self) -> Result<Vec<crate::mm_optional::MmOptionalIe>, L3Error> {
        crate::mm_optional::parse(&self.trailing)
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = vec![
            MM_PD,
            if self.us_format {
                US_REGISTRATION_ACCEPT
            } else {
                STD_REGISTRATION_ACCEPT
            },
        ];
        out.extend(self.network.octets);
        out.extend(self.location_area.to_be_bytes());
        for group in &self.groups {
            crate::encode::fits("group ID", *group, ID_MAX)?;
            out.push(IE_GROUP_ID);
            out.extend(&group.to_be_bytes()[1..]);
        }
        if let Some(id) = self.individual_id {
            crate::encode::fits("individual ID", id, ID_MAX)?;
            out.push(IE_INDIVIDUAL_ID);
            out.extend(&id.to_be_bytes()[1..]);
        }
        out.extend(&self.trailing);
        Ok(out)
    }
}

/// TS 24.008 §9.2.12.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ImsiDetachIndication {
    pub classmark: MobileClassmark,
    pub identity: MobileIdentity,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}
impl ImsiDetachIndication {
    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let parsed = Self::parse_with_trailing(raw)?;
        if !parsed.trailing.is_empty() {
            return Err(L3Error::NotEncodable {
                field: "IMSI detach trailing bytes",
                value: parsed.trailing.len() as u32,
            });
        }
        Ok(parsed)
    }

    /// GSM 04.08 §9.2.12 defines the mandatory fields. Additional bytes remain uninterpreted.
    pub fn parse_with_trailing(raw: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(raw);
        r.take(HEADER_OCTETS)?;
        if mm_type(raw) != Some(IMSI_DETACH_INDICATION) {
            return Err(L3Error::NotEncodable {
                field: "IMSI detach message type",
                value: u32::from(raw[1]),
            });
        }
        let classmark = MobileClassmark::from_octet(r.u8()?);
        let identity = MobileIdentity::parse(r.length_value()?)?;
        Ok(Self {
            classmark,
            identity,
            trailing: r.rest().to_vec(),
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.classmark.has_undecoded_elements() || !self.trailing.is_empty()
    }

    /// `sequence` is the uplink MM N(S) bit in header octet 2.
    pub fn encode(&self, sequence: bool) -> Result<Vec<u8>, L3Error> {
        let mut out = vec![
            MM_PD,
            IMSI_DETACH_INDICATION | if sequence { MM_SEQUENCE_BIT } else { 0 },
            self.classmark.octet()?,
        ];
        crate::encode::push_length_value(
            &mut out,
            "detach mobile identity",
            &self.identity.encode()?,
        )?;
        out.extend(&self.trailing);
        Ok(out)
    }
}

/// TS 24.008 §9.2.15 and §10.5.3.5.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocationUpdateFlags {
    pub ciphering_key_sequence: u8,
    pub follow_on_request: bool,
    pub update_type: LocationUpdateType,
    pub reserved_bits: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LocationUpdateType {
    Normal,
    Periodic,
    ImsiAttach,
    Reserved,
}
impl LocationUpdateFlags {
    pub fn has_undecoded_elements(&self) -> bool {
        self.reserved_bits != 0 || self.update_type == LocationUpdateType::Reserved
    }

    fn from_octet(value: u8) -> Self {
        const KEY_MASK: u8 = 0x07;
        const FOLLOW_ON: u8 = 0x08;
        const TYPE_MASK: u8 = 0x03;
        const RESERVED_MASK: u8 = 0x84;
        Self {
            ciphering_key_sequence: (value >> NIBBLE_BITS) & KEY_MASK,
            follow_on_request: value & FOLLOW_ON != 0,
            update_type: match value & TYPE_MASK {
                0 => LocationUpdateType::Normal,
                1 => LocationUpdateType::Periodic,
                2 => LocationUpdateType::ImsiAttach,
                _ => LocationUpdateType::Reserved,
            },
            reserved_bits: value & RESERVED_MASK,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocationUpdateRequest {
    pub update_type_cksn: u8,
    pub update: LocationUpdateFlags,
    pub network: NetworkCode,
    pub location_area: u16,
    pub classmark1: u8,
    pub classmark: MobileClassmark,
    pub identity: MobileIdentity,
    pub options: Vec<u8>,
}
impl LocationUpdateRequest {
    pub fn has_undecoded_elements(&self) -> bool {
        self.update.has_undecoded_elements()
            || self.network.has_undecoded_elements()
            || self.classmark.has_undecoded_elements()
            || !self.options.is_empty()
    }

    /// `sequence` is the uplink MM N(S) bit in header octet 2.
    pub fn encode(&self, sequence: bool) -> Result<Vec<u8>, L3Error> {
        if self.classmark != MobileClassmark::from_octet(self.classmark1)
            || self.update != LocationUpdateFlags::from_octet(self.update_type_cksn)
        {
            return Err(L3Error::NotEncodable {
                field: "location update field projections",
                value: u32::from(self.update_type_cksn),
            });
        }
        let mut out = vec![
            MM_PD,
            sequence_type(LOCATION_UPDATE_REQUEST, sequence),
            self.update_type_cksn,
        ];
        out.extend(self.network.octets);
        out.extend(self.location_area.to_be_bytes());
        out.push(self.classmark1);
        push_identity(&mut out, &self.identity)?;
        out.extend(&self.options);
        Ok(out)
    }

    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(raw);
        r.take(HEADER_OCTETS)?;
        if mm_type(raw) != Some(LOCATION_UPDATE_REQUEST) {
            return Err(L3Error::NotEncodable {
                field: "location update type",
                value: u32::from(raw[1]),
            });
        }
        let update_type_cksn = r.u8()?;
        let network = NetworkCode::from_octets(r.array()?);
        let location_area = r.u16()?;
        let classmark1 = r.u8()?;
        Ok(Self {
            update_type_cksn,
            update: LocationUpdateFlags::from_octet(update_type_cksn),
            network,
            location_area,
            classmark1,
            classmark: MobileClassmark::from_octet(classmark1),
            identity: MobileIdentity::parse(r.length_value()?)?,
            options: r.rest().to_vec(),
        })
    }
}
fn sequence_type(kind: u8, sequence: bool) -> u8 {
    kind | if sequence { MM_SEQUENCE_BIT } else { 0 }
}

fn push_identity(out: &mut Vec<u8>, identity: &MobileIdentity) -> Result<(), L3Error> {
    crate::encode::push_length_value(out, "mobile identity", &identity.encode()?)
}

/// `sequence` is the uplink MM N(S) bit in header octet 2.
pub fn encode_identity_response(
    identity: &MobileIdentity,
    sequence: bool,
) -> Result<Vec<u8>, L3Error> {
    let mut out = vec![MM_PD, sequence_type(IDENTITY_RESPONSE, sequence)];
    push_identity(&mut out, identity)?;
    Ok(out)
}

pub fn identity_response(raw: &[u8]) -> Result<MobileIdentity, L3Error> {
    let mut r = Reader::new(raw);
    r.take(HEADER_OCTETS)?;
    if mm_type(raw) != Some(IDENTITY_RESPONSE) {
        return Err(L3Error::NotEncodable {
            field: "identity response type",
            value: u32::from(raw[1]),
        });
    }
    let identity = MobileIdentity::parse(r.length_value()?)?;
    if !r.rest().is_empty() {
        return Err(L3Error::NotEncodable {
            field: "identity response trailing bytes",
            value: r.rest().len() as u32,
        });
    }
    Ok(identity)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "message", rename_all = "snake_case")]
#[non_exhaustive]
pub enum RegistrationControl {
    LocationUpdateAccept {
        network: NetworkCode,
        location_area: u16,
        identity: Option<MobileIdentity>,
        trailing: Vec<u8>,
    },
    IdentityRequest {
        identity_type: u8,
    },
    Reject {
        cause: u8,
    },
    Complete,
    Required,
}
impl RegistrationControl {
    /// `message_type` selects the GSM, STD-32 or US variant and may include the MM sequence bit.
    pub fn encode(&self, message_type: u8) -> Result<Vec<u8>, L3Error> {
        let kind = message_type & !MM_SEQUENCE_BIT;
        let mut out = vec![MM_PD, message_type];
        match self {
            Self::LocationUpdateAccept {
                network,
                location_area,
                identity,
                trailing,
            } if kind == LOCATION_UPDATE_ACCEPT => {
                out.extend(network.octets);
                out.extend(location_area.to_be_bytes());
                if let Some(identity) = identity {
                    out.push(IE_MOBILE_IDENTITY);
                    push_identity(&mut out, identity)?;
                }
                out.extend(trailing);
            }
            Self::IdentityRequest { identity_type } if kind == IDENTITY_REQUEST => {
                out.push(*identity_type)
            }
            Self::Reject { cause }
                if [
                    LOCATION_UPDATE_REJECT,
                    REGISTRATION_REJECT,
                    US_REGISTRATION_REJECT,
                ]
                .contains(&kind) =>
            {
                out.push(*cause)
            }
            Self::Required if kind == STD_REGISTRATION_REQUIRED => {}
            Self::Complete
                if [
                    STD_REGISTRATION_COMPLETE,
                    US_REGISTRATION_COMPLETE,
                    TMSI_REALLOCATION_COMPLETE,
                ]
                .contains(&kind) => {}
            _ => {
                return Err(L3Error::NotEncodable {
                    field: "registration control message type",
                    value: u32::from(message_type),
                });
            }
        }
        if Self::parse(&out)? != *self {
            return Err(L3Error::NotEncodable {
                field: "registration control field layout",
                value: u32::from(message_type),
            });
        }
        Ok(out)
    }

    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(raw);
        r.take(HEADER_OCTETS)?;
        let mt = mm_type(raw).ok_or(L3Error::NotEncodable {
            field: "MM protocol discriminator",
            value: u32::from(raw[0]),
        })?;
        let value = match mt {
            LOCATION_UPDATE_ACCEPT => {
                let network = NetworkCode::from_octets(r.array()?);
                let location_area = r.u16()?;
                let identity = if r.peek() == Some(IE_MOBILE_IDENTITY) {
                    r.u8()?;
                    Some(MobileIdentity::parse(r.length_value()?)?)
                } else {
                    None
                };
                return Ok(Self::LocationUpdateAccept {
                    network,
                    location_area,
                    identity,
                    trailing: r.rest().to_vec(),
                });
            }
            IDENTITY_REQUEST => Self::IdentityRequest {
                identity_type: r.u8()?,
            },
            LOCATION_UPDATE_REJECT | REGISTRATION_REJECT | US_REGISTRATION_REJECT => {
                Self::Reject { cause: r.u8()? }
            }
            STD_REGISTRATION_REQUIRED => Self::Required,
            STD_REGISTRATION_COMPLETE | US_REGISTRATION_COMPLETE | TMSI_REALLOCATION_COMPLETE => {
                Self::Complete
            }
            _ => {
                return Err(L3Error::NotEncodable {
                    field: "registration control message type",
                    value: u32::from(mt),
                });
            }
        };
        if !r.rest().is_empty() {
            return Err(L3Error::NotEncodable {
                field: "registration control trailing bytes",
                value: r.rest().len() as u32,
            });
        }
        Ok(value)
    }
}

pub fn mm_type(raw: &[u8]) -> Option<u8> {
    (raw.len() >= HEADER_OCTETS && raw[0] & NIBBLE_MASK == MM_PD).then(|| raw[1] & !MM_SEQUENCE_BIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn octets(hex: &str) -> Vec<u8> {
        hex.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }
    #[test]
    fn binary_tmsi_widths_round_trip_in_all_registration_identity_containers() {
        for spare in 0..=NIBBLE_MASK {
            let header = (spare << NIBBLE_BITS) | TMSI_STANDARD_HEADER;
            for width in 1..=TMSI_VALUE_OCTETS {
                for value in [0, 1, 0x12, 0xFF] {
                    let mut octets = vec![header];
                    octets.extend(vec![0; width - 1]);
                    octets.push(value);
                    let identity = MobileIdentity::parse(&octets).unwrap();
                    assert_eq!(identity.tmsi(), Some(u32::from(value)));
                    assert_eq!(identity.encode().unwrap(), octets);
                    for kind in [STD_REGISTRATION_REQUEST, US_REGISTRATION_REQUEST] {
                        for sequence in [false, true] {
                            let mut raw = vec![MM_PD, sequence_type(kind, sequence), 5];
                            raw.push(octets.len() as u8);
                            raw.extend(&octets);
                            raw.extend([0x52, 1, 0xA5]);
                            let request = DispatchRequest::parse(&raw).unwrap();
                            assert_eq!(request.identity, identity);
                            assert_eq!(request.encode(sequence).unwrap(), raw);
                        }
                    }
                    for sequence in [false, true] {
                        let raw = encode_identity_response(&identity, sequence).unwrap();
                        assert_eq!(identity_response(&raw).unwrap(), identity);
                        let request = LocationUpdateRequest {
                            update_type_cksn: 0,
                            update: LocationUpdateFlags::from_octet(0),
                            network: NetworkCode::from_octets([0x13, 0xF6, 0x10]),
                            location_area: 50,
                            classmark1: 5,
                            classmark: MobileClassmark::from_octet(5),
                            identity: identity.clone(),
                            options: Vec::new(),
                        };
                        let raw = request.encode(sequence).unwrap();
                        assert_eq!(LocationUpdateRequest::parse(&raw).unwrap(), request);
                    }
                    let accept = RegistrationControl::LocationUpdateAccept {
                        network: NetworkCode::from_octets([0x13, 0xF6, 0x10]),
                        location_area: 50,
                        identity: Some(identity.clone()),
                        trailing: Vec::new(),
                    };
                    let raw = accept.encode(LOCATION_UPDATE_ACCEPT).unwrap();
                    assert_eq!(RegistrationControl::parse(&raw).unwrap(), accept);
                    let mut detach = vec![MM_PD, IMSI_DETACH_INDICATION, 5, octets.len() as u8];
                    detach.extend(&octets);
                    assert_eq!(
                        ImsiDetachIndication::parse(&detach).unwrap().identity,
                        identity
                    );
                    let mut optional = vec![IE_MOBILE_IDENTITY, octets.len() as u8];
                    optional.extend(&octets);
                    optional.extend([IE_GROUP_ID, 1, 2, 3]);
                    let elements = crate::mm_optional::parse(&optional).unwrap();
                    assert!(
                        matches!(&elements[0], crate::mm_optional::MmOptionalIe::MobileIdentity(parsed) if parsed == &identity)
                    );
                    assert_eq!(
                        elements
                            .iter()
                            .flat_map(|element| element.encode().unwrap())
                            .collect::<Vec<_>>(),
                        optional
                    );
                }
            }
        }
    }

    #[test]
    fn binary_tmsi_rejects_invalid_widths_headers_and_inconsistent_projections() {
        for header in [TMSI_STANDARD_HEADER, TMSI_US_HEADER] {
            assert!(MobileIdentity::parse(&[header]).is_err());
            assert!(MobileIdentity::parse(&[header, 1, 2, 3, 4, 5]).is_err());
        }
        for header in [0x0C, 0xFC, 0x03, 0xE3] {
            assert!(MobileIdentity::parse(&[header, 1]).is_err());
        }
        for (tmsi, octets) in [
            (2, vec![4, 1]),
            (1, vec![4]),
            (1, vec![0xFC, 1]),
            (1, vec![0xF4, 0, 0, 0, 1]),
        ] {
            assert!(
                MobileIdentity::TmsiEncoded { tmsi, octets }
                    .encode()
                    .is_err()
            );
        }
        for raw in [
            vec![4, 0x12, 0x34],
            vec![4, 0x12, 0x34, 0x56],
            vec![4, 0x12, 0x34, 0x56, 0x78],
        ] {
            let identity = MobileIdentity::parse(&raw).unwrap();
            let expected = raw[1..]
                .iter()
                .fold(0u32, |value, octet| (value << 8) | u32::from(*octet));
            assert_eq!(identity.tmsi(), Some(expected));
            assert_eq!(identity.encode().unwrap(), raw);
        }
        for value in [0, 1, 0x1234_5678, u32::MAX] {
            let mut raw = vec![TMSI_US_HEADER];
            raw.extend(value.to_be_bytes());
            assert_eq!(
                MobileIdentity::parse(&raw).unwrap(),
                MobileIdentity::Tmsi(value)
            );
            assert_eq!(MobileIdentity::Tmsi(value).encode().unwrap(), raw);
        }
    }

    #[test]
    fn registration_required_accepts_only_the_standard_header_and_sequence_bit() {
        for kind in [
            STD_REGISTRATION_REQUIRED,
            STD_REGISTRATION_REQUIRED | MM_SEQUENCE_BIT,
        ] {
            let raw = [MM_PD, kind];
            let parsed = RegistrationControl::parse(&raw).unwrap();
            assert_eq!(parsed, RegistrationControl::Required);
            assert_eq!(parsed.encode(kind).unwrap(), raw);
            assert!(RegistrationControl::parse(&[MM_PD, kind, 0]).is_err());
        }
        for raw in [
            vec![],
            vec![MM_PD],
            vec![MM_PD, 0x84],
            vec![MM_PD, 0xB4],
            vec![0x03, STD_REGISTRATION_REQUIRED],
        ] {
            assert!(RegistrationControl::parse(&raw).is_err());
        }
        for kind in [
            STD_REGISTRATION_COMPLETE,
            US_REGISTRATION_COMPLETE,
            0x84,
            0xB4,
        ] {
            assert!(RegistrationControl::Required.encode(kind).is_err());
        }
    }
    #[test]
    fn handset_completion_messages_ignore_the_mm_sequence_bit() {
        for raw in [[0x05, 0xC2], [0x05, 0x5B]] {
            assert_eq!(
                RegistrationControl::parse(&raw).unwrap(),
                RegistrationControl::Complete
            );
        }
    }

    #[test]
    fn mobile_identities_validate_digits_lengths_and_fillers() {
        for identity in [
            MobileIdentity::Imsi("316010123456789".into()),
            MobileIdentity::Imsi("31601012345678".into()),
            MobileIdentity::Imei("123456789012345".into()),
            MobileIdentity::Tmsi(0xABCDEF10),
            MobileIdentity::Individual(1),
        ] {
            assert_eq!(
                MobileIdentity::parse(&identity.encode().unwrap()).unwrap(),
                identity
            );
        }
        for raw in [&[][..], &[0xFA], &[0x31, 0xAA], &[0x31, 0x21]] {
            assert!(MobileIdentity::parse(raw).is_err());
        }
        for len in 0..7 {
            assert!(
                DispatchAccept::parse(&[MM_PD, US_REGISTRATION_ACCEPT, 0, 0, 0, 0, 0][..len])
                    .is_err()
            );
        }
    }

    #[test]
    fn location_update_request_encoder_preserves_flags_network_and_unknown_options() {
        let raw = octets("05487013F61000320505F4700000016601");
        let request = LocationUpdateRequest::parse(&raw).unwrap();
        assert_eq!(request.encode(true).unwrap(), raw);
        let mut unsequenced = raw.clone();
        unsequenced[1] = LOCATION_UPDATE_REQUEST;
        assert_eq!(request.encode(false).unwrap(), unsequenced);
        let mut invalid = request;
        invalid.update.ciphering_key_sequence ^= 1;
        assert!(invalid.encode(false).is_err());
    }

    #[test]
    fn registration_control_encoder_preserves_variants_and_rejects_mismatched_types() {
        for raw in [
            octets("050213F61000321705F470000001A1"),
            octets("051802"),
            octets("050403"),
            octets("053303"),
            octets("058303"),
            octets("051B"),
            octets("0532"),
            octets("0582"),
        ] {
            let message = RegistrationControl::parse(&raw).unwrap();
            assert_eq!(message.encode(raw[1]).unwrap(), raw);
            assert!(message.encode(US_REGISTRATION_ACCEPT).is_err());
        }
        let invalid = RegistrationControl::LocationUpdateAccept {
            network: NetworkCode::from_octets([0x13, 0xF6, 0x10]),
            location_area: 50,
            identity: None,
            trailing: vec![IE_MOBILE_IDENTITY, 5, 0xF4, 0x70, 0, 0, 1],
        };
        assert!(invalid.encode(LOCATION_UPDATE_ACCEPT).is_err());
    }
    #[test]
    fn individual_identity_odd_even_bit_is_zero_in_binary_identity_format() {
        for high in 0..=0x0F {
            let value = [high << 4 | 0x0D, 0x12, 0x34, 0x56];
            assert!(MobileIdentity::parse(&value).is_err());
        }
        assert_eq!(
            MobileIdentity::parse(&[5, 0x12, 0x34, 0x56]).unwrap(),
            MobileIdentity::Individual(0x123456)
        );
    }
    #[test]
    fn location_update_reserved_flags_remain_visible_and_are_not_fully_decoded() {
        for (value, partial) in [
            (0, false),
            (1, false),
            (2, false),
            (8, false),
            (0x71, false),
            (0x7A, false),
            (3, true),
            (4, true),
            (0x80, true),
            (0x73, true),
        ] {
            let flags = LocationUpdateFlags::from_octet(value);
            assert_eq!(flags.has_undecoded_elements(), partial);
        }
        let mut raw = vec![5, 8, 0x70, 0x13, 0xF6, 0x10, 0, 50, 3];
        let identity = MobileIdentity::Imsi("316010123450001".into())
            .encode()
            .unwrap();
        raw.push(identity.len() as u8);
        raw.extend(identity);
        for (at, value, partial) in [
            (2, 0x70, false),
            (2, 0x73, true),
            (4, 0x06, true),
            (8, 0x23, true),
        ] {
            let mut frame = raw.clone();
            frame[at] = value;
            let decoded = LocationUpdateRequest::parse(&frame).unwrap();
            assert_eq!(decoded.has_undecoded_elements(), partial);
            assert_eq!(decoded.encode(false).unwrap(), frame);
        }
    }
}

#[cfg(test)]
#[path = "registration/identity_tests.rs"]
mod identity_tests;

#[cfg(test)]
#[path = "registration/detach_tests.rs"]
mod detach_tests;
