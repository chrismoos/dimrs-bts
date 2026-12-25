//! GSM 04.08 §§10.5.4.1–3 define call-control codeset shifts.

use serde::Serialize;

use crate::L3Error;

const SHIFT_MASK: u8 = 0xF0;
const SHIFT_IDENTIFIER: u8 = 0x90;
const NON_LOCKING: u8 = 0x08;
const CODESET_MASK: u8 = 0x07;
const DEFAULT_CODESET: u8 = 0;
const NATIONAL_CODESET: u8 = 5;
const SINGLE_OCTET_IE: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ShiftMode {
    Locking,
    NonLocking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CodesetShift {
    raw: u8,
    mode: ShiftMode,
    codeset: u8,
}

impl CodesetShift {
    pub fn from_wire(raw: u8) -> Option<Self> {
        (raw & SHIFT_MASK == SHIFT_IDENTIFIER).then_some(Self {
            raw,
            mode: if raw & NON_LOCKING == 0 {
                ShiftMode::Locking
            } else {
                ShiftMode::NonLocking
            },
            codeset: raw & CODESET_MASK,
        })
    }

    pub fn wire(self) -> u8 {
        self.raw
    }

    pub fn mode(self) -> ShiftMode {
        self.mode
    }

    pub fn codeset(self) -> u8 {
        self.codeset
    }

    pub fn is_defined(self) -> bool {
        self.codeset >= NATIONAL_CODESET || self.uses_default_codeset()
    }

    pub fn uses_default_codeset(self) -> bool {
        self.mode == ShiftMode::NonLocking && self.codeset == DEFAULT_CODESET
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ShiftDisposition {
    Applied,
    OverridesNonLocking,
    ReservedCodeset,
    InvalidLockingTransition,
    UnsupportedNonLockingSequence,
}

impl ShiftDisposition {
    fn is_applied(self) -> bool {
        matches!(self, Self::Applied | Self::OverridesNonLocking)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShiftedFields {
    pub shift: CodesetShift,
    pub disposition: ShiftDisposition,
    pub unparsed_octets: Vec<u8>,
}

impl ShiftedFields {
    pub fn has_undecoded_elements(&self) -> bool {
        !self.disposition.is_applied() || !self.unparsed_octets.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "format", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ShiftedValue {
    SingleOctet { value: u8 },
    LengthDelimited { iei: u8, octets: Vec<u8> },
    Unparsed { octets: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ShiftedElement {
    pub codeset: u8,
    pub value: ShiftedValue,
}

impl ShiftedElement {
    pub(crate) fn is_unparsed(&self) -> bool {
        matches!(self.value, ShiftedValue::Unparsed { .. })
    }
}

#[derive(Default)]
pub(crate) struct CodesetState {
    locked: u8,
    temporary: Option<u8>,
}

impl CodesetState {
    pub(crate) fn current(&self) -> u8 {
        self.temporary.unwrap_or(self.locked)
    }

    pub(crate) fn uses_default_codeset(&self) -> bool {
        self.current() == DEFAULT_CODESET
    }

    pub(crate) fn finish_element(&mut self) {
        self.temporary = None;
    }

    pub(crate) fn shift(&mut self, shift: CodesetShift, remaining: &[u8]) -> ShiftedFields {
        let disposition = if !shift.is_defined() {
            ShiftDisposition::ReservedCodeset
        } else {
            match shift.mode() {
                ShiftMode::Locking if shift.codeset() <= self.locked => {
                    ShiftDisposition::InvalidLockingTransition
                }
                ShiftMode::Locking => {
                    self.locked = shift.codeset();
                    // GSM 04.08 §10.5.4.3 makes a following locking shift supersede a temporary shift.
                    if self.temporary.take().is_some() {
                        ShiftDisposition::OverridesNonLocking
                    } else {
                        ShiftDisposition::Applied
                    }
                }
                ShiftMode::NonLocking if self.temporary.is_some() => {
                    ShiftDisposition::UnsupportedNonLockingSequence
                }
                ShiftMode::NonLocking => {
                    self.temporary = Some(shift.codeset());
                    ShiftDisposition::Applied
                }
            }
        };
        ShiftedFields {
            shift,
            disposition,
            unparsed_octets: if disposition.is_applied() {
                Vec::new()
            } else {
                remaining.to_vec()
            },
        }
    }

    pub(crate) fn unknown(&mut self, remaining: &[u8]) -> (ShiftedElement, usize) {
        let codeset = self.current();
        // GSM 04.08 §10.5 defines one-octet and TLV fallbacks for unknown IEIs.
        let (value, consumed) = if remaining[0] & SINGLE_OCTET_IE != 0 {
            (
                ShiftedValue::SingleOctet {
                    value: remaining[0],
                },
                1,
            )
        } else if remaining.len() >= 2 && remaining.len() >= 2 + usize::from(remaining[1]) {
            let consumed = 2 + usize::from(remaining[1]);
            (
                ShiftedValue::LengthDelimited {
                    iei: remaining[0],
                    octets: remaining[2..consumed].to_vec(),
                },
                consumed,
            )
        } else {
            (
                ShiftedValue::Unparsed {
                    octets: remaining.to_vec(),
                },
                remaining.len(),
            )
        };
        self.finish_element();
        (ShiftedElement { codeset, value }, consumed)
    }

    pub(crate) fn encode_default(&mut self) -> Result<(), L3Error> {
        if self.current() != DEFAULT_CODESET {
            return Err(L3Error::NotEncodable {
                field: "default element in shifted codeset",
                value: u32::from(self.current()),
            });
        }
        self.finish_element();
        Ok(())
    }

    pub(crate) fn encode_shift(
        &mut self,
        fields: &ShiftedFields,
        last: bool,
    ) -> Result<Vec<u8>, L3Error> {
        let expected = self.shift(fields.shift, &fields.unparsed_octets);
        if expected != *fields || (!fields.disposition.is_applied() && !last) {
            return Err(L3Error::NotEncodable {
                field: "codeset shift state",
                value: u32::from(fields.shift.wire()),
            });
        }
        let mut out = vec![fields.shift.wire()];
        out.extend_from_slice(&fields.unparsed_octets);
        Ok(out)
    }

    pub(crate) fn encode_unknown(
        &mut self,
        element: &ShiftedElement,
        last: bool,
    ) -> Result<Vec<u8>, L3Error> {
        if self.current() == DEFAULT_CODESET
            || self.current() != element.codeset
            || (element.is_unparsed() && !last)
        {
            return Err(L3Error::NotEncodable {
                field: "shifted element codeset",
                value: u32::from(element.codeset),
            });
        }
        let out = match &element.value {
            ShiftedValue::SingleOctet { value } => vec![*value],
            ShiftedValue::LengthDelimited { iei, octets } => {
                let mut out = vec![*iei];
                crate::encode::push_length_value(&mut out, "shifted information element", octets)?;
                out
            }
            ShiftedValue::Unparsed { octets } => octets.clone(),
        };
        if out.is_empty() || CodesetShift::from_wire(out[0]).is_some() {
            return Err(L3Error::NotEncodable {
                field: "shifted element identifier",
                value: out.len() as u32,
            });
        }
        let (expected, consumed) = self.unknown(&out);
        if expected != *element || consumed != out.len() {
            return Err(L3Error::NotEncodable {
                field: "shifted element layout",
                value: out.len() as u32,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dcch::{Setup, SetupIe};
    use crate::{DcchL3Body, DcchL3Message};

    fn setup(raw: &[u8]) -> Setup {
        let DcchL3Body::Setup(setup) = DcchL3Message::parse(raw).unwrap().body else {
            panic!("Setup")
        };
        setup
    }

    fn roundtrip(body: &[u8]) {
        for ti in 0..=15 {
            for sequence in [false, true] {
                for message_type in [1, 5] {
                    let mut raw = vec![ti << 4 | 3, message_type | if sequence { 0x40 } else { 0 }];
                    raw.extend_from_slice(body);
                    let parsed = DcchL3Message::parse(&raw).unwrap();
                    let encoded = match parsed.body {
                        DcchL3Body::Setup(setup) => {
                            setup.encode_with_sequence(ti, sequence).unwrap()
                        }
                        DcchL3Body::CallControl(call) => call.encode(ti, sequence).unwrap(),
                        _ => panic!("call message"),
                    };
                    assert_eq!(encoded, raw);
                }
            }
        }
    }

    #[test]
    fn locking_codesets_and_temporary_default_restore_preserve_namespace_boundaries() {
        let body = [
            0x95, 0x5C, 3, 0x81, 0x21, 0xF3, 0x98, 0x5E, 3, 0x81, 0x54, 0xF6, 0x5E, 3, 0x81, 0x87,
            0xF9,
        ];
        let mut raw = vec![3, 5];
        raw.extend(body);
        let decoded = setup(&raw);
        assert!(decoded.calling().is_none());
        assert_eq!(decoded.called(), Some("456"));
        let codesets = decoded
            .ies
            .iter()
            .filter_map(|ie| match ie {
                SetupIe::ShiftedElement(element) => Some(element.codeset),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(codesets, [5, 5]);
        roundtrip(&body);
        let next = setup(&[3, 5, 0x5E, 3, 0x81, 0x21, 0xF3]);
        assert_eq!(next.called(), Some("123"));
    }

    #[test]
    fn ascending_locks_and_locking_after_temporary_shifts_match_specification_state() {
        for body in [
            vec![0x95, 0xA1, 0x96, 0xA2, 0x97, 0xA3],
            vec![0x9D, 0x96, 0xA1, 0x98, 0x34, 0x3F, 0xA2],
            vec![0x97, 0x9D, 0xA1, 0xA2],
        ] {
            roundtrip(&body);
            let mut raw = vec![3, 5];
            raw.extend(&body);
            let decoded = setup(&raw);
            let elements = decoded
                .ies
                .iter()
                .filter_map(|ie| match ie {
                    SetupIe::ShiftedElement(element) => Some(element.codeset),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if body[0] == 0x95 {
                assert_eq!(elements, [5, 6, 7]);
            } else if body[0] == 0x97 {
                assert_eq!(elements, [5, 7]);
            } else {
                assert_eq!(elements, [6, 6]);
                let SetupIe::CodesetShift(fields) = &decoded.ies[1] else {
                    panic!("shift")
                };
                assert_eq!(fields.disposition, ShiftDisposition::OverridesNonLocking);
                assert!(matches!(decoded.ies[4], SetupIe::Signal { value: 0x3F }));
            }
        }
    }

    #[test]
    fn reserved_decreasing_and_unverified_shift_sequences_keep_opaque_remainders() {
        for (body, disposition) in [
            (vec![0x91, 0x5E, 0xFF], ShiftDisposition::ReservedCodeset),
            (
                vec![0x95, 0x95, 0x5E, 0xFF],
                ShiftDisposition::InvalidLockingTransition,
            ),
            (
                vec![0x96, 0x95, 0x5E, 0xFF],
                ShiftDisposition::InvalidLockingTransition,
            ),
            (
                vec![0x9D, 0x9E, 0x5E, 0xFF],
                ShiftDisposition::UnsupportedNonLockingSequence,
            ),
        ] {
            roundtrip(&body);
            let mut raw = vec![3, 5];
            raw.extend(&body);
            let decoded = setup(&raw);
            let SetupIe::CodesetShift(fields) = decoded.ies.last().unwrap() else {
                panic!("shift")
            };
            assert_eq!(fields.disposition, disposition);
            assert_eq!(fields.unparsed_octets, [0x5E, 0xFF]);
            assert!(decoded.called().is_none());
        }
    }

    #[test]
    fn all_shift_octets_and_unknown_fallback_lengths_reencode_exactly() {
        for shift in 0..=u8::MAX {
            assert_eq!(
                CodesetShift::from_wire(shift).is_some(),
                (0x90..=0x9F).contains(&shift)
            );
            if let Some(value) = CodesetShift::from_wire(shift) {
                assert_eq!(value.wire(), shift);
                assert_eq!(value.codeset(), shift & 7);
                assert_eq!(
                    value.mode(),
                    if shift & 8 == 0 {
                        ShiftMode::Locking
                    } else {
                        ShiftMode::NonLocking
                    }
                );
                assert_eq!(
                    value.is_defined(),
                    matches!(shift, 0x95..=0x98 | 0x9D..=0x9F)
                );
            }
        }
        for shift in 0x90..=0x9F {
            roundtrip(&[shift]);
            roundtrip(&[shift, 0x34, 0x3F]);
        }
        for shift in [0x95, 0x96, 0x97, 0x9D, 0x9E, 0x9F] {
            for value in (0x80..=0xFF).filter(|value| !(0x90..=0x9F).contains(value)) {
                roundtrip(&[shift, value]);
            }
            for length in [0, 1, 3, 255] {
                let mut body = vec![shift, 0x5C, length];
                body.extend(std::iter::repeat_n(0x95, usize::from(length)));
                roundtrip(&body);
            }
        }
    }

    #[test]
    fn temporary_shift_fallback_does_not_scan_payloads_or_hide_later_default_fields() {
        for shift in [0x9D, 0x9E, 0x9F] {
            for length in [0, 1, 3, 255] {
                let mut raw = vec![3, 5, shift, 0x5C, length];
                raw.extend(std::iter::repeat_n(0x95, usize::from(length)));
                raw.extend([0x5E, 3, 0x81, 0x21, 0xF3]);
                let decoded = setup(&raw);
                assert!(decoded.calling().is_none());
                assert_eq!(decoded.called(), Some("123"));
                assert_eq!(decoded.encode(0).unwrap(), raw);
            }
        }
        for body in [
            vec![0x95, 0x5C],
            vec![0x95, 0x5C, 0xFF, 0x98, 0x5E, 0],
            vec![0x9E, 0x5C, 0xFF],
        ] {
            let mut raw = vec![3, 5];
            raw.extend(&body);
            let decoded = setup(&raw);
            assert!(decoded.called().is_none());
            let SetupIe::ShiftedElement(element) = decoded.ies.last().unwrap() else {
                panic!("unknown")
            };
            assert!(element.is_unparsed());
            roundtrip(&body);
        }
    }

    #[test]
    fn encoders_reject_default_semantics_and_wrong_state_in_locked_codesets() {
        let mut decoded = setup(&[3, 5, 0x95, 0xA1]);
        decoded
            .ies
            .push(SetupIe::called_party("123".into(), vec![0x81]).unwrap());
        assert!(decoded.encode(0).is_err());
        decoded.ies.pop();
        let SetupIe::ShiftedElement(element) = &mut decoded.ies[1] else {
            panic!("unknown")
        };
        element.codeset = 6;
        assert!(decoded.encode(0).is_err());
        let mut decoded = setup(&[3, 5, 0x95, 0x95]);
        let SetupIe::CodesetShift(fields) = &mut decoded.ies[1] else {
            panic!("shift")
        };
        fields.disposition = ShiftDisposition::Applied;
        assert!(decoded.encode(0).is_err());
        let mut decoded = setup(&[3, 5, 0x95, 0x5C]);
        decoded.ies.push(SetupIe::CodesetShift(ShiftedFields {
            shift: CodesetShift::from_wire(0x98).unwrap(),
            disposition: ShiftDisposition::Applied,
            unparsed_octets: vec![],
        }));
        assert!(decoded.encode(0).is_err());
        for shift in 0x90..=0x9F {
            let decoded = Setup {
                ies: vec![SetupIe::Other {
                    iei: shift,
                    octets: vec![],
                }],
            };
            assert!(decoded.encode(0).is_err());
        }
    }
    #[test]
    fn call_encoder_validates_shift_context_and_unknown_element_layout() {
        use crate::call_control::CallControlIe;
        let DcchL3Body::CallControl(mut call) =
            DcchL3Message::parse(&[3, 1, 0x95, 0xA1]).unwrap().body
        else {
            panic!("CC")
        };
        call.ies.push(CallControlIe::Signal { value: 0x3F });
        assert!(call.encode(0, false).is_err());
        call.ies.pop();
        for element in [
            ShiftedElement {
                codeset: 6,
                value: ShiftedValue::SingleOctet { value: 0xA1 },
            },
            ShiftedElement {
                codeset: 5,
                value: ShiftedValue::SingleOctet { value: 0x95 },
            },
            ShiftedElement {
                codeset: 5,
                value: ShiftedValue::LengthDelimited {
                    iei: 0xA1,
                    octets: vec![],
                },
            },
        ] {
            call.ies[1] = CallControlIe::ShiftedElement(element);
            assert!(call.encode(0, false).is_err());
        }
    }
}
