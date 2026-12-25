//! STD-32 Tables 4.5.3.6-7–20 define common identity IEs. Tables -56–58 define MM Group ID List.
//! A Group ID List overrides legacy Group IDs in Registration Accept (Table 4.5.2.2-2).
//! Tables 4.5.3.6-19/-59/-60/-63 define classmark 2, ID selectors and raw reject causes.
//! Tables 4.5.3.6-6/-56 define fixed optional IE boundaries. Unrecognized IEIs use type 4 (§4.5.3.6).

pub mod selectors;
pub mod update_type;
pub use selectors::IdentityType;
pub use update_type::LocationUpdatingType;

use serde::Serialize;

use crate::dcch::Classmark2;
use crate::dispatch_control::FleetMemberId;
use crate::ie::{CellIdentifier, NetworkCode, Reader};
use crate::registration::{MobileClassmark, MobileIdentity};
use crate::{L3Error, encode};

pub const CELL_IDENTITY: u8 = 0x11;
pub const FLEET_MEMBER_ID: u8 = 0x12;
pub const LOCATION_AREA_ID: u8 = 0x13;
pub const GROUP_ID: u8 = crate::registration::IE_GROUP_ID;
pub const INDIVIDUAL_ID: u8 = crate::registration::IE_INDIVIDUAL_ID;
pub const MOBILE_IDENTITY: u8 = crate::registration::IE_MOBILE_IDENTITY;
pub const CLASSMARK_1: u8 = 0x18;
pub const SERVICE_PROVIDER_ID: u8 = 0x19;
pub const CLASSMARK_2: u8 = 0x1F;
// STD-32 Table 4.5.3.6-56 shares bit 8 = 1 across the first three rows.
pub const IDENTITY_TYPE_SELECTOR: u8 = 0xC0;
pub const LOCATION_UPDATING_TYPE_SELECTOR: u8 = 0xE0;
const SINGLE_IEI_MASK: u8 = 0xF0;
pub const GROUP_ID_LIST: u8 = 0x61;
const ENTRY_OCTETS: usize = 5;
const ID_MAX: u32 = 0x00FF_FFFF;
const SELECTED: u8 = 0x01;
const ANNOUNCEMENT: u8 = 0x02;
const ASSOCIATED: u8 = 0x04;
const MAX_SINGLE_ROLE: usize = 1;
const MAX_ASSOCIATED: usize = 3;
const RESERVED_INDEX: u8 = 0;
const SINGLE_OCTET_BIT: u8 = 0x80;
const IDENTITY_SELECTOR_MASK: u8 = 0xF8;
const IDENTITY_TYPE_MASK: u8 = 0x07;
const CLASSMARK_MAX_OCTETS: usize = 3;
const FIXED_OPTION_41: u8 = 0x41;
const FIXED_OPTION_42: u8 = 0x42;
pub const REJECT_CAUSE: u8 = 0x44;
const FIXED_LENGTHS: [(u8, usize); 2] = [(FIXED_OPTION_41, 16), (FIXED_OPTION_42, 4)];
const PROVIDER_OCTETS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum GroupIdRole {
    Selected,
    Announcement,
    Associated,
    Other(u8),
}

impl GroupIdRole {
    pub fn from_wire(value: u8) -> Self {
        match value {
            SELECTED => Self::Selected,
            ANNOUNCEMENT => Self::Announcement,
            ASSOCIATED => Self::Associated,
            other => Self::Other(other),
        }
    }
    pub fn wire(self) -> u8 {
        match self {
            Self::Selected => SELECTED,
            Self::Announcement => ANNOUNCEMENT,
            Self::Associated => ASSOCIATED,
            Self::Other(value) => value,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupIdEntry {
    pub role: GroupIdRole,
    pub talkgroup_index: u8,
    pub group_id: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GroupIdList {
    pub entries: Vec<GroupIdEntry>,
}

impl GroupIdList {
    pub fn from_value(value: &[u8]) -> Result<Self, L3Error> {
        if !value.len().is_multiple_of(ENTRY_OCTETS) || value.len() > usize::from(u8::MAX) {
            return Err(L3Error::NotEncodable {
                field: "Group ID List length",
                value: value.len() as u32,
            });
        }
        let mut reader = Reader::new(value);
        let mut entries = Vec::new();
        while !reader.rest().is_empty() {
            entries.push(GroupIdEntry {
                role: GroupIdRole::from_wire(reader.u8()?),
                talkgroup_index: reader.u8()?,
                group_id: reader.u24()?,
            });
        }
        Ok(Self { entries })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        let count = |role| {
            self.entries
                .iter()
                .filter(|entry| entry.role == role)
                .count()
        };
        self.entries.iter().any(|entry| {
            entry.talkgroup_index == RESERVED_INDEX || matches!(entry.role, GroupIdRole::Other(_))
        }) || count(GroupIdRole::Selected) > MAX_SINGLE_ROLE
            || count(GroupIdRole::Announcement) > MAX_SINGLE_ROLE
            || count(GroupIdRole::Associated) > MAX_ASSOCIATED
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        if self.entries.len() > usize::from(u8::MAX) / ENTRY_OCTETS {
            return Err(L3Error::NotEncodable {
                field: "Group ID List entries",
                value: self.entries.len() as u32,
            });
        }
        let mut value = Vec::new();
        for entry in &self.entries {
            let id = encode::fits("Group ID List group ID", entry.group_id, ID_MAX)?.to_be_bytes();
            let role = entry.role.wire();
            if GroupIdRole::from_wire(role) != entry.role {
                return Err(L3Error::NotEncodable {
                    field: "Group ID List role",
                    value: u32::from(role),
                });
            }
            value.extend([role, entry.talkgroup_index, id[1], id[2], id[3]]);
        }
        let mut out = vec![GROUP_ID_LIST];
        encode::push_length_value(&mut out, "Group ID List length", &value)?;
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "ie", rename_all = "snake_case")]
#[non_exhaustive]
pub enum MmOptionalIe {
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
    MobileIdentity(MobileIdentity),
    Classmark1 {
        value: u8,
        classmark: MobileClassmark,
    },
    Classmark2 {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
        classmark: Classmark2,
    },
    IdentityType {
        identity_type: IdentityType,
    },
    LocationUpdatingType(LocationUpdatingType),
    RejectCause {
        value: u8,
    },
    ServiceProviderId {
        provider_codes: Vec<u16>,
    },
    GroupIdList(GroupIdList),
    Opaque {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
}

impl MmOptionalIe {
    pub fn has_undecoded_elements(&self) -> bool {
        match self {
            Self::CellIdentity(cell) => cell.network.has_undecoded_elements(),
            Self::LocationAreaId { network, .. } => network.has_undecoded_elements(),
            Self::Classmark1 { classmark, .. } => classmark.has_undecoded_elements(),
            Self::Classmark2 { classmark, .. } => classmark.has_undecoded_elements(),
            Self::IdentityType { identity_type } => !identity_type.is_defined(),
            Self::LocationUpdatingType(value) => value.has_undecoded_elements(),
            Self::RejectCause { .. } => true,
            Self::FleetMemberId(_)
            | Self::GroupId { .. }
            | Self::IndividualId { .. }
            | Self::MobileIdentity(_)
            | Self::ServiceProviderId { .. } => false,
            Self::GroupIdList(list) => list.has_undecoded_elements(),
            Self::Opaque { .. } => true,
        }
    }
    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        match self {
            Self::CellIdentity(cell) => Ok(fixed_ie(CELL_IDENTITY, &cell.octets())),
            Self::FleetMemberId(fleet) => Ok(fixed_ie(FLEET_MEMBER_ID, &fleet.octets()?)),
            Self::LocationAreaId { network, local_lai } => Ok(fixed_ie(
                LOCATION_AREA_ID,
                &[&network.octets[..], &local_lai.to_be_bytes()].concat(),
            )),
            Self::GroupId { group_id } => id_ie(GROUP_ID, *group_id),
            Self::IndividualId { individual_id } => id_ie(INDIVIDUAL_ID, *individual_id),
            Self::MobileIdentity(identity) => length_ie(MOBILE_IDENTITY, &identity.encode()?),
            Self::Classmark1 { value, classmark } => {
                if *classmark != MobileClassmark::from_octet(*value) {
                    return Err(L3Error::NotEncodable {
                        field: "optional classmark projections",
                        value: u32::from(*value),
                    });
                }
                Ok(fixed_ie(CLASSMARK_1, &[*value]))
            }
            Self::Classmark2 { octets, classmark } => {
                if octets.len() > CLASSMARK_MAX_OCTETS
                    || Classmark2::parse(octets).as_ref() != Some(classmark)
                {
                    return Err(L3Error::NotEncodable {
                        field: "optional classmark 2 projections",
                        value: octets.len() as u32,
                    });
                }
                length_ie(CLASSMARK_2, octets)
            }
            Self::IdentityType { identity_type } => {
                let value = identity_type.wire();
                encode::fits(
                    "identity selector",
                    u32::from(value),
                    u32::from(IDENTITY_TYPE_MASK),
                )?;
                if IdentityType::from_wire(value) != *identity_type {
                    return Err(L3Error::NotEncodable {
                        field: "identity selector projection",
                        value: u32::from(value),
                    });
                }
                Ok(vec![IDENTITY_TYPE_SELECTOR | value])
            }
            Self::LocationUpdatingType(value) => Ok(vec![value.octet()?]),
            Self::RejectCause { value } => Ok(fixed_ie(REJECT_CAUSE, &[*value])),
            Self::ServiceProviderId { provider_codes } => length_ie(
                SERVICE_PROVIDER_ID,
                &provider_codes
                    .iter()
                    .flat_map(|code| code.to_be_bytes())
                    .collect::<Vec<_>>(),
            ),
            Self::GroupIdList(list) => list.encode(),
            Self::Opaque { octets } => Ok(octets.clone()),
        }
    }
}

pub fn parse(octets: &[u8]) -> Result<Vec<MmOptionalIe>, L3Error> {
    let mut reader = Reader::new(octets);
    let mut elements = Vec::new();
    while !reader.rest().is_empty() {
        let start = octets.len() - reader.rest().len();
        let iei = reader.u8()?;
        let element = match iei {
            CELL_IDENTITY => MmOptionalIe::CellIdentity(CellIdentifier::read(&mut reader)?),
            FLEET_MEMBER_ID => MmOptionalIe::FleetMemberId(FleetMemberId::read(&mut reader)?),
            LOCATION_AREA_ID => MmOptionalIe::LocationAreaId {
                network: NetworkCode::from_octets(reader.array()?),
                local_lai: reader.u16()?,
            },
            GROUP_ID => MmOptionalIe::GroupId {
                group_id: reader.u24()?,
            },
            INDIVIDUAL_ID => MmOptionalIe::IndividualId {
                individual_id: reader.u24()?,
            },
            MOBILE_IDENTITY => {
                let value = reader.length_value()?;
                match MobileIdentity::parse(value) {
                    Ok(identity) if identity.encode()?.as_slice() == value => {
                        MmOptionalIe::MobileIdentity(identity)
                    }
                    _ => {
                        let end = octets.len() - reader.rest().len();
                        MmOptionalIe::Opaque {
                            octets: octets[start..end].to_vec(),
                        }
                    }
                }
            }
            CLASSMARK_1 => {
                let value = reader.u8()?;
                MmOptionalIe::Classmark1 {
                    value,
                    classmark: MobileClassmark::from_octet(value),
                }
            }
            CLASSMARK_2 => {
                let value = reader.length_value()?;
                match Classmark2::parse(value) {
                    Some(classmark) if value.len() <= CLASSMARK_MAX_OCTETS => {
                        MmOptionalIe::Classmark2 {
                            octets: value.to_vec(),
                            classmark,
                        }
                    }
                    _ => {
                        let end = octets.len() - reader.rest().len();
                        MmOptionalIe::Opaque {
                            octets: octets[start..end].to_vec(),
                        }
                    }
                }
            }
            REJECT_CAUSE => MmOptionalIe::RejectCause {
                value: reader.u8()?,
            },
            value if value & IDENTITY_SELECTOR_MASK == IDENTITY_TYPE_SELECTOR => {
                MmOptionalIe::IdentityType {
                    identity_type: IdentityType::from_wire(value & IDENTITY_TYPE_MASK),
                }
            }
            value if value & SINGLE_IEI_MASK == LOCATION_UPDATING_TYPE_SELECTOR => {
                MmOptionalIe::LocationUpdatingType(LocationUpdatingType::parse(value)?)
            }
            SERVICE_PROVIDER_ID => {
                let value = reader.length_value()?;
                if !value.len().is_multiple_of(PROVIDER_OCTETS) {
                    return Err(L3Error::NotEncodable {
                        field: "service provider list length",
                        value: value.len() as u32,
                    });
                }
                MmOptionalIe::ServiceProviderId {
                    provider_codes: value
                        .as_chunks::<PROVIDER_OCTETS>()
                        .0
                        .iter()
                        .map(|bytes| u16::from_be_bytes(*bytes))
                        .collect(),
                }
            }
            GROUP_ID_LIST => {
                MmOptionalIe::GroupIdList(GroupIdList::from_value(reader.length_value()?)?)
            }
            _ => {
                if iei & SINGLE_OCTET_BIT == 0 {
                    if let Some((_, length)) = FIXED_LENGTHS.iter().find(|(key, _)| *key == iei) {
                        reader.take(*length)?;
                    } else {
                        reader.length_value()?;
                    }
                }
                let end = octets.len() - reader.rest().len();
                MmOptionalIe::Opaque {
                    octets: octets[start..end].to_vec(),
                }
            }
        };
        elements.push(element);
    }
    Ok(elements)
}

fn fixed_ie(iei: u8, value: &[u8]) -> Vec<u8> {
    let mut out = vec![iei];
    out.extend(value);
    out
}
fn length_ie(iei: u8, value: &[u8]) -> Result<Vec<u8>, L3Error> {
    let mut out = vec![iei];
    encode::push_length_value(&mut out, "MM optional IE length", value)?;
    Ok(out)
}
fn id_ie(iei: u8, id: u32) -> Result<Vec<u8>, L3Error> {
    let octets = encode::fits("MM optional ID", id, ID_MAX)?.to_be_bytes();
    Ok(fixed_ie(iei, &octets[1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUP_VALUE: [u8; 10] = [1, 0x64, 0x28, 0, 0x27, 2, 0xFF, 0x28, 0, 1];

    #[test]
    fn optional_ie_boundaries_prevent_group_list_patterns_inside_opaque_values_from_being_decoded()
    {
        let list = [&[0x61, 10][..], &GROUP_VALUE].concat();
        for prefix in [
            [&[0x53, list.len() as u8][..], &list].concat(),
            [&[0x41][..], &[0x61; 16]].concat(),
            vec![0x13, 0x61, 0, 0, 0, 0],
            vec![0x90],
        ] {
            let raw = [&prefix[..], &list].concat();
            let parsed = parse(&raw).unwrap();
            assert_eq!(parsed.len(), 2);
            assert!(!matches!(&parsed[0], MmOptionalIe::GroupIdList(_)));
            assert_eq!(parsed[0].encode().unwrap(), prefix);
            assert!(matches!(&parsed[1], MmOptionalIe::GroupIdList(_)));
            assert_eq!(
                parsed
                    .iter()
                    .flat_map(|element| element.encode().unwrap())
                    .collect::<Vec<_>>(),
                raw
            );
        }
    }

    #[test]
    fn group_list_unknown_roles_reserved_indexes_and_excess_roles_remain_undecoded() {
        for code in 0..=u8::MAX {
            let value = [code, 1, 0x12, 0x34, 0x56];
            let list = GroupIdList::from_value(&value).unwrap();
            assert_eq!(list.encode().unwrap(), [&[0x61, 5][..], &value].concat());
            assert_eq!(list.has_undecoded_elements(), ![1, 2, 4].contains(&code));
        }
        for (role, limit) in [
            (GroupIdRole::Selected, 1),
            (GroupIdRole::Announcement, 1),
            (GroupIdRole::Associated, 3),
        ] {
            let entry = GroupIdEntry {
                role,
                talkgroup_index: 1,
                group_id: 1,
            };
            let mut list = GroupIdList {
                entries: vec![entry; limit],
            };
            assert!(!list.has_undecoded_elements());
            list.entries.push(entry);
            assert!(list.has_undecoded_elements());
        }
        let list = GroupIdList::from_value(&[1, 0, 0x12, 0x34, 0x56]).unwrap();
        assert!(list.has_undecoded_elements());
        assert_eq!(list.encode().unwrap(), [0x61, 5, 1, 0, 0x12, 0x34, 0x56]);
    }

    #[test]
    fn group_lists_validate_lengths_and_ids_and_optional_truncation_keeps_raw_input_available() {
        for length in [1, 4, 6, 254, 256, 260] {
            assert!(GroupIdList::from_value(&vec![0; length]).is_err());
        }
        let entry = GroupIdEntry {
            role: GroupIdRole::Other(3),
            talkgroup_index: 1,
            group_id: ID_MAX,
        };
        let mut list = GroupIdList {
            entries: vec![entry; 51],
        };
        assert_eq!(list.encode().unwrap().len(), 257);
        list.entries.push(entry);
        assert!(list.encode().is_err());
        list.entries = vec![GroupIdEntry {
            group_id: ID_MAX + 1,
            ..entry
        }];
        assert!(list.encode().is_err());
        list.entries = vec![GroupIdEntry {
            role: GroupIdRole::Other(1),
            ..entry
        }];
        assert!(list.encode().is_err());
        for raw in [
            vec![0x61],
            vec![0x61, 1, 0],
            vec![0x61, 5, 1],
            vec![0x53],
            vec![0x53, 2, 0],
            vec![0x13, 0, 0],
        ] {
            assert!(parse(&raw).is_err());
        }
        assert!(parse(&[0x61, 0]).is_ok());
    }
    #[test]
    fn common_optional_identity_fixtures_preserve_all_fields_and_encoding_order() {
        let cases = [
            (
                vec![0x11, 0x13, 0xF6, 0xF1, 0xAB, 0xCD, 0x12, 0x34],
                MmOptionalIe::CellIdentity(CellIdentifier {
                    network: NetworkCode::from_digits(316, 1, 1).unwrap(),
                    local_lai: 0xABCD,
                    cell_id: 0x1234,
                }),
            ),
            (
                vec![0x12, 0xAB, 0xCD, 0xEF, 0x98, 0x76],
                MmOptionalIe::FleetMemberId(FleetMemberId {
                    fleet_member_id: 0xABCDEF,
                    extension: 0x9876,
                }),
            ),
            (
                vec![0x13, 0x13, 0xF6, 0x10, 0xAB, 0xCD],
                MmOptionalIe::LocationAreaId {
                    network: NetworkCode::from_digits(316, 1, 2).unwrap(),
                    local_lai: 0xABCD,
                },
            ),
            (
                vec![0x15, 0x12, 0x34, 0x56],
                MmOptionalIe::GroupId { group_id: 0x123456 },
            ),
            (
                vec![0x16, 0xFE, 0xDC, 0xBA],
                MmOptionalIe::IndividualId {
                    individual_id: 0xFEDCBA,
                },
            ),
            (
                vec![0x17, 8, 0x1A, 0x32, 0x54, 0x76, 0x98, 0x10, 0x32, 0x54],
                MmOptionalIe::MobileIdentity(MobileIdentity::Imei("123456789012345".into())),
            ),
            (
                vec![0x18, 3],
                MmOptionalIe::Classmark1 {
                    value: 3,
                    classmark: MobileClassmark::from_octet(3),
                },
            ),
            (
                vec![0x19, 4, 0x12, 0x34, 0xAB, 0xCD],
                MmOptionalIe::ServiceProviderId {
                    provider_codes: vec![0x1234, 0xABCD],
                },
            ),
        ];
        let mut all = Vec::new();
        for (raw, expected) in cases {
            assert_eq!(parse(&raw).unwrap(), vec![expected.clone()]);
            assert!(!expected.has_undecoded_elements());
            assert_eq!(expected.encode().unwrap(), raw);
            for length in 1..raw.len() {
                assert!(parse(&raw[..length]).is_err());
            }
            all.extend(raw);
        }
        let parsed = parse(&all).unwrap();
        assert_eq!(parsed.len(), 8);
        assert_eq!(
            parsed
                .iter()
                .flat_map(|element| element.encode().unwrap())
                .collect::<Vec<_>>(),
            all
        );
    }

    #[test]
    fn common_identity_network_and_classmark_options_preserve_unknown_wire_values() {
        for value in 0..=u8::MAX {
            let raw = [0x18, value];
            let parsed = parse(&raw).unwrap();
            assert_eq!(parsed[0].encode().unwrap(), raw);
        }
        for raw in [
            vec![0x18, 0x23],
            vec![0x18, 0x18],
            vec![0x18, 6],
            vec![0x13, 0x13, 0xA6, 0x10, 0, 1],
            vec![0x11, 0x13, 0xF6, 0xAA, 0, 1, 0, 2],
        ] {
            let parsed = parse(&raw).unwrap();
            assert!(parsed[0].has_undecoded_elements());
            assert_eq!(parsed[0].encode().unwrap(), raw);
        }
        let contradictory = MmOptionalIe::Classmark1 {
            value: 3,
            classmark: MobileClassmark::from_octet(4),
        };
        assert!(contradictory.encode().is_err());
    }

    #[test]
    fn common_optional_id_and_provider_lengths_are_bounded_without_changing_opaque_values() {
        for value in [
            MmOptionalIe::GroupId {
                group_id: ID_MAX + 1,
            },
            MmOptionalIe::IndividualId {
                individual_id: ID_MAX + 1,
            },
            MmOptionalIe::FleetMemberId(FleetMemberId {
                fleet_member_id: ID_MAX + 1,
                extension: 0,
            }),
        ] {
            assert!(value.encode().is_err());
        }
        for count in [0, 127, 128] {
            let value = MmOptionalIe::ServiceProviderId {
                provider_codes: vec![0xABCD; count],
            };
            if count == 128 {
                assert!(value.encode().is_err());
            } else {
                assert_eq!(parse(&value.encode().unwrap()).unwrap(), vec![value]);
            }
        }
        assert!(parse(&[0x19, 1, 0]).is_err());
        for raw in [
            vec![0x17, 1, 0],
            vec![0x17, 8, 0x1A, 0xFF, 0, 0, 0, 0, 0, 0],
            vec![0x17, 4, 0xFD, 0, 0, 1],
        ] {
            let parsed = parse(&raw).unwrap();
            assert!(matches!(&parsed[0], MmOptionalIe::Opaque { .. }));
            assert!(parsed[0].has_undecoded_elements());
            assert_eq!(parsed[0].encode().unwrap(), raw);
            let combined = [raw, vec![0x19, 2, 0, 5]].concat();
            let parsed = parse(&combined).unwrap();
            assert!(
                matches!(&parsed[1], MmOptionalIe::ServiceProviderId { provider_codes } if provider_codes == &[5])
            );
        }
    }
    #[test]
    fn identity_selectors_match_the_three_defined_types_and_preserve_reserved_codes() {
        for (raw, identity_type) in [
            (0xC1, IdentityType::Imsi),
            (0xC2, IdentityType::Imei),
            (0xC4, IdentityType::Tmsi),
        ] {
            let value = MmOptionalIe::IdentityType { identity_type };
            assert_eq!(parse(&[raw]).unwrap(), vec![value.clone()]);
            assert_eq!(value.encode().unwrap(), [raw]);
            assert!(!value.has_undecoded_elements());
        }
        for code in [0, 3, 5, 6, 7] {
            let raw = [0xC0 | code];
            let parsed = parse(&raw).unwrap();
            assert!(parsed[0].has_undecoded_elements());
            assert_eq!(parsed[0].encode().unwrap(), raw);
        }
        for raw in (0x80..=0x8F).chain(0xC8..=0xCF) {
            assert!(matches!(
                &parse(&[raw]).unwrap()[0],
                MmOptionalIe::Opaque { .. }
            ));
        }
        for identity_type in [IdentityType::Other(1), IdentityType::Other(8)] {
            assert!(
                MmOptionalIe::IdentityType { identity_type }
                    .encode()
                    .is_err()
            );
        }
    }

    #[test]
    fn classmark_two_optional_bytes_stay_partial_and_reencode_without_normalization() {
        for (raw, partial) in [
            (vec![0x1F, 1, 3], false),
            (vec![0x1F, 3, 3, 9, 0x80], true),
            (vec![0x1F, 1, 0x23], true),
        ] {
            let parsed = parse(&raw).unwrap();
            let MmOptionalIe::Classmark2 { classmark, .. } = &parsed[0] else {
                panic!("classmark 2")
            };
            assert_eq!(classmark.mobile.rf_power_capability, 3);
            assert_eq!(parsed[0].has_undecoded_elements(), partial);
            assert_eq!(parsed[0].encode().unwrap(), raw);
        }
        for raw in [vec![0x1F, 0], vec![0x1F, 4, 3, 0, 0, 0]] {
            let parsed = parse(&raw).unwrap();
            assert!(matches!(&parsed[0], MmOptionalIe::Opaque { .. }));
            assert_eq!(parsed[0].encode().unwrap(), raw);
        }
        let classmark = Classmark2::parse(&[4]).unwrap();
        assert!(
            MmOptionalIe::Classmark2 {
                octets: vec![3],
                classmark
            }
            .encode()
            .is_err()
        );
        assert!(parse(&[0x1F, 2, 3]).is_err());
    }

    #[test]
    fn reject_cause_options_preserve_every_code_without_guessing_cause_meanings() {
        for value in 0..=u8::MAX {
            let raw = [0x44, value];
            let parsed = parse(&raw).unwrap();
            assert_eq!(parsed, vec![MmOptionalIe::RejectCause { value }]);
            assert!(parsed[0].has_undecoded_elements());
            assert_eq!(parsed[0].encode().unwrap(), raw);
        }
        assert!(parse(&[0x44]).is_err());
    }
}
