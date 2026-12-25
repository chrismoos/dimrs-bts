//! STD-32 Tables 4.5.2.1-3/-4/-31 and §4.5.3.5 define RR bodies and their headers.
//! Channel Release uses the GSM 04.08 §9.1.7 layout.

use super::{DcchL3Body, DcchL3Message, MM_SEQUENCE_BIT, NIBBLE_BITS, RR_ASSIGNMENT_FAILURE};
use crate::{L3Error, ProtocolDiscriminator, encode};

impl DcchL3Message {
    /// STD-32 §4.5.3.5(1) requires unused N(S) zero on transmission and ignores it on receipt.
    /// Pass false for new messages, or copy the received bit for byte-exact replay.
    pub fn encode_rr(&self, ns: bool) -> Result<Option<Vec<u8>>, L3Error> {
        if self.pd != ProtocolDiscriminator::RadioResource {
            return Ok(None);
        }
        let mut out = match &self.body {
            DcchL3Body::RadioResource(resource) => resource.encode(self.ti)?,
            DcchL3Body::RadioResourceStatus(status) => status.encode(self.ti)?,
            DcchL3Body::PageResponse(response) => response.encode()?,
            DcchL3Body::AssignmentCommand(command) => command.encode()?,
            DcchL3Body::ChannelRelease(release) => release.encode(),
            DcchL3Body::AssignmentFailure {
                cause,
                trailing_ies,
            } => {
                let mut out = vec![self.pd.wire(), RR_ASSIGNMENT_FAILURE, *cause];
                out.extend(trailing_ies);
                out
            }
            _ => return Ok(None),
        };
        let ti = encode::fits(
            "RR transaction identifier",
            u32::from(self.ti),
            encode::NIBBLE_MAX,
        )?;
        out[0] = ((ti as u8) << NIBBLE_BITS) | self.pd.wire();
        if ns {
            out[1] |= MM_SEQUENCE_BIT;
        }
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignment_failure_encoder_preserves_every_cause_ti_sequence_bit_and_tail() {
        for ti in 0..16 {
            for ns in [false, true] {
                for cause in 0..=u8::MAX {
                    let raw = [
                        ((ti << 4) | 6),
                        if ns { 0x6F } else { 0x2F },
                        cause,
                        0x66,
                        0x15,
                        0,
                        0x6D,
                        0xA1,
                        0x1C,
                        0x31,
                        5,
                    ];
                    let message = DcchL3Message::parse(&raw).unwrap();
                    assert!(matches!(message.body, DcchL3Body::AssignmentFailure { .. }));
                    assert_eq!(message.encode_rr(ns).unwrap().unwrap(), raw);
                }
            }
        }
    }

    #[test]
    fn rr_encoder_handles_known_bodies_and_preserves_the_entire_header() {
        for original in [
            vec![6, 0x14],
            vec![6, 0x15, 0],
            vec![6, 0x1D, 0x23, 0x86, 2, 0, 0],
            vec![6, 0x29, 0x12, 0x34, 0x56],
            vec![6, 0x2A, 0x12, 0x34, 0x56],
            vec![6, 0x28, 0],
            vec![
                6, 0x2B, 0x81, 0x59, 0x31, 0x12, 0x34, 0x56, 0xD3, 0xD9, 0x87, 0x8F, 0x43, 0x14,
            ],
            vec![6, 0x2E, 0x81, 0x59, 0x31, 0x66, 0x15],
            vec![6, 0x0D, 0, 0x73, 1, 0xFF],
            vec![
                6, 0x27, 0x80, 3, 0x18, 0, 0, 5, 0xF4, 0x12, 0x34, 0x56, 0x78,
            ],
        ] {
            for ti in 0..16 {
                for ns in [false, true] {
                    let mut raw = original.clone();
                    raw[0] = (ti << 4) | 6;
                    if ns {
                        raw[1] |= 0x40;
                    }
                    let parsed = DcchL3Message::parse(&raw).unwrap();
                    assert_eq!(parsed.encode_rr(ns).unwrap().unwrap(), raw);
                }
            }
        }
    }

    #[test]
    fn reserved_rr_type_bit_is_not_an_alias_and_other_protocols_are_not_reencoded_as_rr() {
        for message_type in [0x8D, 0xA7, 0xAE, 0xAF, 0xCD, 0xE7, 0xEE, 0xEF] {
            let raw = [6, message_type, 0x80, 0x66, 0x15];
            let parsed = DcchL3Message::parse(&raw).unwrap();
            assert!(matches!(parsed.body, DcchL3Body::Unknown { .. }));
            assert!(parsed.encode_rr(false).unwrap().is_none());
        }
        for raw in [vec![3, 0x0F], vec![5, 0x21], vec![9, 4], vec![6, 0x3E]] {
            let parsed = DcchL3Message::parse(&raw).unwrap();
            assert!(parsed.encode_rr(false).unwrap().is_none());
        }
        let parsed = DcchL3Message {
            pd: ProtocolDiscriminator::RadioResource,
            ti: 16,
            body: DcchL3Body::AssignmentFailure {
                cause: 0,
                trailing_ies: vec![],
            },
        };
        assert!(parsed.encode_rr(false).is_err());
    }
}
