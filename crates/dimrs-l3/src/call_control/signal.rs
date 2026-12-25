//! GSM 04.08 Table 10.92 defines the complete Signal value octet.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
#[non_exhaustive]
pub enum GsmSignalMeaning {
    DialToneOn = 0x00,
    RingBackToneOn = 0x01,
    InterceptToneOn = 0x02,
    NetworkCongestionToneOn = 0x03,
    BusyToneOn = 0x04,
    ConfirmToneOn = 0x05,
    AnswerToneOn = 0x06,
    CallWaitingToneOn = 0x07,
    OffHookWarningToneOn = 0x08,
    TonesOff = 0x3F,
    AlertingOff = 0x4F,
}

const NAMED: &[GsmSignalMeaning] = &[
    GsmSignalMeaning::DialToneOn,
    GsmSignalMeaning::RingBackToneOn,
    GsmSignalMeaning::InterceptToneOn,
    GsmSignalMeaning::NetworkCongestionToneOn,
    GsmSignalMeaning::BusyToneOn,
    GsmSignalMeaning::ConfirmToneOn,
    GsmSignalMeaning::AnswerToneOn,
    GsmSignalMeaning::CallWaitingToneOn,
    GsmSignalMeaning::OffHookWarningToneOn,
    GsmSignalMeaning::TonesOff,
    GsmSignalMeaning::AlertingOff,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GsmSignal {
    code: u8,
    meaning: Option<GsmSignalMeaning>,
}

impl GsmSignal {
    pub fn new(meaning: GsmSignalMeaning) -> Self {
        Self {
            code: meaning as u8,
            meaning: Some(meaning),
        }
    }

    pub fn from_wire(code: u8) -> Self {
        Self {
            code,
            meaning: NAMED.iter().copied().find(|meaning| *meaning as u8 == code),
        }
    }

    pub fn wire(self) -> u8 {
        self.code
    }

    pub fn meaning(self) -> Option<GsmSignalMeaning> {
        self.meaning
    }

    pub fn is_defined(self) -> bool {
        self.meaning.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DcchL3Body, DcchL3Message};

    #[test]
    fn signal_values_match_gsm_table_without_masking_reserved_bits() {
        for (code, meaning) in [
            (0, GsmSignalMeaning::DialToneOn),
            (1, GsmSignalMeaning::RingBackToneOn),
            (2, GsmSignalMeaning::InterceptToneOn),
            (3, GsmSignalMeaning::NetworkCongestionToneOn),
            (4, GsmSignalMeaning::BusyToneOn),
            (5, GsmSignalMeaning::ConfirmToneOn),
            (6, GsmSignalMeaning::AnswerToneOn),
            (7, GsmSignalMeaning::CallWaitingToneOn),
            (8, GsmSignalMeaning::OffHookWarningToneOn),
            (0x3F, GsmSignalMeaning::TonesOff),
            (0x4F, GsmSignalMeaning::AlertingOff),
        ] {
            let signal = GsmSignal::new(meaning);
            assert_eq!(signal.wire(), code);
            assert_eq!(GsmSignal::from_wire(code), signal);
            assert_eq!(signal.meaning(), Some(meaning));
        }
        for code in 0..=u8::MAX {
            let signal = GsmSignal::from_wire(code);
            assert_eq!(signal.wire(), code);
            assert_eq!(signal.is_defined(), matches!(code, 0..=8 | 0x3F | 0x4F));
            for ti in [0, 8, 15] {
                for sequence in [false, true] {
                    for kind in [1, 5] {
                        let raw = [
                            ti << 4 | 3,
                            kind | if sequence { 0x40 } else { 0 },
                            0x34,
                            code,
                        ];
                        let parsed = DcchL3Message::parse(&raw).unwrap();
                        let mut encoded = match parsed.body {
                            DcchL3Body::CallControl(call) => {
                                assert_eq!(call.has_undecoded_elements(), !signal.is_defined());
                                call.encode(ti, sequence).unwrap()
                            }
                            DcchL3Body::Setup(setup) => {
                                assert_eq!(setup.ies[0].signal(), Some(signal));
                                setup.encode(ti).unwrap()
                            }
                            _ => panic!("call-control message expected"),
                        };
                        encoded[1] |= if sequence { 0x40 } else { 0 };
                        assert_eq!(encoded, raw);
                    }
                }
            }
        }
    }
}
