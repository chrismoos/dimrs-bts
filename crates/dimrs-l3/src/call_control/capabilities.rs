//! GSM 04.08 §10.5.4.5a and Table 10.79a assign bit 1 to explicit DTMF support.

use serde::Serialize;

use crate::{L3Error, ie::Reader};

pub(crate) const IEI: u8 = 0x15;
const DTMF_SUPPORT: u8 = 0x01;
const SPARE_MASK: u8 = !DTMF_SUPPORT;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CallControlCapabilities {
    octet: u8,
    dtmf_support_explicit: bool,
    spare_bits: u8,
    #[serde(serialize_with = "crate::hex::serialize")]
    unparsed_extensions: Vec<u8>,
}

impl CallControlCapabilities {
    pub fn from_octet(octet: u8) -> Self {
        Self {
            octet,
            dtmf_support_explicit: octet & DTMF_SUPPORT != 0,
            spare_bits: octet & SPARE_MASK,
            unparsed_extensions: Vec::new(),
        }
    }

    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(octets);
        let mut capabilities = Self::from_octet(reader.u8()?);
        capabilities.unparsed_extensions = reader.rest().to_vec();
        Ok(capabilities)
    }

    pub fn dtmf_support_explicit(&self) -> bool {
        self.dtmf_support_explicit
    }

    pub fn spare_bits(&self) -> u8 {
        self.spare_bits
    }

    pub fn unparsed_extensions(&self) -> &[u8] {
        &self.unparsed_extensions
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.dtmf_support_explicit || self.spare_bits != 0 || !self.unparsed_extensions.is_empty()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![self.octet];
        out.extend_from_slice(&self.unparsed_extensions);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_capability_bytes_preserve_reserved_values_and_extensions() {
        for octet in u8::MIN..=u8::MAX {
            let capabilities = CallControlCapabilities::parse(&[octet]).unwrap();
            assert_eq!(capabilities.encode(), [octet]);
            assert_eq!(
                capabilities.dtmf_support_explicit(),
                octet & DTMF_SUPPORT != 0
            );
            assert_eq!(capabilities.spare_bits(), octet & SPARE_MASK);
            assert_eq!(capabilities.has_undecoded_elements(), octet != DTMF_SUPPORT);
            let extended = CallControlCapabilities::parse(&[octet, 0, 0x95]).unwrap();
            assert!(extended.has_undecoded_elements());
            assert_eq!(extended.unparsed_extensions(), &[0, 0x95]);
            assert_eq!(extended.encode(), [octet, 0, 0x95]);
        }
        assert!(CallControlCapabilities::parse(&[]).is_err());
    }
}
