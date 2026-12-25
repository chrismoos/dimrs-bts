//! GSM 04.80 Tables 2.2–2.5 and 3.1 define call-independent SS message envelopes.

use serde::Serialize;

use super::{FacilityComponents, version::SsVersionIndicator};
use crate::call_control::CallCause;
use crate::codeset::{CodesetShift, CodesetState, ShiftedElement, ShiftedFields};
use crate::{L3Error, ProtocolDiscriminator, ie::Reader};

const TYPE_MASK: u8 = 0x3F;
const TYPE_EXTENSION: u8 = 0x80;
const SEQUENCE_BIT: u8 = 0x40;
const TI_MASK: u8 = 0x0F;
const TI_SHIFT: u32 = 4;
const IE_CAUSE: u8 = 0x08;
const IE_FACILITY: u8 = 0x1C;
const IE_VERSION: u8 = 0x7F;
const SINGLE_OCTET_IE: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
#[non_exhaustive]
pub enum SsMessageKind {
    Facility = 0x3A,
    Register = 0x3B,
    ReleaseComplete = 0x2A,
}

impl SsMessageKind {
    pub fn from_wire(value: u8) -> Option<Self> {
        if value & TYPE_EXTENSION != 0 {
            return None;
        }
        Some(match value & TYPE_MASK {
            0x3A => Self::Facility,
            0x3B => Self::Register,
            0x2A => Self::ReleaseComplete,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Facility => "SS Facility",
            Self::Register => "SS Register",
            Self::ReleaseComplete => "SS Release Complete",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "element", rename_all = "snake_case")]
#[non_exhaustive]
pub enum SsIe {
    Facility {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
    Cause(CallCause),
    Version(SsVersionIndicator),
    CodesetShift(ShiftedFields),
    ShiftedElement(ShiftedElement),
    Unknown {
        iei: u8,
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
    SingleOctet {
        value: u8,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SsMessage {
    pub kind: SsMessageKind,
    pub ies: Vec<SsIe>,
}

impl SsMessage {
    pub(crate) fn parse(message_type: u8, body: &[u8]) -> Result<Option<Self>, L3Error> {
        let Some(kind) = SsMessageKind::from_wire(message_type) else {
            return Ok(None);
        };
        let mut reader = Reader::new(body);
        let mut ies = Vec::new();
        if matches!(kind, SsMessageKind::Facility | SsMessageKind::Register) {
            if kind == SsMessageKind::Register {
                let iei = reader.u8()?;
                if iei != IE_FACILITY {
                    return Err(L3Error::NotEncodable {
                        field: "mandatory SS Register Facility IEI",
                        value: u32::from(iei),
                    });
                }
            }
            ies.push(SsIe::Facility {
                octets: reader.length_value()?.to_vec(),
            });
        }
        let mut codesets = CodesetState::default();
        while !reader.rest().is_empty() {
            if let Some(shift) = reader.peek().and_then(CodesetShift::from_wire) {
                reader.u8()?;
                let fields = codesets.shift(shift, reader.rest());
                let stop = fields.has_undecoded_elements();
                ies.push(SsIe::CodesetShift(fields));
                if stop {
                    break;
                }
                continue;
            }
            if !codesets.uses_default_codeset() {
                let (element, consumed) = codesets.unknown(reader.rest());
                let stop = element.is_unparsed();
                reader.take(consumed)?;
                ies.push(SsIe::ShiftedElement(element));
                if stop {
                    break;
                }
                continue;
            }
            codesets.finish_element();
            let iei = reader.u8()?;
            let element = if iei & SINGLE_OCTET_IE != 0 {
                SsIe::SingleOctet { value: iei }
            } else {
                let octets = reader.length_value()?;
                match iei {
                    IE_FACILITY => SsIe::Facility {
                        octets: octets.to_vec(),
                    },
                    IE_CAUSE if kind == SsMessageKind::ReleaseComplete => {
                        SsIe::Cause(CallCause::parse(octets)?)
                    }
                    IE_VERSION if kind == SsMessageKind::Register => {
                        SsIe::Version(SsVersionIndicator::parse(octets)?)
                    }
                    _ => SsIe::Unknown {
                        iei,
                        octets: octets.to_vec(),
                    },
                }
            };
            ies.push(element);
        }
        Ok(Some(Self { kind, ies }))
    }

    pub fn facility_components(&self) -> Vec<FacilityComponents> {
        self.ies
            .iter()
            .filter_map(|ie| match ie {
                SsIe::Facility { octets } => Some(FacilityComponents::parse(octets)),
                _ => None,
            })
            .collect()
    }

    pub fn has_undecoded_elements(&self) -> bool {
        if matches!(self.ies.last(), Some(SsIe::CodesetShift(_))) {
            return true;
        }
        let mut facilities = 0usize;
        let mut causes = 0usize;
        let mut versions = 0usize;
        for ie in &self.ies {
            match ie {
                SsIe::Facility { octets } => {
                    facilities += 1;
                    if FacilityComponents::parse(octets).has_undecoded_elements() {
                        return true;
                    }
                }
                SsIe::Cause(cause) => {
                    causes += 1;
                    if self.kind != SsMessageKind::ReleaseComplete || cause.has_undecoded_elements()
                    {
                        return true;
                    }
                }
                SsIe::Version(version) => {
                    versions += 1;
                    if self.kind != SsMessageKind::Register || version.has_undecoded_elements() {
                        return true;
                    }
                }
                SsIe::CodesetShift(fields) if !fields.has_undecoded_elements() => {}
                _ => return true,
            }
        }
        facilities > 1
            || causes > 1
            || versions > 1
            || (matches!(self.kind, SsMessageKind::Facility | SsMessageKind::Register)
                && facilities != 1)
            || (self.kind == SsMessageKind::Facility && self.ies.len() != 1)
    }

    /// GSM 04.80 §§3.3–3.4 retain the TI flag in bit 3 of ti and N(S) in message-type bit 7.
    pub fn encode(&self, ti: u8, sequence: bool) -> Result<Vec<u8>, L3Error> {
        crate::encode::fits(
            "SS transaction identifier",
            u32::from(ti),
            u32::from(TI_MASK),
        )?;
        let message_type = self.kind as u8 | if sequence { SEQUENCE_BIT } else { 0 };
        let mut out = vec![
            ti << TI_SHIFT | ProtocolDiscriminator::SupplementaryServices.wire(),
            message_type,
        ];
        let mut codesets = CodesetState::default();
        for (index, ie) in self.ies.iter().enumerate() {
            if !matches!(ie, SsIe::CodesetShift(_) | SsIe::ShiftedElement(_)) {
                codesets.encode_default()?;
            }
            match ie {
                SsIe::Facility { octets } => {
                    if index != 0 || self.kind != SsMessageKind::Facility {
                        out.push(IE_FACILITY);
                    }
                    crate::encode::push_length_value(&mut out, "SS Facility payload", octets)?;
                }
                SsIe::Cause(cause) => {
                    out.push(IE_CAUSE);
                    crate::encode::push_length_value(&mut out, "SS cause", &cause.encode()?)?;
                }
                SsIe::Version(version) => {
                    out.push(IE_VERSION);
                    crate::encode::push_length_value(&mut out, "SS version", &version.encode()?)?;
                }
                SsIe::CodesetShift(fields) => {
                    out.extend(codesets.encode_shift(fields, index + 1 == self.ies.len())?)
                }
                SsIe::ShiftedElement(element) => {
                    out.extend(codesets.encode_unknown(element, index + 1 == self.ies.len())?)
                }
                SsIe::Unknown { iei, octets } => {
                    out.push(*iei);
                    crate::encode::push_length_value(&mut out, "SS unknown IE", octets)?;
                }
                SsIe::SingleOctet { value } => out.push(*value),
            }
        }
        if Self::parse(message_type, &out[crate::header::HEADER_OCTETS..])?.as_ref() != Some(self) {
            return Err(L3Error::NotEncodable {
                field: "SS message field layout",
                value: out.len() as u32,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(message_type: u8, body: &[u8], partial: bool) -> SsMessage {
        let message = SsMessage::parse(message_type, body).unwrap().unwrap();
        assert_eq!(message.has_undecoded_elements(), partial);
        for ti in 0..=TI_MASK {
            for sequence in [false, true] {
                let encoded = message.encode(ti, sequence).unwrap();
                assert_eq!(encoded[0], ti << TI_SHIFT | 0x0B);
                assert_eq!(
                    encoded[1],
                    message_type | if sequence { SEQUENCE_BIT } else { 0 }
                );
                assert_eq!(&encoded[2..], body);
            }
        }
        message
    }

    #[test]
    fn mandatory_facility_layouts_and_release_fields_round_trip() {
        check(0x3A, &[5, 0xA2, 3, 2, 1, 7], false);
        check(0x3B, &[0x1C, 5, 0xA2, 3, 2, 1, 7, 0x7F, 1, 0], false);
        check(0x2A, &[], false);
        check(0x2A, &[8, 2, 0x82, 0x90, 0x1C, 5, 0xA2, 3, 2, 1, 7], false);
        check(0x3A, &[0], true);
        check(0x3B, &[0x1C, 0], true);
    }

    #[test]
    fn namespace_unknowns_duplicates_and_versions_remain_partial() {
        let message = check(0x2A, &[0x34, 2, 0x7F, 0], true);
        assert!(
            matches!(&message.ies[0], SsIe::Unknown { iei: 0x34, octets } if octets == &[0x7F, 0])
        );
        check(0x3B, &[0x1C, 5, 0xA2, 3, 2, 1, 7, 0x7F, 1, 1], true);
        check(0x3B, &[0x1C, 5, 0xA2, 3, 2, 1, 7, 0x7F, 2, 0, 0], true);
        check(0x2A, &[8, 2, 0x82, 0x90, 8, 2, 0x82, 0x90], true);
        check(0x2A, &[0x7F, 0], true);
        let shifted = check(0x2A, &[0x95, 0x1C, 5, 0xA2, 3, 2, 1, 7], true);
        assert!(shifted.facility_components().is_empty());
    }

    #[test]
    fn malformed_fields_and_invalid_encoder_projections_fail() {
        for (kind, body) in [
            (0x3A, &[][..]),
            (0x3A, &[2, 0]),
            (0x3B, &[0]),
            (0x3B, &[0x1C, 2, 0]),
            (0x3B, &[0x1C, 0, 0x7F, 0]),
            (0x2A, &[8, 0]),
        ] {
            assert!(
                SsMessage::parse(kind, body).is_err(),
                "{kind:02X} {body:02X?}"
            );
        }
        for kind in [0x17, 0xBA, 0xBB, 0xAA] {
            assert!(SsMessage::parse(kind, &[]).unwrap().is_none());
        }
        let missing = SsMessage {
            kind: SsMessageKind::Register,
            ies: vec![],
        };
        assert!(missing.encode(0, false).is_err());
        let alias = SsMessage {
            kind: SsMessageKind::ReleaseComplete,
            ies: vec![SsIe::Unknown {
                iei: IE_FACILITY,
                octets: vec![],
            }],
        };
        assert!(alias.encode(0, false).is_err());
        let oversized = SsMessage {
            kind: SsMessageKind::Facility,
            ies: vec![SsIe::Facility {
                octets: vec![0; 256],
            }],
        };
        assert!(oversized.encode(0, false).is_err());
        assert!(missing.encode(16, false).is_err());
    }
}
