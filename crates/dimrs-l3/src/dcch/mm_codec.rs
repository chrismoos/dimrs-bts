//! GSM 04.08 §§9.2.1–3, 9.2.5–9 and 9.2.12 define these GSM-profile MM message bodies.

use super::{
    DcchL3Body, DcchL3Message, MM_CM_SERVICE_ACCEPT, MM_CM_SERVICE_REJECT, MM_SEQUENCE_BIT,
    NIBBLE_BITS,
};
use crate::{L3Error, ProtocolDiscriminator, encode};

impl DcchL3Message {
    /// `sequence` is the MM N(S) bit. The `ti` field retains the received skip indicator.
    /// New messages use skip indicator zero.
    pub fn encode_mm(&self, sequence: bool) -> Result<Option<Vec<u8>>, L3Error> {
        if self.pd != ProtocolDiscriminator::MobilityManagement {
            return Ok(None);
        }
        let mut out = match &self.body {
            DcchL3Body::AuthenticationRequest(request) => request.encode(sequence)?,
            DcchL3Body::ImsiDetachIndication(request) => request.encode(sequence)?,
            DcchL3Body::CmServiceRequest(request) => request.encode(sequence)?,
            DcchL3Body::Mobility(message) => message.encode(),
            DcchL3Body::CmServiceAccept { trailing } => {
                let mut out = vec![self.pd.wire(), MM_CM_SERVICE_ACCEPT];
                out.extend(trailing);
                out
            }
            DcchL3Body::CmServiceReject { cause, trailing } => {
                let mut out = vec![self.pd.wire(), MM_CM_SERVICE_REJECT, *cause];
                out.extend(trailing);
                out
            }
            _ => return Ok(None),
        };
        let skip = encode::fits("MM skip indicator", u32::from(self.ti), encode::NIBBLE_MAX)?;
        out[0] = ((skip as u8) << NIBBLE_BITS) | self.pd.wire();
        out[1] = (out[1] & !MM_SEQUENCE_BIT) | if sequence { MM_SEQUENCE_BIT } else { 0 };
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cm_service_responses_preserve_every_cause_header_and_opaque_extension() {
        for skip in 0..16 {
            for sequence in [false, true] {
                for cause in 0..=u8::MAX {
                    for reject in [false, true] {
                        let mut raw = vec![
                            (skip << 4) | 5,
                            (if reject { 0x22 } else { 0x21 }) | if sequence { 0x40 } else { 0 },
                        ];
                        if reject {
                            raw.push(cause);
                        }
                        raw.extend([0, 0x17, 5, 0xF4, 1, 2, 3, 4]);
                        let parsed = DcchL3Message::parse(&raw).unwrap();
                        assert_eq!(parsed.encode_mm(sequence).unwrap().unwrap(), raw);
                    }
                }
            }
        }
        assert!(DcchL3Message::parse(&[5, 0x22]).is_err());
        assert!(DcchL3Message::parse(&[5, 0x62]).is_err());
        assert_eq!(
            DcchL3Message::parse(&[5, 0x21])
                .unwrap()
                .encode_mm(false)
                .unwrap()
                .unwrap(),
            [5, 0x21]
        );
        for raw in [vec![5, 0xA1], vec![5, 0xE2, 0], vec![6, 0x14]] {
            assert!(
                DcchL3Message::parse(&raw)
                    .unwrap()
                    .encode_mm(false)
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn fixed_mm_and_authentication_messages_reencode_sequence_and_skip_bits() {
        for original in [
            vec![5, 0x11],
            vec![5, 0x14, 1, 2, 3, 4],
            vec![5, 0x23],
            vec![5, 0x29, 3],
        ] {
            for skip in 0..16 {
                for sequence in [false, true] {
                    let mut raw = original.clone();
                    raw[0] = (skip << 4) | 5;
                    if sequence {
                        raw[1] |= 0x40;
                    }
                    raw.extend([0xAA, 0]);
                    let parsed = DcchL3Message::parse(&raw).unwrap();
                    assert_eq!(parsed.encode_mm(sequence).unwrap().unwrap(), raw);
                }
            }
        }
        let invalid = DcchL3Message {
            pd: ProtocolDiscriminator::MobilityManagement,
            ti: 16,
            body: DcchL3Body::CmServiceAccept { trailing: vec![] },
        };
        assert!(invalid.encode_mm(false).is_err());
    }
}
