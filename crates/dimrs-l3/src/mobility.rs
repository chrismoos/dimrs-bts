//! GSM 04.08 §§9.2.1, 9.2.3 and 9.2.7–8 define fixed MM authentication and abort bodies.

pub mod reject_cause;
pub use reject_cause::{GsmRejectCause, GsmRejectCauseMeaning};

use serde::Serialize;

use crate::{L3Error, ie::Reader};

const AUTHENTICATION_REJECT: u8 = 0x11;
const AUTHENTICATION_RESPONSE: u8 = 0x14;
const CM_SERVICE_ABORT: u8 = 0x23;
const ABORT: u8 = 0x29;
const MESSAGE_TYPE_MASK: u8 = 0x3F;
const US_MESSAGE_TYPE: u8 = 0x80;
const SRES_OCTETS: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MobilityBody {
    AuthenticationReject,
    AuthenticationResponse {
        #[serde(serialize_with = "crate::hex::serialize")]
        sres: [u8; SRES_OCTETS],
    },
    CmServiceAbort,
    Abort {
        cause: u8,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MobilityMessage {
    #[serde(flatten)]
    pub body: MobilityBody,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

impl MobilityMessage {
    pub(crate) fn parse(message_type: u8, octets: &[u8]) -> Result<Option<Self>, L3Error> {
        if message_type & US_MESSAGE_TYPE != 0 {
            return Ok(None);
        }
        let mut reader = Reader::new(octets);
        let body = match message_type & MESSAGE_TYPE_MASK {
            AUTHENTICATION_REJECT => MobilityBody::AuthenticationReject,
            AUTHENTICATION_RESPONSE => MobilityBody::AuthenticationResponse {
                sres: reader.array()?,
            },
            CM_SERVICE_ABORT => MobilityBody::CmServiceAbort,
            ABORT => MobilityBody::Abort {
                cause: reader.u8()?,
            },
            _ => return Ok(None),
        };
        Ok(Some(Self {
            body,
            trailing: reader.rest().to_vec(),
        }))
    }

    pub fn name(&self) -> &'static str {
        match self.body {
            MobilityBody::AuthenticationReject => "Authentication Reject",
            MobilityBody::AuthenticationResponse { .. } => "Authentication Response",
            MobilityBody::CmServiceAbort => "CM Service Abort",
            MobilityBody::Abort { .. } => "Abort",
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.trailing.is_empty()
            || matches!(self.body, MobilityBody::Abort { cause } if !GsmRejectCause::from_wire(cause).is_defined())
    }

    pub fn encode(&self) -> Vec<u8> {
        let kind = match self.body {
            MobilityBody::AuthenticationReject => AUTHENTICATION_REJECT,
            MobilityBody::AuthenticationResponse { .. } => AUTHENTICATION_RESPONSE,
            MobilityBody::CmServiceAbort => CM_SERVICE_ABORT,
            MobilityBody::Abort { .. } => ABORT,
        };
        let mut out = vec![
            crate::ProtocolDiscriminator::MobilityManagement.wire(),
            kind,
        ];
        match &self.body {
            MobilityBody::AuthenticationResponse { sres } => out.extend(sres),
            MobilityBody::Abort { cause } => out.push(*cause),
            _ => {}
        }
        out.extend(&self.trailing);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DcchL3Body, DcchL3Message};

    #[test]
    fn fixed_mm_messages_match_specification_bytes_and_preserve_extensions() {
        for (raw, name) in [
            (vec![5, 0x11], "Authentication Reject"),
            (
                vec![5, 0x14, 0x12, 0x34, 0x56, 0x78],
                "Authentication Response",
            ),
            (vec![5, 0x23], "CM Service Abort"),
            (vec![5, 0x29, 3], "Abort"),
        ] {
            let DcchL3Body::Mobility(message) = DcchL3Message::parse(&raw).unwrap().body else {
                panic!("MM expected")
            };
            assert_eq!(message.name(), name);
            assert_eq!(message.encode(), raw);
            assert!(message.trailing.is_empty());
            let mut sequenced = raw.clone();
            sequenced[1] |= 0x40;
            assert_eq!(
                DcchL3Message::parse(&sequenced).unwrap().body,
                DcchL3Body::Mobility(message)
            );
            let mut extended = raw;
            extended.extend([0xAA, 0xBB]);
            let DcchL3Body::Mobility(message) = DcchL3Message::parse(&extended).unwrap().body
            else {
                panic!("MM expected")
            };
            assert_eq!(message.trailing, [0xAA, 0xBB]);
            assert_eq!(message.encode(), extended);
        }
        let message = MobilityMessage {
            body: MobilityBody::AuthenticationResponse {
                sres: [0x12, 0x34, 0x56, 0x78],
            },
            trailing: Vec::new(),
        };
        assert_eq!(message.encode(), [5, 0x14, 0x12, 0x34, 0x56, 0x78]);
        for length in 2..6 {
            assert!(DcchL3Message::parse(&message.encode()[..length]).is_err());
        }
        assert!(DcchL3Message::parse(&[5, 0x29]).is_err());
    }

    #[test]
    fn proprietary_high_bit_types_cannot_alias_gsm_authentication_or_service_messages() {
        for raw in [
            vec![5, 0x91],
            vec![5, 0x94, 1, 2, 3, 4],
            vec![5, 0xA3],
            vec![5, 0xA9, 3],
            vec![5, 0x92],
            vec![5, 0xA4],
            vec![5, 0xA1],
            vec![5, 0xA2],
        ] {
            let DcchL3Body::Unknown { octets, .. } = DcchL3Message::parse(&raw).unwrap().body
            else {
                panic!("unknown proprietary type expected")
            };
            assert_eq!(octets, raw[2..]);
        }
        assert!(crate::registration::LocationUpdateRequest::parse(&[5, 0x88]).is_err());
        assert!(crate::registration::identity_response(&[5, 0x99]).is_err());
        for kind in [0x30, 0x31] {
            assert!(MobilityMessage::parse(kind, &[]).unwrap().is_none());
        }
    }
}
