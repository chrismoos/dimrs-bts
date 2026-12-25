use serde::Serialize;

use crate::L3Error;

const FIXED_BIT: u8 = 0x80;
const DESCRIPTION_MASK: u8 = 0x7F;

/// GSM 04.08 Table 10.89.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum NotificationDescription {
    UserSuspended,
    UserResumed,
    BearerChange,
}

/// GSM 04.08 Figure 10.87 fixes bit 8 to one, with the description in bits 7–1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct NotificationIndicator {
    pub raw: u8,
    pub description: Option<NotificationDescription>,
    pub fixed_bit_set: bool,
}

impl NotificationIndicator {
    pub fn from_octet(raw: u8) -> Self {
        Self {
            raw,
            description: match raw & DESCRIPTION_MASK {
                0 => Some(NotificationDescription::UserSuspended),
                1 => Some(NotificationDescription::UserResumed),
                2 => Some(NotificationDescription::BearerChange),
                _ => None,
            },
            fixed_bit_set: raw & FIXED_BIT != 0,
        }
    }

    pub fn octet(self) -> Result<u8, L3Error> {
        if Self::from_octet(self.raw) != self {
            return Err(L3Error::NotEncodable {
                field: "notification indicator projection",
                value: u32::from(self.raw),
            });
        }
        Ok(self.raw)
    }

    pub fn has_undecoded_elements(self) -> bool {
        !self.fixed_bit_set || self.description.is_none()
    }
}
