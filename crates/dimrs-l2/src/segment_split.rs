//! Splitting a broadcast message into BCCH or downlink TCCH segments, the inverse of
//! [`crate::segment_assembler`] (US iDEN framing that STD-32 does not
//! specify).
//!
//! One System Information message does not fit a single 11-octet protocol unit, so it is cut
//! into 9-octet pieces sent in consecutive broadcast slots. Each piece gets the two header
//! octets the receiver reassembles by: flags and segment index, then the tag with the
//! number of segments in its low nibble.
//!
//! The last segment is zero padded, so the reassembled message is always a multiple of 9 octets
//! and the receiver sees the trailing zeros.

use crate::L2Error;
use crate::segment_assembler::{MAX_SEGMENTS, PDU_OCTETS, SEGMENT_PAYLOAD_OCTETS, Segment};

const NIBBLE_MASK: u8 = 0x0F;
const NIBBLE_BITS: u32 = 4;

#[derive(Clone, Debug)]
pub struct MessageSegments<'a> {
    message: &'a [u8],
    flags: u8,
    tag: u8,
    next: u8,
}

impl<'a> MessageSegments<'a> {
    /// Cuts `message` into segments. `flags` is the high nibble of octet 0 ($0 on the TCCH, $0 or
    /// $C on the BCCH) and `version` the tag's high nibble, which STD-32 §4.3.6 has the mobile
    /// track for a change of broadcast contents.
    pub fn new(message: &'a [u8], flags: u8, version: u8) -> Result<Self, L2Error> {
        if message.is_empty() {
            return Err(L2Error::BroadcastMessageEmpty);
        }
        let count = message.len().div_ceil(SEGMENT_PAYLOAD_OCTETS);
        if count > MAX_SEGMENTS {
            return Err(L2Error::BroadcastMessageTooLong {
                octets: message.len(),
                max_segments: MAX_SEGMENTS,
            });
        }
        Ok(Self {
            message,
            flags: flags & NIBBLE_MASK,
            tag: ((version & NIBBLE_MASK) << NIBBLE_BITS) | count as u8,
            next: 0,
        })
    }

    /// Version in the high nibble, segment count in the low one.
    pub fn tag(&self) -> u8 {
        self.tag
    }

    pub fn len(&self) -> usize {
        usize::from(self.tag & NIBBLE_MASK)
    }

    pub fn is_empty(&self) -> bool {
        false
    }
}

impl Iterator for MessageSegments<'_> {
    type Item = Segment;

    fn next(&mut self) -> Option<Segment> {
        let index = usize::from(self.next);
        if index >= self.len() {
            return None;
        }
        self.next += 1;
        let start = index * SEGMENT_PAYLOAD_OCTETS;
        let available =
            &self.message[start..self.message.len().min(start + SEGMENT_PAYLOAD_OCTETS)];
        let mut payload = [0; SEGMENT_PAYLOAD_OCTETS];
        payload[..available.len()].copy_from_slice(available);
        Some(Segment {
            flags: self.flags,
            index: index as u8,
            tag: self.tag,
            payload,
        })
    }
}

impl Segment {
    pub fn to_pdu(&self) -> [u8; PDU_OCTETS] {
        let mut pdu = [0; PDU_OCTETS];
        pdu[0] = ((self.flags & NIBBLE_MASK) << NIBBLE_BITS) | (self.index & NIBBLE_MASK);
        pdu[1] = self.tag;
        pdu[2..].copy_from_slice(&self.payload);
        pdu
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SegmentAssembler;

    #[test]
    fn segments_reassemble_into_the_padded_message() {
        let message: Vec<u8> = (1..=20).collect();
        let segments = MessageSegments::new(&message, 0xC, 0xA).unwrap();
        assert_eq!((segments.tag(), segments.len()), (0xA3, 3));
        let pdus: Vec<[u8; PDU_OCTETS]> = segments.map(|s| s.to_pdu()).collect();
        assert_eq!(pdus.len(), 3);
        assert_eq!(pdus[0][..2], [0xC0, 0xA3]);
        assert_eq!(pdus[2][..2], [0xC2, 0xA3]);
        let mut assembler = SegmentAssembler::new();
        let assembled = pdus
            .iter()
            .filter_map(|p| assembler.push(&Segment::parse(p).unwrap()))
            .last()
            .unwrap();
        assert_eq!((assembled.flags, assembled.tag), (0xC, 0xA3));
        assert_eq!(&assembled.octets()[..20], &message[..]);
        assert!(assembled.octets()[20..].iter().all(|&o| o == 0));
    }

    #[test]
    fn a_message_of_one_segment_keeps_its_count() {
        let segments = MessageSegments::new(&[0xFF; 9], 0, 0).unwrap();
        assert_eq!(segments.tag(), 0x01);
        let parsed = Segment::parse(&segments.clone().next().unwrap().to_pdu()).unwrap();
        assert_eq!(parsed, segments.last().unwrap());
    }

    #[test]
    fn an_empty_or_oversized_message_is_rejected() {
        assert_eq!(
            MessageSegments::new(&[], 0, 0).err(),
            Some(L2Error::BroadcastMessageEmpty)
        );
        assert_eq!(
            MessageSegments::new(&[0; 136], 0, 0).err(),
            Some(L2Error::BroadcastMessageTooLong {
                octets: 136,
                max_segments: MAX_SEGMENTS
            })
        );
        assert!(MessageSegments::new(&[0; 135], 0, 0).is_ok());
    }
}
