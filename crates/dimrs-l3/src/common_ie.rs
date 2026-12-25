//! STD-32 Table 4.5.3.6-6 permits these common IEs in any Layer 3 message.
//! Tables 4.5.3.6-7–20 define their fixed and length-prefixed values.

use serde::Serialize;

use crate::dcch::Classmark2;
use crate::dispatch_control::{FLEET_MEMBER_OCTETS, FleetMemberId};
use crate::ie::{CellIdentifier, NetworkCode, Reader};
use crate::mm_optional::{self as wire, MmOptionalIe};
use crate::registration::{MobileClassmark, MobileIdentity};
use crate::{L3Error, encode};

const LOCATION_AREA_OCTETS: usize = 5;
const ID_OCTETS: usize = 3;
const CLASSMARK_1_OCTETS: usize = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CommonIe {
    CellIdentity(CellIdentifier),
    FleetMemberId(FleetMemberId),
    LocationAreaId {
        network: NetworkCode,
        local_lai: u16,
    },
    GroupId {
        group_id: u32,
    },
    IndividualId {
        individual_id: u32,
    },
    MobileIdentity {
        identity: MobileIdentity,
    },
    Classmark1 {
        value: u8,
        classmark: MobileClassmark,
    },
    Classmark2 {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
        classmark: Classmark2,
    },
    ServiceProviderId {
        provider_codes: Vec<u16>,
    },
    Opaque {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
}

pub(crate) fn is_common(iei: u8) -> bool {
    matches!(
        iei,
        wire::CELL_IDENTITY
            | wire::FLEET_MEMBER_ID
            | wire::LOCATION_AREA_ID
            | wire::GROUP_ID
            | wire::INDIVIDUAL_ID
            | wire::MOBILE_IDENTITY
            | wire::CLASSMARK_1
            | wire::CLASSMARK_2
            | wire::SERVICE_PROVIDER_ID
    )
}

pub(crate) fn fixed_value_length(iei: u8) -> Option<usize> {
    match iei {
        wire::CELL_IDENTITY => Some(CellIdentifier::OCTETS),
        wire::FLEET_MEMBER_ID => Some(FLEET_MEMBER_OCTETS),
        wire::LOCATION_AREA_ID => Some(LOCATION_AREA_OCTETS),
        wire::GROUP_ID | wire::INDIVIDUAL_ID => Some(ID_OCTETS),
        wire::CLASSMARK_1 => Some(CLASSMARK_1_OCTETS),
        _ => None,
    }
}

impl CommonIe {
    /// `octets` includes exactly one IEI and its fixed or length-prefixed value.
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let iei = Reader::new(octets).u8()?;
        if !is_common(iei) {
            return Err(L3Error::NotEncodable {
                field: "common IEI",
                value: u32::from(iei),
            });
        }
        let mut fields = wire::parse(octets)?;
        if fields.len() != 1 {
            return Err(L3Error::NotEncodable {
                field: "common IE count",
                value: fields.len() as u32,
            });
        }
        Ok(match fields.pop().expect("one common IE checked") {
            MmOptionalIe::CellIdentity(cell) => Self::CellIdentity(cell),
            MmOptionalIe::FleetMemberId(fleet) => Self::FleetMemberId(fleet),
            MmOptionalIe::LocationAreaId { network, local_lai } => {
                Self::LocationAreaId { network, local_lai }
            }
            MmOptionalIe::GroupId { group_id } => Self::GroupId { group_id },
            MmOptionalIe::IndividualId { individual_id } => Self::IndividualId { individual_id },
            MmOptionalIe::MobileIdentity(identity) => Self::MobileIdentity { identity },
            MmOptionalIe::Classmark1 { value, classmark } => Self::Classmark1 { value, classmark },
            MmOptionalIe::Classmark2 { octets, classmark } => {
                Self::Classmark2 { octets, classmark }
            }
            MmOptionalIe::ServiceProviderId { provider_codes } => {
                Self::ServiceProviderId { provider_codes }
            }
            MmOptionalIe::Opaque { octets } => Self::Opaque { octets },
            _ => {
                return Err(L3Error::NotEncodable {
                    field: "common IE namespace",
                    value: u32::from(iei),
                });
            }
        })
    }

    pub(crate) fn from_value(iei: u8, value: &[u8]) -> Result<Self, L3Error> {
        let mut octets = vec![iei];
        if let Some(length) = fixed_value_length(iei) {
            if value.len() != length {
                return Err(L3Error::NotEncodable {
                    field: "common fixed IE length",
                    value: value.len() as u32,
                });
            }
            octets.extend(value);
        } else {
            encode::push_length_value(&mut octets, "common IE value", value)?;
        }
        Self::parse(&octets)
    }

    fn into_mm(self) -> MmOptionalIe {
        match self {
            Self::CellIdentity(cell) => MmOptionalIe::CellIdentity(cell),
            Self::FleetMemberId(fleet) => MmOptionalIe::FleetMemberId(fleet),
            Self::LocationAreaId { network, local_lai } => {
                MmOptionalIe::LocationAreaId { network, local_lai }
            }
            Self::GroupId { group_id } => MmOptionalIe::GroupId { group_id },
            Self::IndividualId { individual_id } => MmOptionalIe::IndividualId { individual_id },
            Self::MobileIdentity { identity } => MmOptionalIe::MobileIdentity(identity),
            Self::Classmark1 { value, classmark } => MmOptionalIe::Classmark1 { value, classmark },
            Self::Classmark2 { octets, classmark } => {
                MmOptionalIe::Classmark2 { octets, classmark }
            }
            Self::ServiceProviderId { provider_codes } => {
                MmOptionalIe::ServiceProviderId { provider_codes }
            }
            Self::Opaque { octets } => MmOptionalIe::Opaque { octets },
        }
    }

    pub fn iei(&self) -> u8 {
        match self {
            Self::CellIdentity(_) => wire::CELL_IDENTITY,
            Self::FleetMemberId(_) => wire::FLEET_MEMBER_ID,
            Self::LocationAreaId { .. } => wire::LOCATION_AREA_ID,
            Self::GroupId { .. } => wire::GROUP_ID,
            Self::IndividualId { .. } => wire::INDIVIDUAL_ID,
            Self::MobileIdentity { .. } => wire::MOBILE_IDENTITY,
            Self::Classmark1 { .. } => wire::CLASSMARK_1,
            Self::Classmark2 { .. } => wire::CLASSMARK_2,
            Self::ServiceProviderId { .. } => wire::SERVICE_PROVIDER_ID,
            Self::Opaque { octets } => octets.first().copied().unwrap_or(0),
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.clone().into_mm().has_undecoded_elements()
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let octets = self.clone().into_mm().encode()?;
        if Self::parse(&octets)? != *self {
            return Err(L3Error::NotEncodable {
                field: "common IE fields",
                value: u32::from(self.iei()),
            });
        }
        Ok(octets)
    }
}

#[cfg(test)]
mod tests;
