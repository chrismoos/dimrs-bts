//! GSM 04.08 §9.2.11 Table 9.47 defines a length-prefixed Identity Response.
//! iDEN identity encodings retain their existing STD-32 binary layouts and spare bits.

use serde::Serialize;

use super::{
    IDENTITY_RESPONSE, MM_PD, MM_SEQUENCE_BIT, MobileIdentity, NIBBLE_BITS,
    encode_identity_response, mm_type,
};
use crate::{L3Error, encode, ie::Reader};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IdentityResponsePdu {
    pub header_upper_nibble: u8,
    pub message_type_octet: u8,
    #[serde(flatten)]
    pub identity: MobileIdentity,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

impl IdentityResponsePdu {
    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(raw);
        let [first, kind] = reader.array()?;
        if mm_type(raw) != Some(IDENTITY_RESPONSE) {
            return Err(L3Error::NotEncodable {
                field: "identity response type",
                value: u32::from(kind),
            });
        }
        let identity = MobileIdentity::parse(reader.length_value()?)?;
        Ok(Self {
            header_upper_nibble: first >> NIBBLE_BITS,
            message_type_octet: kind,
            identity,
            trailing: reader.rest().to_vec(),
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.trailing.is_empty()
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        encode::fits(
            "identity response header upper nibble",
            u32::from(self.header_upper_nibble),
            encode::NIBBLE_MAX,
        )?;
        if self.message_type_octet & !MM_SEQUENCE_BIT != IDENTITY_RESPONSE {
            return Err(L3Error::NotEncodable {
                field: "identity response type",
                value: u32::from(self.message_type_octet),
            });
        }
        let mut raw = encode_identity_response(
            &self.identity,
            self.message_type_octet & MM_SEQUENCE_BIT != 0,
        )?;
        raw[0] = (self.header_upper_nibble << NIBBLE_BITS) | MM_PD;
        raw.extend(&self.trailing);
        if Self::parse(&raw)? != *self {
            return Err(L3Error::NotEncodable {
                field: "identity response fields",
                value: raw.len() as u32,
            });
        }
        Ok(raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_responses_preserve_headers_binary_widths_spares_and_opaque_tails() {
        let identities = [
            vec![0xF4, 0x70, 0, 0, 1],
            vec![0x04, 1],
            vec![0xA4, 0x80, 1],
            vec![0xF5, 0x12, 0x34, 0x56],
            MobileIdentity::Imsi("316010123450001".into())
                .encode()
                .unwrap(),
            MobileIdentity::Imei("123456789012345".into())
                .encode()
                .unwrap(),
        ];
        for value in identities {
            for upper in 0..16 {
                for sequence in [false, true] {
                    for tail in [vec![], vec![0, 0x17, 5, 0xF4, 1, 2, 3, 4]] {
                        let mut raw = vec![
                            (upper << 4) | 5,
                            if sequence { 0x59 } else { 0x19 },
                            value.len() as u8,
                        ];
                        raw.extend(&value);
                        raw.extend(&tail);
                        let parsed = IdentityResponsePdu::parse(&raw).unwrap();
                        assert_eq!(parsed.identity.encode().unwrap(), value);
                        assert_eq!(parsed.trailing, tail);
                        assert_eq!(parsed.has_undecoded_elements(), !tail.is_empty());
                        assert_eq!(parsed.encode().unwrap(), raw);
                        assert_eq!(
                            super::super::identity_response(&raw).is_ok(),
                            tail.is_empty()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn identity_responses_reject_missing_fields_aliases_and_inconsistent_encodings() {
        let raw = [5, 0x19, 5, 0xF4, 0x70, 0, 0, 1];
        for length in 0..raw.len() {
            assert!(IdentityResponsePdu::parse(&raw[..length]).is_err());
        }
        for kind in [0x18, 0x99, 0xD9] {
            let mut invalid = raw;
            invalid[1] = kind;
            assert!(IdentityResponsePdu::parse(&invalid).is_err());
        }
        let mut invalid = raw;
        invalid[0] = 6;
        assert!(IdentityResponsePdu::parse(&invalid).is_err());
        let parsed = IdentityResponsePdu::parse(&raw).unwrap();
        for (upper, kind) in [(16, 0x19), (0, 0x99)] {
            let mut invalid = parsed.clone();
            invalid.header_upper_nibble = upper;
            invalid.message_type_octet = kind;
            assert!(invalid.encode().is_err());
        }
        let mut inconsistent = parsed;
        inconsistent.identity = MobileIdentity::TmsiEncoded {
            tmsi: 1,
            octets: vec![0x04, 2],
        };
        assert!(inconsistent.encode().is_err());
    }
}
