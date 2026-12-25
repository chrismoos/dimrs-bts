//! STD-32 Tables 4.5.2.3-2/-3 define dispatch indications, and Table 4.5.3.6-8 defines fleet IDs.

use serde::Serialize;

use crate::{L3Error, ProtocolDiscriminator, encode, ie::Reader};

pub const TALKER_IDENTIFICATION: u8 = 0x10;
pub const EMERGENCY_CALL_INDICATION: u8 = 0x12;
const FLEET_MEMBER_ID_MAX: u32 = 0x00FF_FFFF;
const TI_MAX: u32 = 0x0F;
const TI_SHIFT: u32 = 4;
pub(crate) const FLEET_MEMBER_OCTETS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FleetMemberId {
    pub fleet_member_id: u32,
    pub extension: u16,
}

impl FleetMemberId {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            fleet_member_id: reader.u24()?,
            extension: reader.u16()?,
        })
    }

    /// Value octets exclude the IEI (STD-32 Table 4.5.3.6-8).
    pub fn octets(&self) -> Result<[u8; FLEET_MEMBER_OCTETS], L3Error> {
        let id = encode::fits("fleet member ID", self.fleet_member_id, FLEET_MEMBER_ID_MAX)?
            .to_be_bytes();
        let extension = self.extension.to_be_bytes();
        Ok([id[1], id[2], id[3], extension[0], extension[1]])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum DispatchControlMessage {
    TalkerIdentification {
        talker: FleetMemberId,
        #[serde(serialize_with = "crate::hex::serialize")]
        trailing: Vec<u8>,
    },
    EmergencyCallIndication {
        initiator: FleetMemberId,
        talker: FleetMemberId,
        #[serde(serialize_with = "crate::hex::serialize")]
        trailing: Vec<u8>,
    },
}

impl DispatchControlMessage {
    /// `body` excludes the two-octet L3 header (STD-32 §4.5.3).
    pub fn parse(message_type: u8, body: &[u8]) -> Result<Option<Self>, L3Error> {
        let mut reader = Reader::new(body);
        Ok(Some(match message_type {
            TALKER_IDENTIFICATION => Self::TalkerIdentification {
                talker: FleetMemberId::read(&mut reader)?,
                trailing: reader.rest().to_vec(),
            },
            EMERGENCY_CALL_INDICATION => Self::EmergencyCallIndication {
                initiator: FleetMemberId::read(&mut reader)?,
                talker: FleetMemberId::read(&mut reader)?,
                trailing: reader.rest().to_vec(),
            },
            _ => return Ok(None),
        }))
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::TalkerIdentification { .. } => "Talker Identification",
            Self::EmergencyCallIndication { .. } => "Emergency Call Indication",
        }
    }

    fn trailing(&self) -> &[u8] {
        match self {
            Self::TalkerIdentification { trailing, .. }
            | Self::EmergencyCallIndication { trailing, .. } => trailing,
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.trailing().is_empty()
    }

    /// TI bits are retained for replay, though PD D leaves TI unused (STD-32 Table 4.5.3.3-1).
    pub fn encode(&self, ti: u8) -> Result<Vec<u8>, L3Error> {
        encode::fits("dispatch transaction identifier", u32::from(ti), TI_MAX)?;
        let kind = match self {
            Self::TalkerIdentification { .. } => TALKER_IDENTIFICATION,
            Self::EmergencyCallIndication { .. } => EMERGENCY_CALL_INDICATION,
        };
        let mut out = vec![
            (ti << TI_SHIFT) | ProtocolDiscriminator::DispatchCallControl.wire(),
            kind,
        ];
        match self {
            Self::TalkerIdentification { talker, .. } => out.extend(talker.octets()?),
            Self::EmergencyCallIndication {
                initiator, talker, ..
            } => {
                out.extend(initiator.octets()?);
                out.extend(talker.octets()?);
            }
        }
        out.extend(self.trailing());
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DcchL3Body, DcchL3Message};

    #[test]
    fn dispatch_indications_decode_distinct_fleet_member_roles_and_preserve_zero_selectors() {
        let talker_raw = [0x0D, 0x10, 0x12, 0x34, 0x56, 0xAB, 0xCD];
        let emergency_raw = [0x0D, 0x12, 0, 0, 0, 0, 0, 0xFE, 0xDC, 0xBA, 0x98, 0x76];
        let cases = [
            (
                talker_raw.to_vec(),
                DispatchControlMessage::TalkerIdentification {
                    talker: FleetMemberId {
                        fleet_member_id: 0x123456,
                        extension: 0xABCD,
                    },
                    trailing: vec![],
                },
            ),
            (
                emergency_raw.to_vec(),
                DispatchControlMessage::EmergencyCallIndication {
                    initiator: FleetMemberId {
                        fleet_member_id: 0,
                        extension: 0,
                    },
                    talker: FleetMemberId {
                        fleet_member_id: 0xFEDCBA,
                        extension: 0x9876,
                    },
                    trailing: vec![],
                },
            ),
        ];
        for (raw, expected) in cases {
            let parsed = DcchL3Message::parse(&raw).unwrap();
            let DcchL3Body::DispatchControl(message) = parsed.body else {
                panic!("dispatch indication")
            };
            assert_eq!(message, expected);
            assert!(!message.has_undecoded_elements());
            assert_eq!(crate::message_name(parsed.pd, raw[1]), Some(message.name()));
            for ti in 0..=TI_MAX as u8 {
                let mut wire = raw.clone();
                wire[0] |= ti << TI_SHIFT;
                assert_eq!(message.encode(ti).unwrap(), wire);
                let parsed = DcchL3Message::parse(&wire).unwrap();
                assert_eq!(parsed.ti, ti);
                assert!(
                    matches!(parsed.body, DcchL3Body::DispatchControl(value) if value == message)
                );
            }
            for length in 1..raw.len() {
                assert!(DcchL3Message::parse(&raw[..length]).is_err());
            }
            let mut wire = raw.clone();
            wire.extend([0, 0xA5]);
            let parsed = DcchL3Message::parse(&wire).unwrap();
            let DcchL3Body::DispatchControl(message) = parsed.body else {
                panic!("dispatch indication")
            };
            assert!(message.has_undecoded_elements());
            assert_eq!(message.encode(0).unwrap(), wire);
            for flags in [0x40, 0x80, 0xC0] {
                let mut wire = raw.clone();
                wire[1] |= flags;
                assert!(matches!(
                    DcchL3Message::parse(&wire).unwrap().body,
                    DcchL3Body::Unknown { .. }
                ));
            }
            let mut different_pd = raw;
            different_pd[0] = ProtocolDiscriminator::DispatchCallControl2.wire();
            assert!(matches!(
                DcchL3Message::parse(&different_pd).unwrap().body,
                DcchL3Body::Unknown { .. }
            ));
            assert!(message.encode(16).is_err());
        }
    }

    #[test]
    fn fleet_member_octets_round_trip_every_field_byte_without_clipping() {
        for position in 0..FLEET_MEMBER_OCTETS {
            for value in 0..=u8::MAX {
                let mut octets = [0x12, 0x34, 0x56, 0xAB, 0xCD];
                octets[position] = value;
                let decoded = FleetMemberId::read(&mut Reader::new(&octets)).unwrap();
                assert_eq!(decoded.octets().unwrap(), octets);
            }
        }
        assert_eq!(
            FleetMemberId {
                fleet_member_id: FLEET_MEMBER_ID_MAX,
                extension: u16::MAX
            }
            .octets()
            .unwrap(),
            [0xFF; FLEET_MEMBER_OCTETS]
        );
        let invalid = FleetMemberId {
            fleet_member_id: FLEET_MEMBER_ID_MAX + 1,
            extension: 0,
        };
        assert!(invalid.octets().is_err());
        let valid = FleetMemberId {
            fleet_member_id: 1,
            extension: 2,
        };
        for message in [
            DispatchControlMessage::TalkerIdentification {
                talker: invalid,
                trailing: vec![],
            },
            DispatchControlMessage::EmergencyCallIndication {
                initiator: invalid,
                talker: valid,
                trailing: vec![],
            },
            DispatchControlMessage::EmergencyCallIndication {
                initiator: valid,
                talker: invalid,
                trailing: vec![],
            },
        ] {
            assert!(message.encode(0).is_err());
        }
    }
}
