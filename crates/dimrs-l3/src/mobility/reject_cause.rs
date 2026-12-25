//! GSM 04.08 Table 10.66 defines reject causes for GSM MM messages.
//! Raw codes remain unchanged, including the 48–63 range and codes with receiver fallbacks.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
#[non_exhaustive]
pub enum GsmRejectCauseMeaning {
    ImsiUnknownInHlr = 2,
    IllegalMs = 3,
    ImsiUnknownInVlr = 4,
    ImeiNotAccepted = 5,
    IllegalMe = 6,
    PlmnNotAllowed = 11,
    LocationAreaNotAllowed = 12,
    RoamingNotAllowedInLocationArea = 13,
    NetworkFailure = 17,
    Congestion = 22,
    ServiceOptionNotSupported = 32,
    RequestedServiceOptionNotSubscribed = 33,
    ServiceOptionTemporarilyOutOfOrder = 34,
    CallCannotBeIdentified = 38,
    RetryUponEntryIntoNewCell = 48,
    SemanticallyIncorrectMessage = 95,
    InvalidMandatoryInformation = 96,
    MessageTypeNonexistentOrNotImplemented = 97,
    MessageTypeNotCompatibleWithProtocolState = 98,
    InformationElementNonexistentOrNotImplemented = 99,
    ConditionalInformationElementError = 100,
    MessageNotCompatibleWithProtocolState = 101,
    ProtocolErrorUnspecified = 111,
}

const RETRY_LAST: u8 = 63;
const NAMED: &[GsmRejectCauseMeaning] = &[
    GsmRejectCauseMeaning::ImsiUnknownInHlr,
    GsmRejectCauseMeaning::IllegalMs,
    GsmRejectCauseMeaning::ImsiUnknownInVlr,
    GsmRejectCauseMeaning::ImeiNotAccepted,
    GsmRejectCauseMeaning::IllegalMe,
    GsmRejectCauseMeaning::PlmnNotAllowed,
    GsmRejectCauseMeaning::LocationAreaNotAllowed,
    GsmRejectCauseMeaning::RoamingNotAllowedInLocationArea,
    GsmRejectCauseMeaning::NetworkFailure,
    GsmRejectCauseMeaning::Congestion,
    GsmRejectCauseMeaning::ServiceOptionNotSupported,
    GsmRejectCauseMeaning::RequestedServiceOptionNotSubscribed,
    GsmRejectCauseMeaning::ServiceOptionTemporarilyOutOfOrder,
    GsmRejectCauseMeaning::CallCannotBeIdentified,
    GsmRejectCauseMeaning::RetryUponEntryIntoNewCell,
    GsmRejectCauseMeaning::SemanticallyIncorrectMessage,
    GsmRejectCauseMeaning::InvalidMandatoryInformation,
    GsmRejectCauseMeaning::MessageTypeNonexistentOrNotImplemented,
    GsmRejectCauseMeaning::MessageTypeNotCompatibleWithProtocolState,
    GsmRejectCauseMeaning::InformationElementNonexistentOrNotImplemented,
    GsmRejectCauseMeaning::ConditionalInformationElementError,
    GsmRejectCauseMeaning::MessageNotCompatibleWithProtocolState,
    GsmRejectCauseMeaning::ProtocolErrorUnspecified,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GsmRejectCause {
    code: u8,
    meaning: Option<GsmRejectCauseMeaning>,
}

impl GsmRejectCause {
    pub fn from_wire(code: u8) -> Self {
        let retry = GsmRejectCauseMeaning::RetryUponEntryIntoNewCell;
        let meaning = if (retry as u8..=RETRY_LAST).contains(&code) {
            Some(retry)
        } else {
            NAMED.iter().copied().find(|meaning| *meaning as u8 == code)
        };
        Self { code, meaning }
    }

    pub fn wire(self) -> u8 {
        self.code
    }

    pub fn meaning(self) -> Option<GsmRejectCauseMeaning> {
        self.meaning
    }

    pub fn is_defined(self) -> bool {
        self.meaning.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gsm_reject_causes_preserve_raw_codes_without_normalizing_receiver_fallbacks() {
        for code in 0..=u8::MAX {
            let value = GsmRejectCause::from_wire(code);
            assert_eq!(value.wire(), code);
            assert_eq!(
                value.is_defined(),
                matches!(code,
                2..=6 | 11..=13 | 17 | 22 | 32..=34 | 38 | 48..=63 | 95..=101 | 111)
            );
        }
        assert_eq!(
            GsmRejectCause::from_wire(33).meaning(),
            Some(GsmRejectCauseMeaning::RequestedServiceOptionNotSubscribed)
        );
        assert_eq!(
            GsmRejectCause::from_wire(48).meaning(),
            GsmRejectCause::from_wire(63).meaning()
        );
        assert_eq!(GsmRejectCause::from_wire(255).meaning(), None);
    }
}
