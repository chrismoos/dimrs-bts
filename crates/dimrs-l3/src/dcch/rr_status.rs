//! STD-32 Tables 4.5.2.1-54 and 4.5.3.5-2 define RR Status as PD 0x6/type 0x12.
//! Table 4.5.3.6-52 leaves cause numbers undefined. The trailing Option has no defined format.

use serde::Serialize;

use crate::{Header, L3Error, ProtocolDiscriminator, encode, header::HEADER_OCTETS, ie::Reader};

const RR_STATUS: u8 = 0x12;
const SEQUENCE_BIT: u8 = 0x40;
const TI_SHIFT: u32 = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RrStatus {
    pub cause: u8,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub option: Vec<u8>,
}

impl RrStatus {
    pub fn parse(octets: &[u8]) -> Result<Option<Self>, L3Error> {
        let header = Header::parse(octets)?;
        if header.pd != ProtocolDiscriminator::RadioResource
            || octets[1] & !SEQUENCE_BIT != RR_STATUS
        {
            return Ok(None);
        }
        let mut reader = Reader::new(&octets[HEADER_OCTETS..]);
        Ok(Some(Self {
            cause: reader.u8()?,
            option: reader.rest().to_vec(),
        }))
    }

    pub fn encode(&self, ti: u8) -> Result<Vec<u8>, L3Error> {
        encode::fits(
            "RR Status transaction identifier",
            u32::from(ti),
            encode::NIBBLE_MAX,
        )?;
        let mut out = vec![
            (ti << TI_SHIFT) | ProtocolDiscriminator::RadioResource.wire(),
            RR_STATUS,
            self.cause,
        ];
        out.extend(&self.option);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DcchL3Body, DcchL3Message};

    #[test]
    fn rr_status_preserves_all_causes_transaction_ids_sequence_bits_and_opaque_options() {
        let option = [
            0x17, 5, 0xF4, 0x12, 0x34, 0x56, 0x78, 0x6D, 0xA1, 0x1C, 0x31, 5, 0,
        ];
        for ti in 0..16 {
            for ns in [false, true] {
                for cause in 0..=u8::MAX {
                    let mut raw = vec![(ti << 4) | 6, if ns { 0x52 } else { 0x12 }, cause];
                    raw.extend(option);
                    let parsed = RrStatus::parse(&raw).unwrap().unwrap();
                    assert_eq!(parsed.cause, cause);
                    assert_eq!(parsed.option, option);
                    assert_eq!(parsed.encode(ti).unwrap()[2..], raw[2..]);
                    let message = DcchL3Message::parse(&raw).unwrap();
                    assert!(matches!(message.body, DcchL3Body::RadioResourceStatus(_)));
                    assert_eq!(message.body.name(), "RR Status");
                    assert_eq!(message.encode_rr(ns).unwrap().unwrap(), raw);
                }
            }
        }
    }

    #[test]
    fn rr_status_checks_mandatory_cause_namespace_and_reserved_header_bits() {
        for raw in [vec![], vec![6], vec![6, 0x12], vec![6, 0x52]] {
            assert!(RrStatus::parse(&raw).is_err());
        }
        for pd in 0..16 {
            if pd == 6 {
                continue;
            }
            assert!(RrStatus::parse(&[pd, 0x12, 0]).unwrap().is_none());
        }
        for mt in [0x11, 0x13, 0x92, 0xD2] {
            assert!(RrStatus::parse(&[6, mt, 0]).unwrap().is_none());
        }
        let status = RrStatus {
            cause: 0,
            option: vec![],
        };
        assert_eq!(status.encode(0).unwrap(), [6, 0x12, 0]);
        assert!(status.encode(16).is_err());
    }
}
