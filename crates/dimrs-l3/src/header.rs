//! Layer 3 message header (STD-32 §4.5.3).
//!
//! | Octet | Bits | Field |
//! |---|---|---|
//! | 0 | 4–1 | protocol discriminator |
//! | 0 | 8–5 | transaction identifier: bit 8 TI flag, bits 7–5 TI value |
//! | 1 | 8 | 0 |
//! | 1 | 7 | N(S), the uplink MM/CM sequence number, 0 on the downlink |
//! | 1 | 6–1 | message type |

use serde::Serialize;

use crate::L3Error;
use crate::ie::Reader;

/// STD-32 Table 4.5.3.4-1 and GSM 04.11/04.80 protocol discriminator assignments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolDiscriminator {
    /// $0, used by the all-zero null PDU.
    Null,
    /// $3.
    CallControl,
    /// $5.
    MobilityManagement,
    /// $6.
    RadioResource,
    /// $7, the second RR discriminator (dispatch, registration and paging procedures).
    RadioResource2,
    /// $9, SMS on the DCCH (GSM 04.11 style, not in STD-32).
    Sms,
    /// GSM 04.80 §3.2, call-independent supplementary services.
    SupplementaryServices,
    /// $D.
    DispatchCallControl,
    /// $E.
    DispatchCallControl2,
    Other(u8),
}

const PD_NULL: u8 = 0x0;
const PD_CALL_CONTROL: u8 = 0x3;
const PD_MOBILITY_MANAGEMENT: u8 = 0x5;
const PD_RADIO_RESOURCE: u8 = 0x6;
const PD_RADIO_RESOURCE_2: u8 = 0x7;
const PD_SMS: u8 = 0x9;
const PD_SUPPLEMENTARY_SERVICES: u8 = 0xB;
const PD_DISPATCH_CALL_CONTROL: u8 = 0xD;
const PD_DISPATCH_CALL_CONTROL_2: u8 = 0xE;

impl ProtocolDiscriminator {
    pub fn from_nibble(nibble: u8) -> Self {
        match nibble & NIBBLE_MASK {
            PD_NULL => Self::Null,
            PD_CALL_CONTROL => Self::CallControl,
            PD_MOBILITY_MANAGEMENT => Self::MobilityManagement,
            PD_RADIO_RESOURCE => Self::RadioResource,
            PD_RADIO_RESOURCE_2 => Self::RadioResource2,
            PD_SMS => Self::Sms,
            PD_SUPPLEMENTARY_SERVICES => Self::SupplementaryServices,
            PD_DISPATCH_CALL_CONTROL => Self::DispatchCallControl,
            PD_DISPATCH_CALL_CONTROL_2 => Self::DispatchCallControl2,
            other => Self::Other(other),
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Self::Null => PD_NULL,
            Self::CallControl => PD_CALL_CONTROL,
            Self::MobilityManagement => PD_MOBILITY_MANAGEMENT,
            Self::RadioResource => PD_RADIO_RESOURCE,
            Self::RadioResource2 => PD_RADIO_RESOURCE_2,
            Self::Sms => PD_SMS,
            Self::SupplementaryServices => PD_SUPPLEMENTARY_SERVICES,
            Self::DispatchCallControl => PD_DISPATCH_CALL_CONTROL,
            Self::DispatchCallControl2 => PD_DISPATCH_CALL_CONTROL_2,
            Self::Other(v) => v,
        }
    }
}

const NIBBLE_MASK: u8 = 0x0F;
const NIBBLE_BITS: u32 = 4;
const NS_BIT: u8 = 0x40;
const MESSAGE_TYPE_MASK: u8 = 0x3F;

pub const HEADER_OCTETS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Header {
    pub pd: ProtocolDiscriminator,
    /// TI flag and value, octet 0 bits 8–5. 0 when unused.
    pub ti: u8,
    /// N(S), octet 1 bit 7.
    pub ns: bool,
    /// Octet 1 bits 6–1.
    pub message_type: u8,
}

impl Header {
    /// A downlink header: no transaction identifier and N(S) clear, as every broadcast and
    /// common-control message on air has.
    pub fn downlink(pd: ProtocolDiscriminator, message_type: u8) -> Self {
        Self {
            pd,
            ti: 0,
            ns: false,
            message_type,
        }
    }

    /// The two header octets. Fields wider than the header holds are cut, which
    /// [`Self::parse`] and [`Self::downlink`] never produce.
    pub fn octets(&self) -> [u8; HEADER_OCTETS] {
        [
            ((self.ti & NIBBLE_MASK) << NIBBLE_BITS) | (self.pd.wire() & NIBBLE_MASK),
            (if self.ns { NS_BIT } else { 0 }) | (self.message_type & MESSAGE_TYPE_MASK),
        ]
    }

    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(octets);
        let [first, second] = r.array()?;
        Ok(Self {
            pd: ProtocolDiscriminator::from_nibble(first),
            ti: first >> NIBBLE_BITS,
            ns: second & NS_BIT != 0,
            message_type: second & MESSAGE_TYPE_MASK,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_splits_pd_ti_and_type() {
        let h = Header::parse(&[0x89, 0x01]).unwrap();
        assert_eq!(h.pd, ProtocolDiscriminator::Sms);
        assert_eq!((h.ti, h.ns, h.message_type), (8, false, 0x01));
        let h = Header::parse(&[0x07, 0x7A]).unwrap();
        assert_eq!(h.pd, ProtocolDiscriminator::RadioResource2);
        assert_eq!((h.ns, h.message_type), (true, 0x3A));
    }

    #[test]
    fn unlisted_pd_keeps_its_value() {
        let pd = ProtocolDiscriminator::from_nibble(0x4);
        assert_eq!(pd, ProtocolDiscriminator::Other(0x4));
        assert_eq!(pd.wire(), 0x4);
        for v in 0..16 {
            assert_eq!(ProtocolDiscriminator::from_nibble(v).wire(), v);
        }
    }

    #[test]
    fn octets_invert_parse() {
        for octets in [[0x89, 0x01], [0x07, 0x7A], [0x06, 0x18], [0x00, 0x00]] {
            assert_eq!(Header::parse(&octets).unwrap().octets(), octets);
        }
        assert_eq!(
            Header::downlink(ProtocolDiscriminator::RadioResource, 0x3F).octets(),
            [0x06, 0x3F]
        );
    }

    #[test]
    fn one_octet_is_truncated() {
        assert!(matches!(
            Header::parse(&[0x06]),
            Err(L3Error::Truncated { .. })
        ));
    }
}
