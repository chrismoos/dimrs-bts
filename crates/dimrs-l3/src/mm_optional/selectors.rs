//! STD-32 Table 4.5.3.6-60 defines requested identity types. Other codes retain their value.

use serde::Serialize;

const IMSI: u8 = 1;
const IMEI: u8 = 2;
const TMSI: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum IdentityType {
    Imsi,
    Imei,
    Tmsi,
    Other(u8),
}

impl IdentityType {
    pub fn from_wire(value: u8) -> Self {
        match value {
            IMSI => Self::Imsi,
            IMEI => Self::Imei,
            TMSI => Self::Tmsi,
            other => Self::Other(other),
        }
    }
    pub fn wire(self) -> u8 {
        match self {
            Self::Imsi => IMSI,
            Self::Imei => IMEI,
            Self::Tmsi => TMSI,
            Self::Other(value) => value,
        }
    }
    pub fn is_defined(self) -> bool {
        !matches!(self, Self::Other(_))
    }
}
