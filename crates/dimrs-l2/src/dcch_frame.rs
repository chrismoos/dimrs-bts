//! DCCH Layer 2 frame (US iDEN layout, not in STD-32).
//!
//! A downlink DCCH PDU is 291 bits after CRC-29 and descrambling:
//!
//! | Bits / octet | Field |
//! |---|---|
//! | bits 0–2 | SAPI: 0 RR/MM/CC, 3 SMS |
//! | octet 0 | control: $C0 idle (rest zero), $C2 mobile contention request, $C4 first downlink frame echoing the mobile's initial message (contention resolution), $8n receive ready with N(R) = n, otherwise an I-frame with N(S) in bits 6–4 and N(R) in bits 3–0 |
//! | octet 1 | bit 8 M (more segments follow), bits 7–1 length L of the Layer 3 part in this frame |
//! | octets 2.. | Layer 3, L octets (at most 34). The rest is fill and is not zero |
//!
//! STD-32 does not specify the control meanings.

use serde::Serialize;

use dimrs_coding::dcch::{DCCH_OCTETS, DcchPdu, dcch_octets, dcch_sapi};

/// SAPI of RR, MM and CC signaling.
pub const SAPI_SIGNALLING: u8 = 0;
/// SAPI of SMS.
pub const SAPI_SMS: u8 = 3;

pub const DCCH_MAX_PAYLOAD_OCTETS: usize = DCCH_OCTETS - HEADER_OCTETS;

pub const MAX_CONTROL_OCTETS: usize = 56;
const HEADER_OCTETS: usize = 2;
const CONTROL_IDLE: u8 = 0xC0;
const CONTROL_ECHO: u8 = 0xC4;
const CONTROL_ESTABLISH: u8 = 0xC2;
const CONTROL_FORMAT_MASK: u8 = 0xC0;
const CONTROL_RECEIVE_READY: u8 = 0x80;
const NR_MASK: u8 = 0x0F;
const NS_SHIFT: u32 = 4;
const NS_MASK: u8 = 0x07;
const MORE_BIT: u8 = 0x80;
const LENGTH_MASK: u8 = 0x7F;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DcchControl {
    /// $C0.
    Idle,
    /// $C2, the mobile's initial contention request.
    Establish,
    /// $C4, echoing the mobile's initial message.
    Echo,
    /// $8n.
    ReceiveReady { nr: u8 },
    /// Any other value.
    Information { ns: u8, nr: u8 },
}

impl DcchControl {
    pub fn from_octet(octet: u8) -> Self {
        match octet {
            CONTROL_IDLE => Self::Idle,
            o if o & CONTROL_FORMAT_MASK == CONTROL_RECEIVE_READY => {
                Self::ReceiveReady { nr: o & NR_MASK }
            }
            CONTROL_ECHO => Self::Echo,
            CONTROL_ESTABLISH => Self::Establish,
            o => Self::Information {
                ns: (o >> NS_SHIFT) & NS_MASK,
                nr: o & NR_MASK,
            },
        }
    }
}

/// ACCH has 6 + 10·(m − 1) octets after SAPI, DCCH has 36.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DcchFrame<const OCTETS: usize = DCCH_OCTETS> {
    pub sapi: u8,
    pub control: DcchControl,
    /// M: more segments of this Layer 3 message follow.
    pub more: bool,
    /// L as sent. Zero for idle fill and receive-ready frames.
    pub length: u8,
    octets: [u8; OCTETS],
}

impl DcchFrame {
    pub fn from_pdu(pdu: &DcchPdu) -> Self {
        Self::from_octets(dcch_sapi(pdu), dcch_octets(pdu))
    }
}

impl<const OCTETS: usize> DcchFrame<OCTETS> {
    pub fn from_octets(sapi: u8, octets: [u8; OCTETS]) -> Self {
        const { assert!(OCTETS >= HEADER_OCTETS && OCTETS <= MAX_CONTROL_OCTETS) };

        let control_octet = octets[0];
        let idle_fill = control_octet == CONTROL_IDLE && octets[1..].iter().all(|&o| o == 0);
        let receive_ready = control_octet & CONTROL_FORMAT_MASK == CONTROL_RECEIVE_READY;
        let (more, length) = if idle_fill || receive_ready {
            (false, 0)
        } else {
            (octets[1] & MORE_BIT != 0, octets[1] & LENGTH_MASK)
        };
        Self {
            sapi,
            control: DcchControl::from_octet(control_octet),
            more,
            length,
            octets,
        }
    }

    pub fn control_octet(&self) -> u8 {
        self.octets[0]
    }

    pub fn octets(&self) -> &[u8; OCTETS] {
        &self.octets
    }

    pub fn payload(&self) -> &[u8] {
        let len = usize::from(self.length).min(OCTETS - HEADER_OCTETS);
        &self.octets[HEADER_OCTETS..HEADER_OCTETS + len]
    }

    /// Control, M/L and the Layer 3 part as sent: what a retransmission repeats.
    pub(crate) fn content(&self) -> &[u8] {
        let len = (HEADER_OCTETS + usize::from(self.length)).min(OCTETS);
        &self.octets[..len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn octets(prefix: &[u8], fill: u8) -> [u8; DCCH_OCTETS] {
        let mut o = [fill; DCCH_OCTETS];
        o[..prefix.len()].copy_from_slice(prefix);
        o
    }

    #[test]
    fn control_octet_kinds() {
        assert_eq!(DcchControl::from_octet(0xC0), DcchControl::Idle);
        assert_eq!(DcchControl::from_octet(0xC4), DcchControl::Echo);
        assert_eq!(DcchControl::from_octet(0xC2), DcchControl::Establish);
        assert_eq!(
            DcchControl::from_octet(0x84),
            DcchControl::ReceiveReady { nr: 4 }
        );
        assert_eq!(
            DcchControl::from_octet(0x22),
            DcchControl::Information { ns: 2, nr: 2 }
        );
    }

    #[test]
    fn idle_and_receive_ready_frames_carry_no_payload() {
        let idle = DcchFrame::from_octets(SAPI_SMS, octets(&[0xC0], 0));
        assert_eq!((idle.control, idle.payload()), (DcchControl::Idle, &[][..]));
        let rr = DcchFrame::from_octets(SAPI_SIGNALLING, octets(&[0x81, 0x05], 0x5A));
        assert_eq!(rr.payload(), &[] as &[u8]);
    }

    #[test]
    fn information_frame_reads_more_and_length() {
        let f = DcchFrame::from_octets(SAPI_SIGNALLING, octets(&[0x00, 0x80 | 34], 0x11));
        assert!(f.more);
        assert_eq!(f.length, 34);
        assert_eq!(f.payload(), &[0x11; 34]);
        let long = DcchFrame::from_octets(SAPI_SIGNALLING, octets(&[0x10, 0x7F], 0x22));
        assert_eq!(long.payload().len(), DCCH_MAX_PAYLOAD_OCTETS);
        assert_eq!(long.content().len(), DCCH_OCTETS);
    }
}
