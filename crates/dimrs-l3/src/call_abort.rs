//! STD-32 Tables 4.5.2.1-8/-9/-33/-34 define group and private abort bodies.
//! Table 4.5.3.5-3 assigns types 0x23/0x24/0x30/0x31, and Table 4.5.3.6-40 defines modifiers.

use serde::Serialize;

use crate::{L3Error, ProtocolDiscriminator, encode, header::HEADER_OCTETS, ie::Reader};

pub const PRIVATE_ABORT: u8 = 0x23;
pub const PRIVATE_ABORT_ECHO: u8 = 0x24;
pub const GROUP_ABORT: u8 = 0x30;
pub const GROUP_ABORT_ECHO: u8 = 0x31;
const ID_MAX: u32 = 0x00FF_FFFF;
const ID_OCTETS: usize = 3;
const INDIVIDUAL_END: usize = HEADER_OCTETS + ID_OCTETS;
const GROUP_END: usize = INDIVIDUAL_END + ID_OCTETS;
const ORDINARY_MODIFIER: u8 = 0;
const EMERGENCY_MODIFIER: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct PrivateCallAbort {
    pub individual_id: u32,
}

impl PrivateCallAbort {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            individual_id: reader.u24()?,
        })
    }

    pub fn encode_request(&self) -> Result<[u8; crate::rach::RACH_PDU_OCTETS], L3Error> {
        encode_individual(PRIVATE_ABORT, self.individual_id)
    }

    pub fn encode_echo(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        encode_individual(PRIVATE_ABORT_ECHO, self.individual_id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallAbort {
    pub individual_id: u32,
    pub group_id: u32,
    pub modifier: u8,
}

impl GroupCallAbort {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            individual_id: reader.u24()?,
            group_id: reader.u24()?,
            modifier: reader.u8()?,
        })
    }

    pub fn encode(&self) -> Result<[u8; crate::rach::RACH_PDU_OCTETS], L3Error> {
        let mut out = encode_individual(GROUP_ABORT, self.individual_id)?;
        let group = encode::fits("abort group ID", self.group_id, ID_MAX)?.to_be_bytes();
        out[INDIVIDUAL_END..GROUP_END].copy_from_slice(&group[1..]);
        out[GROUP_END] = self.modifier;
        Ok(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GroupCallAbortEcho {
    pub individual_id: u32,
    pub modifier: u8,
}

impl GroupCallAbortEcho {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            individual_id: reader.u24()?,
            modifier: reader.u8()?,
        })
    }

    pub fn encode(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        let mut out = encode_individual(GROUP_ABORT_ECHO, self.individual_id)?;
        out[INDIVIDUAL_END] = self.modifier;
        Ok(out)
    }
}

pub fn modifier_is_defined(modifier: u8) -> bool {
    matches!(modifier, ORDINARY_MODIFIER | EMERGENCY_MODIFIER)
}

fn encode_individual(
    message_type: u8,
    individual_id: u32,
) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
    let id = encode::fits("abort individual ID", individual_id, ID_MAX)?.to_be_bytes();
    let mut out = [0; crate::ccch::CCCH_PDU_OCTETS];
    out[0] = ProtocolDiscriminator::RadioResource2.wire();
    out[1] = message_type;
    out[HEADER_OCTETS..INDIVIDUAL_END].copy_from_slice(&id[1..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CcchMessage, RachMessage};

    const PRIVATE: [u8; 11] = [7, 0x23, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
    const PRIVATE_ECHO: [u8; 11] = [7, 0x24, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
    const GROUP: [u8; 11] = [7, 0x30, 0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF, 1, 0, 0];
    const GROUP_ECHO: [u8; 11] = [7, 0x31, 0x12, 0x34, 0x56, 1, 0, 0, 0, 0, 0];

    #[test]
    fn abort_wire_fixtures_preserve_ids_modifier_and_channel_direction() {
        let private = PrivateCallAbort {
            individual_id: 0x123456,
        };
        let group = GroupCallAbort {
            individual_id: 0x123456,
            group_id: 0xABCDEF,
            modifier: 1,
        };
        let echo = GroupCallAbortEcho {
            individual_id: 0x123456,
            modifier: 1,
        };
        assert_eq!(private.encode_request().unwrap(), PRIVATE);
        assert_eq!(private.encode_echo().unwrap(), PRIVATE_ECHO);
        assert_eq!(group.encode().unwrap(), GROUP);
        assert_eq!(echo.encode().unwrap(), GROUP_ECHO);
        assert_eq!(
            RachMessage::parse(&PRIVATE).unwrap(),
            RachMessage::PrivateCallAbort(private)
        );
        assert_eq!(
            RachMessage::parse(&GROUP).unwrap(),
            RachMessage::GroupCallAbort(group)
        );
        for (raw, message, kind) in [
            (
                PRIVATE_ECHO,
                CcchMessage::PrivateCallAbortEcho(private),
                PRIVATE_ABORT_ECHO,
            ),
            (
                GROUP_ECHO,
                CcchMessage::GroupCallAbortEcho(echo),
                GROUP_ABORT_ECHO,
            ),
        ] {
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
        for raw in [PRIVATE, GROUP] {
            assert!(matches!(
                CcchMessage::parse(&raw).unwrap(),
                CcchMessage::Other { .. }
            ));
        }
    }

    #[test]
    fn abort_ids_enforce_twenty_four_bits_and_preserve_all_modifiers() {
        for individual_id in [0, ID_MAX, ID_MAX + 1] {
            let private = PrivateCallAbort { individual_id };
            let group = GroupCallAbort {
                individual_id,
                group_id: 1,
                modifier: 0,
            };
            let echo = GroupCallAbortEcho {
                individual_id,
                modifier: 0,
            };
            assert_eq!(private.encode_request().is_ok(), individual_id <= ID_MAX);
            assert_eq!(private.encode_echo().is_ok(), individual_id <= ID_MAX);
            assert_eq!(group.encode().is_ok(), individual_id <= ID_MAX);
            assert_eq!(echo.encode().is_ok(), individual_id <= ID_MAX);
        }
        assert!(
            GroupCallAbort {
                individual_id: 1,
                group_id: ID_MAX + 1,
                modifier: 0
            }
            .encode()
            .is_err()
        );
        for modifier in 0..=u8::MAX {
            let group = GroupCallAbort {
                individual_id: ID_MAX,
                group_id: ID_MAX,
                modifier,
            };
            let echo = GroupCallAbortEcho {
                individual_id: 0,
                modifier,
            };
            assert_eq!(
                RachMessage::parse(&group.encode().unwrap()).unwrap(),
                RachMessage::GroupCallAbort(group)
            );
            assert_eq!(
                CcchMessage::parse(&echo.encode().unwrap()).unwrap(),
                CcchMessage::GroupCallAbortEcho(echo)
            );
            assert_eq!(modifier_is_defined(modifier), modifier < 2);
        }
    }

    #[test]
    fn abort_truncation_unknown_tails_and_reserved_headers_never_guess_fields() {
        for (raw, body_end, uplink) in [
            (PRIVATE, 5, true),
            (PRIVATE_ECHO, 5, false),
            (GROUP, 9, true),
            (GROUP_ECHO, 6, false),
        ] {
            for length in 1..body_end {
                if uplink {
                    assert!(RachMessage::parse(&raw[..length]).is_err());
                } else {
                    assert!(CcchMessage::parse(&raw[..length]).is_err());
                }
            }
            for at in body_end..raw.len() {
                let mut extended = raw;
                extended[at] = 0x80;
                if uplink {
                    let RachMessage::Other { body, .. } = RachMessage::parse(&extended).unwrap()
                    else {
                        panic!("unknown abort extension")
                    };
                    assert_eq!(body.as_slice(), &extended[2..]);
                } else {
                    let CcchMessage::Other { body, .. } = CcchMessage::parse(&extended).unwrap()
                    else {
                        panic!("unknown abort echo extension")
                    };
                    assert_eq!(body.as_slice(), &extended[2..]);
                }
            }
            for (at, mask) in [(0, 0x10), (1, 0x40), (1, 0x80)] {
                let mut alias = raw;
                alias[at] |= mask;
                if uplink {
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
