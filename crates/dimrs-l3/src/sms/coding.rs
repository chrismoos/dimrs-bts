//! TS 23.038 §4 defines SMS DCS groups. TS 23.040 §9.2.3.16 defines their length units.

use serde::Serialize;

const GENERAL_GROUP_LIMIT: u8 = 0x80;
const AUTOMATIC_DELETION: u8 = 0x40;
const BINARY_ALPHABET: u8 = 0x04;
const UCS2_ALPHABET: u8 = 0x08;
const GROUP_SHIFT: u32 = 4;
const WAITING_DISCARD_GROUP: u8 = 0x0C;
const WAITING_UCS2_GROUP: u8 = 0x0E;
const CLASS_GROUP: u8 = 0x0F;
const COMPRESSED: u8 = 0x20;
const CLASS_PRESENT: u8 = 0x10;
const ALPHABET_MASK: u8 = 0x0C;
const CLASS_MASK: u8 = 0x03;
const RESERVED_MWI: u8 = 0x04;
const WAITING_ACTIVE: u8 = 0x08;
const RESERVED_CLASS: u8 = 0x08;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Alphabet {
    Gsm7,
    Binary,
    Ucs2,
    IdenAscii,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitingKind {
    Voicemail,
    Fax,
    Email,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MessageWaiting {
    pub active: bool,
    pub discard_message: bool,
    pub kind: WaitingKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Coding {
    pub raw: u8,
    pub alphabet: Alphabet,
    pub compressed: bool,
    pub automatic_deletion: bool,
    pub message_class: Option<u8>,
    pub waiting: Option<MessageWaiting>,
    pub reserved: bool,
}

impl Coding {
    pub fn from_octet(raw: u8) -> Self {
        let mut coding = Self {
            raw,
            alphabet: Alphabet::Gsm7,
            compressed: false,
            automatic_deletion: false,
            message_class: None,
            waiting: None,
            reserved: false,
        };
        if raw < GENERAL_GROUP_LIMIT {
            coding.compressed = raw & COMPRESSED != 0;
            coding.automatic_deletion = raw & AUTOMATIC_DELETION != 0;
            coding.message_class = (raw & CLASS_PRESENT != 0).then_some(raw & CLASS_MASK);
            coding.alphabet = match raw & ALPHABET_MASK {
                0 => Alphabet::Gsm7,
                BINARY_ALPHABET => Alphabet::Binary,
                UCS2_ALPHABET => Alphabet::Ucs2,
                _ => {
                    coding.reserved = true;
                    Alphabet::Gsm7
                }
            };
            coding.reserved |= raw & CLASS_PRESENT == 0 && raw & CLASS_MASK != 0;
            if coding.reserved {
                coding.alphabet = Alphabet::Gsm7;
            }
            return coding;
        }
        match raw >> GROUP_SHIFT {
            WAITING_DISCARD_GROUP..=WAITING_UCS2_GROUP => {
                coding.alphabet = if raw >> GROUP_SHIFT == WAITING_UCS2_GROUP {
                    Alphabet::Ucs2
                } else {
                    Alphabet::Gsm7
                };
                coding.waiting = Some(MessageWaiting {
                    active: raw & WAITING_ACTIVE != 0,
                    discard_message: raw >> GROUP_SHIFT == WAITING_DISCARD_GROUP,
                    kind: match raw & CLASS_MASK {
                        0 => WaitingKind::Voicemail,
                        1 => WaitingKind::Fax,
                        2 => WaitingKind::Email,
                        _ => WaitingKind::Other,
                    },
                });
                coding.reserved = raw & RESERVED_MWI != 0;
            }
            CLASS_GROUP => {
                coding.alphabet = if raw == super::IDEN_ASCII_DCS {
                    Alphabet::IdenAscii
                } else if raw & BINARY_ALPHABET != 0 {
                    Alphabet::Binary
                } else {
                    Alphabet::Gsm7
                };
                coding.message_class = Some(raw & CLASS_MASK);
                coding.reserved = raw & RESERVED_CLASS != 0;
            }
            _ => coding.reserved = true,
        }
        if coding.reserved {
            coding.alphabet = Alphabet::Gsm7;
        }
        coding
    }

    pub fn uses_septet_length(self) -> bool {
        self.alphabet == Alphabet::Gsm7 && !self.compressed
    }

    pub fn is_partial(self) -> bool {
        self.reserved || self.compressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_define_alphabet_length_class_and_waiting_independently() {
        for raw in 0..=u8::MAX {
            let coding = Coding::from_octet(raw);
            assert_eq!(coding.raw, raw);
            if raw < GENERAL_GROUP_LIMIT {
                assert_eq!(coding.compressed, raw & COMPRESSED != 0);
                assert_eq!(coding.automatic_deletion, raw & AUTOMATIC_DELETION != 0);
                assert_eq!(
                    coding.message_class,
                    (raw & CLASS_PRESENT != 0).then_some(raw & CLASS_MASK)
                );
            }
        }
        assert_eq!(Coding::from_octet(0x10).message_class, Some(0));
        assert_eq!(Coding::from_octet(0xF2).alphabet, Alphabet::Gsm7);
        assert_eq!(Coding::from_octet(0xF6).alphabet, Alphabet::Binary);
        assert_eq!(Coding::from_octet(0xF7).alphabet, Alphabet::IdenAscii);
        assert_eq!(
            Coding::from_octet(0xD8).waiting,
            Some(MessageWaiting {
                active: true,
                discard_message: false,
                kind: WaitingKind::Voicemail,
            })
        );
        assert_eq!(
            Coding::from_octet(0xC1).waiting.unwrap().kind,
            WaitingKind::Fax
        );
        assert!(Coding::from_octet(0xC1).waiting.unwrap().discard_message);
        assert_eq!(Coding::from_octet(0xEA).alphabet, Alphabet::Ucs2);
        for raw in [0x20, 0x28, 0x60, 0x68] {
            assert!(!Coding::from_octet(raw).uses_septet_length());
            assert!(Coding::from_octet(raw).is_partial());
        }
        for raw in [0x0C, 0x80, 0xBF, 0xC4, 0xF8] {
            assert!(Coding::from_octet(raw).reserved);
        }
    }
}
