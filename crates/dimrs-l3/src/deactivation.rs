//! STD-32 Tables 4.5.2.1-6 and -7 hold a three-octet Individual ID in request and echo.

use serde::Serialize;

use crate::{L3Error, ProtocolDiscriminator, encode, ie::Reader};

pub const REQUEST: u8 = 0x0C;
pub const ECHO: u8 = 0x0D;
const ID_MAX: u32 = 0x00FF_FFFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Deactivation {
    pub individual_id: u32,
}

impl Deactivation {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            individual_id: reader.u24()?,
        })
    }

    pub fn encode_request(&self) -> Result<[u8; crate::rach::RACH_PDU_OCTETS], L3Error> {
        self.encode(REQUEST)
    }

    pub fn encode_echo(&self) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        self.encode(ECHO)
    }

    fn encode(&self, message_type: u8) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        let id =
            encode::fits("deactivation individual ID", self.individual_id, ID_MAX)?.to_be_bytes();
        let mut out = [0; crate::ccch::CCCH_PDU_OCTETS];
        out[0] = ProtocolDiscriminator::RadioResource2.wire();
        out[1] = message_type;
        out[crate::header::HEADER_OCTETS..crate::header::HEADER_OCTETS + 3]
            .copy_from_slice(&id[1..]);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CcchMessage, RachMessage};

    #[test]
    fn request_and_echo_preserve_big_endian_individual_ids_and_channel_direction() {
        let request = [7, 0x0C, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
        let echo = [7, 0x0D, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0];
        let deactivation = Deactivation {
            individual_id: 0x123456,
        };
        assert_eq!(deactivation.encode_request().unwrap(), request);
        assert_eq!(deactivation.encode_echo().unwrap(), echo);
        assert!(matches!(
            RachMessage::parse(&request).unwrap(),
            RachMessage::DeregistrationRequest {
                individual_id: 0x123456
            }
        ));
        assert_eq!(
            CcchMessage::parse(&echo).unwrap(),
            CcchMessage::DeactivationEcho(deactivation)
        );
        assert_eq!(
            CcchMessage::DeactivationEcho(deactivation)
                .encode()
                .unwrap()
                .unwrap(),
            echo
        );
        assert_eq!(
            CcchMessage::DeactivationEcho(deactivation).message_key(),
            Some((ProtocolDiscriminator::RadioResource2, ECHO))
        );
        assert!(
            CcchMessage::DeactivationEcho(deactivation)
                .partial_id()
                .is_none()
        );
        assert!(matches!(
            RachMessage::parse(&echo).unwrap(),
            RachMessage::Other { .. }
        ));
        assert!(matches!(
            CcchMessage::parse(&request).unwrap(),
            CcchMessage::Other { .. }
        ));
        for shift in [0, 8, 16] {
            for byte in 0..=u8::MAX {
                let id = u32::from(byte) << shift;
                let value = Deactivation { individual_id: id };
                assert_eq!(
                    RachMessage::parse(&value.encode_request().unwrap()).unwrap(),
                    RachMessage::DeregistrationRequest { individual_id: id }
                );
                assert_eq!(
                    CcchMessage::parse(&value.encode_echo().unwrap()).unwrap(),
                    CcchMessage::DeactivationEcho(value)
                );
            }
        }
        for id in [ID_MAX, ID_MAX + 1] {
            let value = Deactivation { individual_id: id };
            assert_eq!(value.encode_request().is_ok(), id == ID_MAX);
            assert_eq!(value.encode_echo().is_ok(), id == ID_MAX);
        }
    }

    #[test]
    fn malformed_deactivation_headers_extensions_and_oversized_pdus_do_not_guess_ids() {
        let value = Deactivation { individual_id: 1 };
        let request = value.encode_request().unwrap();
        let echo = value.encode_echo().unwrap();
        for length in 1..5 {
            assert!(CcchMessage::parse(&echo[..length]).is_err());
        }
        for at in 5..crate::rach::RACH_PDU_OCTETS {
            let mut request = request;
            let mut echo = echo;
            request[at] = 0x80;
            echo[at] = 0x80;
            let RachMessage::Other { body, .. } = RachMessage::parse(&request).unwrap() else {
                panic!("unknown request extension")
            };
            assert_eq!(body.as_slice(), &request[2..]);
            let CcchMessage::Other { body, .. } = CcchMessage::parse(&echo).unwrap() else {
                panic!("unknown echo extension")
            };
            assert_eq!(body.as_slice(), &echo[2..]);
        }
        for bits in [0x40, 0x80, 0xC0] {
            let mut request = request;
            let mut echo = echo;
            request[1] |= bits;
            echo[1] |= bits;
            assert!(matches!(
                RachMessage::parse(&request).unwrap(),
                RachMessage::Other { .. }
            ));
            assert!(matches!(
                CcchMessage::parse(&echo).unwrap(),
                CcchMessage::Other { .. }
            ));
        }
        for length in 12..=32 {
            assert!(CcchMessage::parse(&vec![0; length]).is_err());
            assert!(RachMessage::parse(&vec![0; length]).is_err());
        }
        let mut request = request;
        let mut echo = echo;
        request[0] = 0x17;
        echo[0] = 0x17;
        assert!(matches!(
            RachMessage::parse(&request).unwrap(),
            RachMessage::Other { .. }
        ));
        assert!(matches!(
            CcchMessage::parse(&echo).unwrap(),
            CcchMessage::Other { .. }
        ));
    }
}
