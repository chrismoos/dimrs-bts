//! GSM 04.08 §10.5.4.25 and Table 10.93 define the protocol byte before transparent user data.

use serde::Serialize;

use crate::{L3Error, ie::Reader};

pub(crate) const IEI: u8 = 0x7E;
const MAX_INFORMATION_OCTETS: usize = 128;
pub const MAX_CALL_INFORMATION_OCTETS: usize = 32;
const USER_SPECIFIC: u8 = 0;
const OSI_HIGH_LAYER: u8 = 1;
const X244: u8 = 2;
const IA5: u8 = 4;
const V120: u8 = 7;
const Q931: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UserUserProtocol {
    UserSpecific,
    OsiHighLayer,
    X244,
    Ia5,
    V120,
    Q931,
}

impl UserUserProtocol {
    fn from_octet(value: u8) -> Option<Self> {
        Some(match value {
            USER_SPECIFIC => Self::UserSpecific,
            OSI_HIGH_LAYER => Self::OsiHighLayer,
            X244 => Self::X244,
            IA5 => Self::Ia5,
            V120 => Self::V120,
            Q931 => Self::Q931,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UserUser {
    protocol_discriminator: u8,
    protocol: Option<UserUserProtocol>,
    #[serde(serialize_with = "crate::hex::serialize")]
    information: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ia5_text: Option<String>,
}

impl UserUser {
    pub fn new(protocol_discriminator: u8, information: Vec<u8>) -> Self {
        let ia5_text = if protocol_discriminator == IA5 && information.is_ascii() {
            String::from_utf8(information.clone()).ok()
        } else {
            None
        };
        Self {
            protocol_discriminator,
            protocol: UserUserProtocol::from_octet(protocol_discriminator),
            information,
            ia5_text,
        }
    }

    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(octets);
        let protocol_discriminator = reader.u8()?;
        Ok(Self::new(protocol_discriminator, reader.rest().to_vec()))
    }

    pub fn protocol_discriminator(&self) -> u8 {
        self.protocol_discriminator
    }

    pub fn protocol(&self) -> Option<UserUserProtocol> {
        self.protocol
    }

    pub fn information(&self) -> &[u8] {
        &self.information
    }

    pub fn ia5_text(&self) -> Option<&str> {
        self.ia5_text.as_deref()
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.ia5_text.is_none() || self.information.len() > MAX_INFORMATION_OCTETS
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + self.information.len());
        out.push(self.protocol_discriminator);
        out.extend_from_slice(&self.information);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protocol_byte_preserves_data_without_guessing_text() {
        for protocol in u8::MIN..=u8::MAX {
            let raw = [protocol, b'A', 0, b'Z'];
            let value = UserUser::parse(&raw).unwrap();
            assert_eq!(value.encode(), raw);
            assert_eq!(value.protocol_discriminator(), protocol);
            assert_eq!(value.information(), b"A\0Z");
            assert_eq!(value.has_undecoded_elements(), protocol != IA5);
            assert_eq!(value.ia5_text(), (protocol == IA5).then_some("A\0Z"));
            assert_eq!(
                value.protocol().is_some(),
                matches!(protocol, 0 | 1 | 2 | 4 | 7 | 8)
            );
        }
        assert!(UserUser::parse(&[]).is_err());
        assert!(UserUser::new(IA5, vec![0x80]).has_undecoded_elements());
        assert!(!UserUser::new(IA5, vec![b'A'; MAX_INFORMATION_OCTETS]).has_undecoded_elements());
        assert!(
            UserUser::new(IA5, vec![b'A'; MAX_INFORMATION_OCTETS + 1]).has_undecoded_elements()
        );
    }
}
