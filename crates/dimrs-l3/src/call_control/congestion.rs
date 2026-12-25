//! GSM 04.08 Table 9.58 and §10.5.4.12 put the congestion level below a spare half octet.

use serde::Serialize;

const LEVEL_MASK: u8 = 0x0F;
const SPARE_SHIFT: u32 = 4;
const RECEIVER_READY: u8 = 0;
const RECEIVER_NOT_READY: u8 = 0x0F;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReceiverReadiness {
    Ready,
    NotReady,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CongestionIndicator {
    raw: u8,
    level: u8,
    spare_bits: u8,
    readiness: Option<ReceiverReadiness>,
}

impl CongestionIndicator {
    pub fn from_octet(raw: u8) -> Self {
        let level = raw & LEVEL_MASK;
        Self {
            raw,
            level,
            spare_bits: raw >> SPARE_SHIFT,
            readiness: match level {
                RECEIVER_READY => Some(ReceiverReadiness::Ready),
                RECEIVER_NOT_READY => Some(ReceiverReadiness::NotReady),
                _ => None,
            },
        }
    }

    pub fn octet(self) -> u8 {
        self.raw
    }

    pub fn level(self) -> u8 {
        self.level
    }

    pub fn spare_bits(self) -> u8 {
        self.spare_bits
    }

    pub fn readiness(self) -> Option<ReceiverReadiness> {
        self.readiness
    }

    pub fn has_undecoded_elements(self) -> bool {
        self.spare_bits != 0 || self.readiness.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_octets_preserve_reserved_levels_and_spare_bits() {
        for raw in u8::MIN..=u8::MAX {
            let indicator = CongestionIndicator::from_octet(raw);
            assert_eq!(indicator.octet(), raw);
            assert_eq!(indicator.level(), raw & LEVEL_MASK);
            assert_eq!(indicator.spare_bits(), raw >> SPARE_SHIFT);
            assert_eq!(
                indicator.has_undecoded_elements(),
                !matches!(raw, RECEIVER_READY | RECEIVER_NOT_READY)
            );
            assert_eq!(
                indicator.readiness().is_some(),
                matches!(raw & LEVEL_MASK, RECEIVER_READY | RECEIVER_NOT_READY)
            );
        }
    }
}
