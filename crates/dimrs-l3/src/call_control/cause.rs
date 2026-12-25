//! GSM 04.08 §10.5.4.11, Figure 10.77 and Table 10.86 define cause framing and diagnostics.

use serde::Serialize;

use crate::{L3Error, ie::Reader};

const EXTENSION: u8 = 0x80;
const VALUE_MASK: u8 = 0x7F;
const CODING_MASK: u8 = 0x60;
const CODING_SHIFT: u32 = 5;
const LOCATION_MASK: u8 = 0x0F;
const SPARE: u8 = 0x10;
const Q931_CODING: u8 = 0;
const GSM_CODING: u8 = 3;
const MESSAGE_NOT_IMPLEMENTED: u8 = 97;
const MESSAGE_INCOMPATIBLE: u8 = 98;
const MESSAGE_STATE_INCOMPATIBLE: u8 = 101;
const TIMER_EXPIRY: u8 = 102;
const TIMER_DIGITS: usize = 3;
const LOCATIONS: [u8; 8] = [0, 1, 2, 3, 4, 5, 7, 10];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CauseDiagnostic {
    MessageType { message_type: u8 },
    TimerExpiry { timer: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CallCause {
    pub coding_standard: u8,
    pub location: u8,
    pub recommendation: Option<u8>,
    pub value: u8,
    pub diagnostics: Vec<u8>,
    pub diagnostic: Option<CauseDiagnostic>,
    pub extension_complete: bool,
    pub octets: Vec<u8>,
}

impl CallCause {
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(octets);
        let first = reader.u8()?;
        let recommendation_octet = if first & EXTENSION == 0 {
            Some(reader.u8()?)
        } else {
            None
        };
        let cause = reader.u8()?;
        let value = cause & VALUE_MASK;
        let coding_standard = (first & CODING_MASK) >> CODING_SHIFT;
        let extension_complete = cause & EXTENSION != 0
            && recommendation_octet.is_none_or(|value| value & EXTENSION != 0);
        let diagnostics = reader.rest().to_vec();
        let diagnostic = if coding_standard == GSM_CODING
            && extension_complete
            && recommendation_octet.is_none()
        {
            match value {
                MESSAGE_NOT_IMPLEMENTED | MESSAGE_INCOMPATIBLE | MESSAGE_STATE_INCOMPATIBLE
                    if diagnostics.len() == 1 =>
                {
                    Some(CauseDiagnostic::MessageType {
                        message_type: diagnostics[0],
                    })
                }
                TIMER_EXPIRY
                    if diagnostics.len() == TIMER_DIGITS
                        && diagnostics.iter().all(u8::is_ascii_digit) =>
                {
                    Some(CauseDiagnostic::TimerExpiry {
                        timer: format!(
                            "T{}",
                            diagnostics
                                .iter()
                                .map(|byte| char::from(*byte))
                                .collect::<String>()
                        ),
                    })
                }
                _ => None,
            }
        } else {
            None
        };
        Ok(Self {
            coding_standard,
            location: first & LOCATION_MASK,
            recommendation: recommendation_octet.map(|octet| octet & VALUE_MASK),
            value,
            diagnostics,
            diagnostic,
            extension_complete,
            octets: octets.to_vec(),
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.extension_complete
            || self.octets.first().is_none_or(|octet| octet & SPARE != 0)
            || !LOCATIONS.contains(&self.location)
            || !matches!(self.coding_standard, Q931_CODING | GSM_CODING)
            || self.recommendation.is_some()
            || (!self.diagnostics.is_empty() && self.diagnostic.is_none())
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        if Self::parse(&self.octets)? != *self {
            return Err(L3Error::NotEncodable {
                field: "call cause field projections",
                value: u32::from(self.value),
            });
        }
        Ok(self.octets.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gsm_diagnostics_decode_timer_and_rejected_message_without_assuming_other_standards() {
        let raw = [0xE2, 0xE6, b'3', b'0', b'8'];
        let cause = CallCause::parse(&raw).unwrap();
        assert_eq!(
            cause.diagnostic,
            Some(CauseDiagnostic::TimerExpiry {
                timer: "T308".into()
            })
        );
        assert!(!cause.has_undecoded_elements());
        assert_eq!(cause.encode().unwrap(), raw);
        for value in [
            MESSAGE_NOT_IMPLEMENTED,
            MESSAGE_INCOMPATIBLE,
            MESSAGE_STATE_INCOMPATIBLE,
        ] {
            let cause = CallCause::parse(&[0xE2, EXTENSION | value, 0x35]).unwrap();
            assert_eq!(
                cause.diagnostic,
                Some(CauseDiagnostic::MessageType { message_type: 0x35 })
            );
            assert!(!cause.has_undecoded_elements());
        }
        let cause = CallCause::parse(&[0x82, 0xE6, b'3', b'0', b'8']).unwrap();
        assert_eq!(cause.diagnostic, None);
        assert!(cause.has_undecoded_elements());
    }

    #[test]
    fn unknown_diagnostics_spare_bits_and_incomplete_extensions_remain_partial_and_reencodable() {
        for raw in [
            vec![0xE2, 0xE6, b'3', b'0'],
            vec![0xE2, 0xE6, b'3', b'0', 0xB8],
            vec![0xE2, 0x90, 0xAA],
            vec![0xE2, 0x66],
            vec![0xF2, 0x90],
            vec![0xA2, 0x90],
            vec![0x02, 0x80, 0x90],
            vec![0x02, 0, 0x90],
        ] {
            let cause = CallCause::parse(&raw).unwrap();
            assert!(cause.has_undecoded_elements(), "{raw:?}");
            assert_eq!(cause.encode().unwrap(), raw);
        }
        for raw in [vec![], vec![0x82], vec![0x02, 0x80]] {
            assert!(CallCause::parse(&raw).is_err());
        }
        let mut inconsistent = CallCause::parse(&[0x82, 0x90]).unwrap();
        inconsistent.value = 17;
        assert!(inconsistent.encode().is_err());
    }
}
