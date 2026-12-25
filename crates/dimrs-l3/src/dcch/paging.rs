//! STD-32 Tables 4.5.2.1-32 and 4.5.3.6-14/-19 define Page Response-2 and its identity/classmark IEs.

use serde::Serialize;

use super::Classmark2;
use crate::{
    L3Error, encode, header::ProtocolDiscriminator, ie::Reader, registration::MobileIdentity,
};

pub const PAGE_RESPONSE_2: u8 = 0x03;
const NIBBLE_MASK: u8 = 0x0F;
const TI_SHIFT: u32 = 4;
const CLASSMARK_MAX_OCTETS: usize = 3;
const IDENTITY_MAX_OCTETS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PageResponse2 {
    #[serde(serialize_with = "crate::hex::serialize")]
    pub classmark2: Vec<u8>,
    pub classmark: Classmark2,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub identity_octets: Vec<u8>,
    pub identity: Option<MobileIdentity>,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

impl PageResponse2 {
    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(raw);
        let [first, kind] = reader.array()?;
        if first & NIBBLE_MASK != ProtocolDiscriminator::RadioResource2.wire()
            || kind != PAGE_RESPONSE_2
        {
            return Err(L3Error::NotEncodable {
                field: "Page Response-2 header",
                value: u32::from(kind),
            });
        }
        let classmark2 = reader.length_value()?;
        if classmark2.is_empty() || classmark2.len() > CLASSMARK_MAX_OCTETS {
            return Err(L3Error::NotEncodable {
                field: "Page Response-2 classmark length",
                value: classmark2.len() as u32,
            });
        }
        let classmark = Classmark2::parse(classmark2).expect("nonempty classmark checked above");
        let identity_octets = reader.length_value()?;
        if identity_octets.is_empty() || identity_octets.len() > IDENTITY_MAX_OCTETS {
            return Err(L3Error::NotEncodable {
                field: "Page Response-2 identity length",
                value: identity_octets.len() as u32,
            });
        }
        let identity = decode_identity(identity_octets);
        Ok(Self {
            classmark,
            classmark2: classmark2.to_vec(),
            identity_octets: identity_octets.to_vec(),
            identity,
            trailing: reader.rest().to_vec(),
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.trailing.is_empty()
            || self.identity.is_none()
            || self.classmark.has_undecoded_elements()
    }

    pub fn encode(&self, ti: u8) -> Result<Vec<u8>, L3Error> {
        encode::fits(
            "paging transaction identifier",
            u32::from(ti),
            u32::from(NIBBLE_MASK),
        )?;
        let mut out = vec![
            (ti << TI_SHIFT) | ProtocolDiscriminator::RadioResource2.wire(),
            PAGE_RESPONSE_2,
        ];
        encode::push_length_value(&mut out, "paging classmark", &self.classmark2)?;
        encode::push_length_value(&mut out, "paging identity", &self.identity_octets)?;
        out.extend(&self.trailing);
        if Self::parse(&out)? != *self {
            return Err(L3Error::NotEncodable {
                field: "Page Response-2 field consistency",
                value: out.len() as u32,
            });
        }
        Ok(out)
    }
}

pub(super) fn decode_identity(raw: &[u8]) -> Option<MobileIdentity> {
    MobileIdentity::parse(raw).ok().map(|identity| {
        if let Some(tmsi) = identity.tmsi() {
            MobileIdentity::Tmsi(tmsi)
        } else if let Some(individual_id) = identity.individual_id() {
            MobileIdentity::Individual(individual_id)
        } else {
            identity
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdu(classmark: &[u8], identity: &[u8]) -> Vec<u8> {
        let mut raw = vec![7, PAGE_RESPONSE_2, classmark.len() as u8];
        raw.extend(classmark);
        raw.push(identity.len() as u8);
        raw.extend(identity);
        raw
    }

    #[test]
    fn response_two_has_no_option_octet_and_preserves_short_tmsi_width() {
        for identity in [
            vec![4, 0x12],
            vec![0x84, 1],
            vec![0xA4, 0, 0x12],
            vec![4, 0, 0x12],
            vec![4, 0x12, 0x34, 0x56],
            vec![4, 0x70, 0, 0, 1],
            vec![0xF4, 0x70, 0, 0, 1],
        ] {
            let raw = pdu(&[5], &identity);
            let parsed = PageResponse2::parse(&raw).unwrap();
            assert!(matches!(parsed.identity, Some(MobileIdentity::Tmsi(_))));
            assert_eq!(parsed.identity_octets, identity);
            assert!(!parsed.has_undecoded_elements());
            assert_eq!(parsed.encode(0).unwrap(), raw);
        }
        let parsed = PageResponse2::parse(&pdu(&[5], &[4, 0, 0x12])).unwrap();
        assert_eq!(parsed.identity, Some(MobileIdentity::Tmsi(0x12)));
        for identity in [
            MobileIdentity::Imsi("316010123450001".into()),
            MobileIdentity::Imei("490154203237518".into()),
            MobileIdentity::Individual(0x123456),
        ] {
            let raw = pdu(&[5], &identity.encode().unwrap());
            let parsed = PageResponse2::parse(&raw).unwrap();
            assert_eq!(parsed.identity, Some(identity));
            assert_eq!(parsed.encode(0).unwrap(), raw);
        }
    }

    #[test]
    fn response_two_rejects_truncations_but_preserves_unsupported_identity_and_classmark_fields() {
        let raw = pdu(&[5], &[4, 0x70, 0, 0, 1]);
        for length in 0..raw.len() {
            assert!(PageResponse2::parse(&raw[..length]).is_err());
        }
        for (classmark, identity) in [
            (vec![5, 8], vec![4, 1]),
            (vec![0x25], vec![4, 1]),
            (vec![0x1D], vec![4, 1]),
            (vec![6], vec![4, 1]),
            (vec![5], vec![0]),
            (vec![5], vec![0x8C, 1]),
        ] {
            let raw = pdu(&classmark, &identity);
            let parsed = PageResponse2::parse(&raw).unwrap();
            assert!(parsed.has_undecoded_elements());
            assert_eq!(parsed.encode(0).unwrap(), raw);
        }
        let mut extended = raw.clone();
        extended.extend([0xAA, 0xBB]);
        let parsed = PageResponse2::parse(&extended).unwrap();
        assert!(parsed.has_undecoded_elements());
        assert_eq!(parsed.encode(0).unwrap(), extended);
        assert!(parsed.encode(16).is_err());
        for ti in 0..=NIBBLE_MASK {
            let encoded = parsed.encode(ti).unwrap();
            assert_eq!(encoded[0], (ti << TI_SHIFT) | 7);
            assert_eq!(PageResponse2::parse(&encoded).unwrap(), parsed);
        }
        let mut invalid = PageResponse2::parse(&raw).unwrap();
        invalid.identity = Some(MobileIdentity::Tmsi(2));
        assert!(invalid.encode(0).is_err());
        assert!(PageResponse2::parse(&pdu(&[], &[4, 1])).is_err());
        assert!(PageResponse2::parse(&pdu(&[5; 4], &[4, 1])).is_err());
        assert!(PageResponse2::parse(&pdu(&[5], &[])).is_err());
        assert!(PageResponse2::parse(&pdu(&[5], &[1; 9])).is_err());
        for kind in [0x43, 0x83] {
            let mut invalid = raw.clone();
            invalid[1] = kind;
            assert!(PageResponse2::parse(&invalid).is_err());
        }
    }
}
