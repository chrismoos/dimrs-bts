//! GSM 04.80 §3.7.2 defines the SS version indicator's first octet and ignored extensions.

use serde::Serialize;

use crate::{L3Error, ie::Reader};

pub(crate) const IEI: u8 = 0x7F;
const PHASE_2: u8 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SsVersionIndicator {
    pub version_octet: u8,
    pub phase2_explicit: bool,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub unparsed_extensions: Vec<u8>,
}

impl SsVersionIndicator {
    pub fn new(version_octet: u8) -> Self {
        Self {
            version_octet,
            phase2_explicit: version_octet == PHASE_2,
            unparsed_extensions: Vec::new(),
        }
    }

    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(octets);
        let mut indicator = Self::new(reader.u8()?);
        indicator.unparsed_extensions = reader.rest().to_vec();
        Ok(indicator)
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.phase2_explicit || !self.unparsed_extensions.is_empty()
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = vec![self.version_octet];
        out.extend_from_slice(&self.unparsed_extensions);
        if Self::parse(&out)? != *self {
            return Err(L3Error::NotEncodable {
                field: "SS version projection",
                value: u32::from(self.version_octet),
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_version_preserves_reserved_values_and_extensions() {
        for value in u8::MIN..=u8::MAX {
            let version = SsVersionIndicator::parse(&[value]).unwrap();
            assert_eq!(version.encode().unwrap(), [value]);
            assert_eq!(version.has_undecoded_elements(), value != PHASE_2);
            let extended = SsVersionIndicator::parse(&[value, 0, 0xFF]).unwrap();
            assert!(extended.has_undecoded_elements());
            assert_eq!(extended.encode().unwrap(), [value, 0, 0xFF]);
        }
        assert!(SsVersionIndicator::parse(&[]).is_err());
        let mut inconsistent = SsVersionIndicator::new(PHASE_2);
        inconsistent.phase2_explicit = false;
        assert!(inconsistent.encode().is_err());
    }
}
