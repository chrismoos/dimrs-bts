use serde::Serialize;

use crate::ie::{NetworkCode, Reader};
use crate::{L3Error, ProtocolDiscriminator};

pub const REQUEST: u8 = 0x08;
const ECHO: u8 = 0x09;
const ACCEPT: u8 = 0x0A;
const REJECT: u8 = 0x0B;
const ID_MAX: u32 = 0xFF_FFFF;
const VALUE_OCTETS: usize = NetworkCode::OCTETS + 2 + 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RegistrationRenewal {
    pub network: NetworkCode,
    pub local_lai: u16,
    pub individual_id: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RenewalResponse {
    Echo,
    Accept,
    Reject,
}

impl RenewalResponse {
    pub fn wire(self) -> u8 {
        match self {
            Self::Echo => ECHO,
            Self::Accept => ACCEPT,
            Self::Reject => REJECT,
        }
    }

    pub fn from_wire(value: u8) -> Option<Self> {
        match value {
            ECHO => Some(Self::Echo),
            ACCEPT => Some(Self::Accept),
            REJECT => Some(Self::Reject),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Echo => "Registration Renewal Request Echo",
            Self::Accept => "Registration Renewal Accept",
            Self::Reject => "Registration Renewal Reject",
        }
    }
}

impl RegistrationRenewal {
    // STD-32 Tables 4.5.2.1-50–53 define the stored DLAI and Individual ID in every renewal message.
    pub fn read(reader: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            network: NetworkCode::from_octets(reader.array()?),
            local_lai: reader.u16()?,
            individual_id: reader.u24()?,
        })
    }

    pub fn encode(
        self,
        response: RenewalResponse,
    ) -> Result<[u8; crate::ccch::CCCH_PDU_OCTETS], L3Error> {
        let individual =
            crate::encode::fits("renewal individual ID", self.individual_id, ID_MAX)?.to_be_bytes();
        let mut out = crate::ccch::NULL_FILL;
        out[0] = ProtocolDiscriminator::RadioResource2.wire();
        out[1] = response.wire();
        let start = crate::header::HEADER_OCTETS;
        let end = start + VALUE_OCTETS;
        out[start..end].copy_from_slice(&[
            self.network.octets[0],
            self.network.octets[1],
            self.network.octets[2],
            self.local_lai.to_be_bytes()[0],
            self.local_lai.to_be_bytes()[1],
            individual[1],
            individual[2],
            individual[3],
        ]);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CcchMessage, RachMessage};

    const HANDSET_REQUEST: [u8; 11] = [7, 8, 0x13, 0xF6, 0x10, 0, 0x3F, 0, 0, 1, 0];

    #[test]
    fn request_and_responses_retain_the_old_location_and_individual() {
        let RachMessage::RegistrationRenewal(request) =
            RachMessage::parse(&HANDSET_REQUEST).unwrap()
        else {
            panic!("renewal request expected");
        };
        assert_eq!(
            request.network,
            NetworkCode::from_digits(316, 1, 2).unwrap()
        );
        assert_eq!(request.local_lai, 63);
        assert_eq!(request.individual_id, 1);
        for response in [
            RenewalResponse::Echo,
            RenewalResponse::Accept,
            RenewalResponse::Reject,
        ] {
            let encoded = request.encode(response).unwrap();
            assert_eq!(&encoded[2..], &HANDSET_REQUEST[2..]);
            assert_eq!(encoded[1], response.wire());
            let decoded = CcchMessage::parse(&encoded).unwrap();
            assert_eq!(
                decoded,
                CcchMessage::RegistrationRenewal {
                    response,
                    registration: request
                }
            );
            assert_eq!(decoded.partial_id(), Some(dimrs_l2::ccch::partial_id(1)));
        }
    }

    #[test]
    fn truncated_requests_fail_and_unknown_extensions_remain_lossless() {
        for end in 0..10 {
            assert!(RachMessage::parse(&HANDSET_REQUEST[..end]).is_err());
        }
        let mut extended = HANDSET_REQUEST;
        extended[10] = 0x80;
        let RachMessage::Other { body, .. } = RachMessage::parse(&extended).unwrap() else {
            panic!("unrecognized extension expected");
        };
        assert_eq!(body.as_slice(), &extended[2..]);
        let mut request = RegistrationRenewal {
            network: NetworkCode::from_octets([0; 3]),
            local_lai: 0,
            individual_id: ID_MAX,
        };
        assert!(request.encode(RenewalResponse::Accept).is_ok());
        request.individual_id += 1;
        assert!(request.encode(RenewalResponse::Accept).is_err());
    }
}
