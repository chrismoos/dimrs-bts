//! STD-32 Tables 4.5.2.1-16–19 and -44–47 define the old location area and Individual ID.
//! Table 4.5.3.6-54 defines the group request talkgroup index, with zero reserved.
//! Table 4.5.3.6-11 defines the five-octet LAI. Table 4.5.3.5-3 assigns RR2 reconnect types.

use serde::Serialize;

use crate::ie::{NetworkCode, Reader};
use crate::{
    L3Error, ProtocolDiscriminator, encode, header::HEADER_OCTETS, octet_string::OctetString,
};

pub const GROUP_REQUEST: u8 = 0x32;
pub const GROUP_ECHO: u8 = 0x33;
pub const GROUP_ACCEPT: u8 = 0x34;
pub const GROUP_REJECT: u8 = 0x35;
const RESERVED_TALKGROUP_INDEX: u8 = 0;
pub const PRIVATE_REQUEST: u8 = 0x25;
pub const PRIVATE_ECHO: u8 = 0x26;
pub const PRIVATE_ACCEPT: u8 = 0x27;
pub const PRIVATE_REJECT: u8 = 0x2F;
const ID_MAX: u32 = 0x00FF_FFFF;
const NETWORK_END: usize = HEADER_OCTETS + NetworkCode::OCTETS;
const LAI_END: usize = NETWORK_END + 2;
const ID_END: usize = LAI_END + 3;
pub const TRAILING_OCTETS: usize = crate::ccch::CCCH_PDU_OCTETS - ID_END;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PrivateCallReconnect {
    pub network: NetworkCode,
    pub local_lai: u16,
    pub individual_id: u32,
    pub trailing: OctetString<TRAILING_OCTETS>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PrivateReconnectResponse {
    Echo,
    Accept,
    Reject,
}

impl PrivateReconnectResponse {
    pub fn from_wire(value: u8) -> Option<Self> {
        match value {
            PRIVATE_ECHO => Some(Self::Echo),
            PRIVATE_ACCEPT => Some(Self::Accept),
            PRIVATE_REJECT => Some(Self::Reject),
            _ => None,
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Self::Echo => PRIVATE_ECHO,
            Self::Accept => PRIVATE_ACCEPT,
            Self::Reject => PRIVATE_REJECT,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Echo => "Private Call Reconnect Request Echo",
            Self::Accept => "Private Call Reconnect Accept",
            Self::Reject => "Private Call Reconnect Reject",
        }
    }
}

impl PrivateCallReconnect {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            network: NetworkCode::from_octets(reader.array()?),
            local_lai: reader.u16()?,
            individual_id: reader.u24()?,
            trailing: OctetString::new(reader.rest()),
        })
    }

    pub fn has_standard_network_code(&self) -> bool {
        !self.network.has_undecoded_elements()
    }

    pub fn encode_request(&self) -> Result<[u8; crate::rach::RACH_PDU_OCTETS], L3Error> {
        self.encode(PRIVATE_REQUEST)
    }

    pub fn encode_response(
        &self,
        response: PrivateReconnectResponse,
    ) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        self.encode(response.wire())
    }

    fn encode(&self, message_type: u8) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        encode_reconnect(
            message_type,
            self.network,
            self.local_lai,
            self.individual_id,
            self.trailing.as_slice(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallReconnectRequest {
    pub network: NetworkCode,
    pub local_lai: u16,
    pub individual_id: u32,
    pub talkgroup_index: u8,
}

impl GroupCallReconnectRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            network: NetworkCode::from_octets(reader.array()?),
            local_lai: reader.u16()?,
            individual_id: reader.u24()?,
            talkgroup_index: reader.u8()?,
        })
    }

    pub fn has_standard_network_code(&self) -> bool {
        !self.network.has_undecoded_elements()
    }

    pub fn has_defined_talkgroup_index(&self) -> bool {
        self.talkgroup_index != RESERVED_TALKGROUP_INDEX
    }

    pub fn encode(&self) -> Result<[u8; crate::rach::RACH_PDU_OCTETS], L3Error> {
        encode_reconnect(
            GROUP_REQUEST,
            self.network,
            self.local_lai,
            self.individual_id,
            &[self.talkgroup_index],
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallReconnect {
    pub network: NetworkCode,
    pub local_lai: u16,
    pub individual_id: u32,
    pub trailing: OctetString<TRAILING_OCTETS>,
}

impl GroupCallReconnect {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            network: NetworkCode::from_octets(reader.array()?),
            local_lai: reader.u16()?,
            individual_id: reader.u24()?,
            trailing: OctetString::new(reader.rest()),
        })
    }

    pub fn has_standard_network_code(&self) -> bool {
        !self.network.has_undecoded_elements()
    }

    pub fn encode(
        &self,
        response: GroupReconnectResponse,
    ) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        encode_reconnect(
            response.wire(),
            self.network,
            self.local_lai,
            self.individual_id,
            self.trailing.as_slice(),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupReconnectResponse {
    Echo,
    Accept,
    Reject,
}

impl GroupReconnectResponse {
    pub fn from_wire(value: u8) -> Option<Self> {
        match value {
            GROUP_ECHO => Some(Self::Echo),
            GROUP_ACCEPT => Some(Self::Accept),
            GROUP_REJECT => Some(Self::Reject),
            _ => None,
        }
    }
    pub fn wire(self) -> u8 {
        match self {
            Self::Echo => GROUP_ECHO,
            Self::Accept => GROUP_ACCEPT,
            Self::Reject => GROUP_REJECT,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Echo => "Group Call Reconnect Request Echo",
            Self::Accept => "Group Call Reconnect Accept",
            Self::Reject => "Group Call Reconnect Reject",
        }
    }
}

fn encode_reconnect(
    message_type: u8,
    network: NetworkCode,
    local_lai: u16,
    individual_id: u32,
    trailing: &[u8],
) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
    let id = encode::fits("reconnect individual ID", individual_id, ID_MAX)?.to_be_bytes();
    let mut out = [0; crate::ccch::CCCH_PDU_OCTETS];
    out[0] = ProtocolDiscriminator::RadioResource2.wire();
    out[1] = message_type;
    out[HEADER_OCTETS..NETWORK_END].copy_from_slice(&network.octets);
    out[NETWORK_END..LAI_END].copy_from_slice(&local_lai.to_be_bytes());
    out[LAI_END..ID_END].copy_from_slice(&id[1..]);
    out[ID_END..ID_END + trailing.len()].copy_from_slice(trailing);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CcchMessage, RachMessage};

    const REQUEST: [u8; 11] = [7, 0x25, 0x13, 0xF6, 0xF1, 0xAB, 0xCD, 0x12, 0x34, 0x56, 0];

    #[test]
    fn private_reconnect_messages_preserve_previous_lai_individual_id_and_direction() {
        let reconnect = PrivateCallReconnect {
            network: NetworkCode::from_digits(316, 1, 1).unwrap(),
            local_lai: 0xABCD,
            individual_id: 0x123456,
            trailing: OctetString::new(&[0]),
        };
        assert_eq!(reconnect.encode_request().unwrap(), REQUEST);
        assert_eq!(
            RachMessage::parse(&REQUEST).unwrap(),
            RachMessage::PrivateCallReconnectRequest(reconnect)
        );
        assert!(reconnect.has_standard_network_code());
        for (response, kind) in [
            (PrivateReconnectResponse::Echo, 0x26),
            (PrivateReconnectResponse::Accept, 0x27),
            (PrivateReconnectResponse::Reject, 0x2F),
        ] {
            let mut raw = REQUEST;
            raw[1] = kind;
            assert_eq!(PrivateReconnectResponse::from_wire(kind), Some(response));
            assert_eq!(response.wire(), kind);
            assert_eq!(reconnect.encode_response(response).unwrap(), raw);
            let message = CcchMessage::PrivateCallReconnect {
                response,
                reconnect,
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
        assert!(PrivateReconnectResponse::from_wire(PRIVATE_REQUEST).is_none());
        assert!(matches!(
            CcchMessage::parse(&REQUEST).unwrap(),
            CcchMessage::Other { .. }
        ));
    }

    #[test]
    fn reconnect_keeps_nonstandard_network_octets_and_unknown_tail_without_changing_bytes() {
        for at in 2..=4 {
            for byte in 0..=u8::MAX {
                let mut raw = REQUEST;
                raw[at] = byte;
                raw[10] = 0xAA;
                let RachMessage::PrivateCallReconnectRequest(value) =
                    RachMessage::parse(&raw).unwrap()
                else {
                    panic!("reconnect")
                };
                assert_eq!(value.encode_request().unwrap(), raw);
                assert_eq!(value.trailing.as_slice(), &[0xAA]);
            }
        }
        let RachMessage::PrivateCallReconnectRequest(mut value) =
            RachMessage::parse(&REQUEST).unwrap()
        else {
            panic!("reconnect")
        };
        for network in [[0x13, 0xF6, 0x10], [0x13, 0xF6, 0xF1]] {
            value.network = NetworkCode::from_octets(network);
            assert!(value.has_standard_network_code());
        }
        for network in [
            [0xA3, 0xF6, 0xF1],
            [0x13, 0xE6, 0xF1],
            [0x13, 0xFF, 0xF1],
            [0x13, 0xF6, 0xA1],
            [0x13, 0xF6, 0xFA],
        ] {
            value.network = NetworkCode::from_octets(network);
            assert!(!value.has_standard_network_code());
        }
        value.individual_id = ID_MAX;
        assert!(value.encode_request().is_ok());
        value.individual_id += 1;
        assert!(value.encode_request().is_err());
        assert!(
            value
                .encode_response(PrivateReconnectResponse::Echo)
                .is_err()
        );
    }

    #[test]
    fn reconnect_rejects_truncation_oversize_and_reserved_header_aliases() {
        for kind in [0x25, 0x26, 0x27, 0x2F] {
            let mut raw = REQUEST;
            raw[1] = kind;
            for length in 1..10 {
                if kind == 0x25 {
                    assert!(RachMessage::parse(&raw[..length]).is_err());
                } else {
                    assert!(CcchMessage::parse(&raw[..length]).is_err());
                }
            }
            for (at, bits) in [(0, 0x10), (1, 0x40), (1, 0x80)] {
                let mut alias = raw;
                alias[at] |= bits;
                if kind == 0x25 {
                    assert!(matches!(
                        RachMessage::parse(&alias).unwrap(),
                        RachMessage::Other { .. }
                    ));
                } else {
                    assert!(matches!(
                        CcchMessage::parse(&alias).unwrap(),
                        CcchMessage::Other { .. }
                    ));
                }
            }
            let mut oversized = raw.to_vec();
            oversized.push(0);
            assert!(RachMessage::parse(&oversized).is_err());
            assert!(CcchMessage::parse(&oversized).is_err());
        }
    }
    #[test]
    fn group_request_requires_and_preserves_every_talkgroup_index() {
        for talkgroup_index in 0..=u8::MAX {
            let raw = [
                7,
                0x32,
                0x13,
                0xF6,
                0xF1,
                0xAB,
                0xCD,
                0x12,
                0x34,
                0x56,
                talkgroup_index,
            ];
            let request = GroupCallReconnectRequest {
                network: NetworkCode::from_digits(316, 1, 1).unwrap(),
                local_lai: 0xABCD,
                individual_id: 0x123456,
                talkgroup_index,
            };
            assert_eq!(request.encode().unwrap(), raw);
            assert_eq!(
                RachMessage::parse(&raw).unwrap(),
                RachMessage::GroupCallReconnectRequest(request)
            );
            assert_eq!(request.has_defined_talkgroup_index(), talkgroup_index != 0);
            assert!(request.has_standard_network_code());
            assert!(RachMessage::parse(&raw[..10]).is_err());
            assert!(matches!(
                CcchMessage::parse(&raw).unwrap(),
                CcchMessage::Other { .. }
            ));
        }
        let request = GroupCallReconnectRequest {
            network: NetworkCode::from_digits(316, 1, 1).unwrap(),
            local_lai: 0,
            individual_id: ID_MAX + 1,
            talkgroup_index: 1,
        };
        assert!(request.encode().is_err());
    }

    #[test]
    fn group_reconnect_rejects_short_bodies_oversize_and_reserved_header_aliases() {
        for kind in [0x32, 0x33, 0x34, 0x35] {
            let raw = [7, kind, 0x13, 0xF6, 0xF1, 0xAB, 0xCD, 0x12, 0x34, 0x56, 1];
            let minimum = if kind == 0x32 { 11 } else { 10 };
            for length in 1..minimum {
                if kind == 0x32 {
                    assert!(RachMessage::parse(&raw[..length]).is_err());
                } else {
                    assert!(CcchMessage::parse(&raw[..length]).is_err());
                }
            }
            let mut oversized = raw.to_vec();
            oversized.push(0);
            assert!(RachMessage::parse(&oversized).is_err());
            assert!(CcchMessage::parse(&oversized).is_err());
            for (at, bits) in [(0, 0x10), (1, 0x40), (1, 0x80)] {
                let mut alias = raw;
                alias[at] |= bits;
                if kind == 0x32 {
                    assert!(matches!(
                        RachMessage::parse(&alias).unwrap(),
                        RachMessage::Other { .. }
                    ));
                } else {
                    assert!(matches!(
                        CcchMessage::parse(&alias).unwrap(),
                        CcchMessage::Other { .. }
                    ));
                }
            }
        }
    }
}
