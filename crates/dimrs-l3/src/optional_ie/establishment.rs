//! STD-32 Tables 4.5.3.6-37/-38 define establishment cause codes.

use serde::Serialize;

const LOCATION_UPDATING: u8 = 0x00;
const ANSWER_TO_PAGING: u8 = 0x04;
const EMERGENCY_CALL: u8 = 0x05;
const CALL_REESTABLISHMENT: u8 = 0x06;
const MOBILE_ORIGINATED_CALL: u8 = 0x07;
const REGISTRATION: u8 = 0x80;
const ANSWER_TO_PAGING_2: u8 = 0x84;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EstablishmentCause {
    LocationUpdating,
    AnswerToPaging,
    EmergencyCall,
    CallReestablishment,
    MobileOriginatedCall,
    Registration,
    AnswerToPaging2,
    Other(u8),
}

impl EstablishmentCause {
    pub fn from_wire(value: u8) -> Self {
        match value {
            LOCATION_UPDATING => Self::LocationUpdating,
            ANSWER_TO_PAGING => Self::AnswerToPaging,
            EMERGENCY_CALL => Self::EmergencyCall,
            CALL_REESTABLISHMENT => Self::CallReestablishment,
            MOBILE_ORIGINATED_CALL => Self::MobileOriginatedCall,
            REGISTRATION => Self::Registration,
            ANSWER_TO_PAGING_2 => Self::AnswerToPaging2,
            other => Self::Other(other),
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Self::LocationUpdating => LOCATION_UPDATING,
            Self::AnswerToPaging => ANSWER_TO_PAGING,
            Self::EmergencyCall => EMERGENCY_CALL,
            Self::CallReestablishment => CALL_REESTABLISHMENT,
            Self::MobileOriginatedCall => MOBILE_ORIGINATED_CALL,
            Self::Registration => REGISTRATION,
            Self::AnswerToPaging2 => ANSWER_TO_PAGING_2,
            Self::Other(value) => value,
        }
    }

    pub fn is_defined(self) -> bool {
        !matches!(self, Self::Other(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ie::Reader;
    use crate::optional_ie::{OptionalIe, read_optional_ies};

    fn encode(values: &[OptionalIe]) -> Vec<u8> {
        let mut out = Vec::new();
        for value in values {
            value.push_to(&mut out).unwrap();
        }
        out
    }

    #[test]
    fn tagged_dispatch_fields_consume_fixed_lengths_and_keep_the_following_ie() {
        let raw = [
            0x54, 7, 0x55, 1, 0x57, 0x12, 0x34, 0x68, 0x84, 0x72, 9, 0, 0xFF,
        ];
        let mut reader = Reader::new(&raw);
        let parsed = read_optional_ies(&mut reader).unwrap();
        assert_eq!(
            parsed,
            [
                OptionalIe::TalkgroupIndex { value: 7 },
                OptionalIe::GroupCallModifier { modifier: 1 },
                OptionalIe::IndividualIdFragment { fragment: 0x1234 },
                OptionalIe::EstablishmentCause {
                    cause: EstablishmentCause::AnswerToPaging2
                },
                OptionalIe::ServiceAreaId { value: 9 }
            ]
        );
        assert!(parsed.iter().all(|value| !value.has_undecoded_elements()));
        assert_eq!(reader.rest(), &[0, 0xFF]);
        assert_eq!(encode(&parsed), raw[..11]);
        for raw in [
            vec![0x54],
            vec![0x55],
            vec![0x57],
            vec![0x57, 0x12],
            vec![0x68],
        ] {
            assert!(read_optional_ies(&mut Reader::new(&raw)).is_err());
        }
    }

    #[test]
    fn every_cause_modifier_and_talkgroup_index_retains_its_wire_value_and_confidence() {
        for value in 0..=u8::MAX {
            let raw = [0x54, value, 0x55, value, 0x68, value];
            let parsed = read_optional_ies(&mut Reader::new(&raw)).unwrap();
            assert_eq!(encode(&parsed), raw);
            assert_eq!(parsed[0].has_undecoded_elements(), value == 0);
            assert_eq!(parsed[1].has_undecoded_elements(), value > 1);
            assert_eq!(
                parsed[2].has_undecoded_elements(),
                ![0, 4, 5, 6, 7, 0x80, 0x84].contains(&value)
            );
            assert_eq!(EstablishmentCause::from_wire(value).wire(), value);
        }
        let invalid = OptionalIe::EstablishmentCause {
            cause: EstablishmentCause::Other(0x80),
        };
        assert!(invalid.push_to(&mut Vec::new()).is_err());
        for fragment in [0, 1, 0x1234, u16::MAX] {
            let value = OptionalIe::IndividualIdFragment { fragment };
            let raw = encode(std::slice::from_ref(&value));
            assert_eq!(read_optional_ies(&mut Reader::new(&raw)).unwrap(), [value]);
        }
    }

    #[test]
    fn named_establishment_causes_follow_the_standard_table_without_interpreting_option_87() {
        for (code, expected) in [
            (0, EstablishmentCause::LocationUpdating),
            (4, EstablishmentCause::AnswerToPaging),
            (5, EstablishmentCause::EmergencyCall),
            (6, EstablishmentCause::CallReestablishment),
            (7, EstablishmentCause::MobileOriginatedCall),
            (0x80, EstablishmentCause::Registration),
            (0x84, EstablishmentCause::AnswerToPaging2),
            (0x87, EstablishmentCause::Other(0x87)),
        ] {
            assert_eq!(EstablishmentCause::from_wire(code), expected);
        }
    }
}
