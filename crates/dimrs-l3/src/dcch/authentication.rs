//! GSM 04.08 Table 9.40 and Figure 10.3 define Authentication Request and its three-bit CKSN.
//! Sections 10.5.1 and 10.5.1.8 make bits 8–4 spare and receiver-ignored.
//! Table 10.6 reserves CKSN 7 in network-to-mobile messages.

use serde::Serialize;

use super::{MM_AUTHENTICATION_REQUEST, MM_SEQUENCE_BIT};
use crate::{L3Error, ProtocolDiscriminator, encode, ie::Reader};

const RAND_OCTETS: usize = 16;
const CKSN_BITS: u32 = 3;
const CKSN_MASK: u8 = 0x07;
const SPARE_MAX: u8 = 0x1F;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AuthenticationRequest {
    pub cksn: u8,
    /// Bits 8–4 of the CKSN octet, shifted into bits 5–1.
    pub spare_bits: u8,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub rand: [u8; RAND_OCTETS],
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

impl AuthenticationRequest {
    pub(super) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        let octet = reader.u8()?;
        Ok(Self {
            cksn: octet & CKSN_MASK,
            spare_bits: octet >> CKSN_BITS,
            rand: reader.array()?,
            trailing: reader.rest().to_vec(),
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.cksn >= CKSN_MASK || self.spare_bits > SPARE_MAX || !self.trailing.is_empty()
    }

    /// New requests use zero spare bits and sequence false. Replay can preserve received bits.
    pub fn encode(&self, sequence: bool) -> Result<Vec<u8>, L3Error> {
        encode::fits(
            "authentication key sequence",
            u32::from(self.cksn),
            u32::from(CKSN_MASK),
        )?;
        encode::fits(
            "authentication spare bits",
            u32::from(self.spare_bits),
            u32::from(SPARE_MAX),
        )?;
        let mut out = vec![
            ProtocolDiscriminator::MobilityManagement.wire(),
            MM_AUTHENTICATION_REQUEST | if sequence { MM_SEQUENCE_BIT } else { 0 },
            (self.spare_bits << CKSN_BITS) | self.cksn,
        ];
        out.extend(self.rand);
        out.extend(&self.trailing);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DcchL3Body, DcchL3Message};

    #[test]
    fn authentication_preserves_all_key_octets_spares_and_unknown_trailing_bytes() {
        let rand = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D,
            0x0E, 0x0F,
        ];
        for key in 0..=u8::MAX {
            for sequence in [false, true] {
                for tail in [vec![], vec![0, 0x17, 5, 0xF4, 1, 2, 3, 4]] {
                    let mut raw = vec![5, if sequence { 0x52 } else { 0x12 }, key];
                    raw.extend(rand);
                    raw.extend(&tail);
                    let DcchL3Body::AuthenticationRequest(request) =
                        DcchL3Message::parse(&raw).unwrap().body
                    else {
                        panic!("authentication")
                    };
                    assert_eq!(request.cksn, key & 7);
                    assert_eq!(request.spare_bits, key >> 3);
                    assert_eq!(request.rand, rand);
                    assert_eq!(request.trailing, tail);
                    assert_eq!(
                        request.has_undecoded_elements(),
                        key & 7 == 7 || !tail.is_empty()
                    );
                    assert_eq!(request.encode(sequence).unwrap(), raw);
                }
            }
        }
    }

    #[test]
    fn authentication_requires_the_whole_rand_and_rejects_overflow() {
        let request = AuthenticationRequest {
            cksn: 1,
            spare_bits: 0,
            rand: [0xA5; RAND_OCTETS],
            trailing: vec![],
        };
        let raw = request.encode(false).unwrap();
        for len in 2..raw.len() {
            assert!(DcchL3Message::parse(&raw[..len]).is_err());
        }
        let mut invalid = request.clone();
        invalid.cksn = 8;
        assert!(invalid.encode(false).is_err());
        invalid = request;
        invalid.spare_bits = 32;
        assert!(invalid.encode(false).is_err());
    }
}
