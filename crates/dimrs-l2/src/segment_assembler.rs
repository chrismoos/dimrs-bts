//! Segmented broadcast messages on the BCCH and the downlink TCCH (US iDEN framing that
//! STD-32 does not specify).
//!
//! Every 11-octet PDU is `[header][tag][9 message octets]`:
//!
//! | Octet | Bits | Field |
//! |---|---|---|
//! | 0 | 8–5 | flags: $C or $0 on the BCCH depending on the network, $0 on the TCCH |
//! | 0 | 4–1 | segment index |
//! | 1 | 8–5 | tag high nibble |
//! | 1 | 4–1 | number of segments of the message |
//!
//! SI0 uses tag $02 (2 segments), SI1 $AA or $AF, the TCCH system information $06. Messages are
//! reassembled per (flags, tag) by concatenating segments 0..n−1. Trailing zero octets are
//! padding and are kept.
//!
//! [`SegmentAssembler`] stores each segment as it arrives, overwriting an earlier copy of the
//! same index, and emits the message once every index is present, then starts the next message
//! empty. A message can therefore combine segments from consecutive broadcast cycles, which only
//! matters for segments that change between cycles (the SI1 local time).

use crate::L2Error;

pub const PDU_OCTETS: usize = 11;
pub const SEGMENT_PAYLOAD_OCTETS: usize = 9;
/// The segment count is a nibble.
pub const MAX_SEGMENTS: usize = 15;
pub const MAX_MESSAGE_OCTETS: usize = MAX_SEGMENTS * SEGMENT_PAYLOAD_OCTETS;
/// Messages the assembler builds at once. On air there are two per channel (SI0 and SI1).
pub const ASSEMBLER_CAPACITY: usize = 4;

const NIBBLE_MASK: u8 = 0x0F;
const NIBBLE_BITS: u32 = 4;
const PAYLOAD_START: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// High nibble of octet 0.
    pub flags: u8,
    pub index: u8,
    pub tag: u8,
    pub payload: [u8; SEGMENT_PAYLOAD_OCTETS],
}

impl Segment {
    /// Reads a PDU. Fails when the tag announces no segments or the index is past the count.
    pub fn parse(pdu: &[u8; PDU_OCTETS]) -> Result<Self, L2Error> {
        let segment = Self {
            flags: pdu[0] >> NIBBLE_BITS,
            index: pdu[0] & NIBBLE_MASK,
            tag: pdu[1],
            payload: pdu[PAYLOAD_START..]
                .try_into()
                .expect("an 11-octet PDU has 9 payload octets"),
        };
        if segment.index >= segment.segment_count() {
            return Err(L2Error::SegmentIndex {
                index: segment.index,
                tag: segment.tag,
            });
        }
        Ok(segment)
    }

    /// Number of segments of the message, the tag's low nibble.
    pub fn segment_count(&self) -> u8 {
        self.tag & NIBBLE_MASK
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssembledMessage {
    pub flags: u8,
    pub tag: u8,
    octets: [u8; MAX_MESSAGE_OCTETS],
    len: usize,
}

impl AssembledMessage {
    /// The message, segment 0 first, including trailing padding.
    pub fn octets(&self) -> &[u8] {
        &self.octets[..self.len]
    }
}

#[derive(Clone, Copy, Debug)]
struct Assembly {
    flags: u8,
    tag: u8,
    present: u16,
    payload: [[u8; SEGMENT_PAYLOAD_OCTETS]; MAX_SEGMENTS],
    last_used: u64,
}

impl Assembly {
    fn new(segment: &Segment, now: u64) -> Self {
        Self {
            flags: segment.flags,
            tag: segment.tag,
            present: 0,
            payload: [[0; SEGMENT_PAYLOAD_OCTETS]; MAX_SEGMENTS],
            last_used: now,
        }
    }

    fn matches(&self, segment: &Segment) -> bool {
        self.flags == segment.flags && self.tag == segment.tag
    }
}

#[derive(Clone, Debug, Default)]
pub struct SegmentAssembler {
    assemblies: [Option<Assembly>; ASSEMBLER_CAPACITY],
    clock: u64,
}

impl SegmentAssembler {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a segment and returns the message it completes. When all assemblies are in use by
    /// other tags, the least recently used one is dropped.
    pub fn push(&mut self, segment: &Segment) -> Option<AssembledMessage> {
        self.clock += 1;
        let now = self.clock;
        let slot = self.slot_for(segment);
        let assembly = slot.get_or_insert_with(|| Assembly::new(segment, now));
        assembly.last_used = now;
        assembly.payload[usize::from(segment.index)] = segment.payload;
        assembly.present |= 1 << segment.index;
        let count = usize::from(segment.segment_count());
        let complete_mask = (1u16 << count) - 1;
        if assembly.present & complete_mask != complete_mask {
            return None;
        }
        let mut octets = [0; MAX_MESSAGE_OCTETS];
        for (chunk, payload) in octets
            .as_chunks_mut::<SEGMENT_PAYLOAD_OCTETS>()
            .0
            .iter_mut()
            .zip(&assembly.payload[..count])
        {
            chunk.copy_from_slice(payload);
        }
        let message = AssembledMessage {
            flags: assembly.flags,
            tag: assembly.tag,
            octets,
            len: count * SEGMENT_PAYLOAD_OCTETS,
        };
        *slot = None;
        Some(message)
    }

    fn slot_for(&mut self, segment: &Segment) -> &mut Option<Assembly> {
        let index = self
            .assemblies
            .iter()
            .position(|a| a.is_some_and(|a| a.matches(segment)))
            .or_else(|| self.assemblies.iter().position(Option::is_none))
            .unwrap_or_else(|| {
                self.assemblies
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, a)| a.map_or(0, |a| a.last_used))
                    .map(|(i, _)| i)
                    .expect("ASSEMBLER_CAPACITY is non-zero")
            });
        let slot = &mut self.assemblies[index];
        if slot.is_some_and(|a| !a.matches(segment)) {
            *slot = None;
        }
        slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pdu(header: u8, tag: u8, fill: u8) -> [u8; PDU_OCTETS] {
        let mut p = [fill; PDU_OCTETS];
        p[0] = header;
        p[1] = tag;
        p
    }

    #[test]
    fn two_segment_message_completes_in_any_order() {
        let mut a = SegmentAssembler::new();
        let s1 = Segment::parse(&pdu(0xC1, 0x02, 0xBB)).unwrap();
        let s0 = Segment::parse(&pdu(0xC0, 0x02, 0xAA)).unwrap();
        assert_eq!(a.push(&s1), None);
        let m = a.push(&s0).unwrap();
        assert_eq!((m.flags, m.tag), (0xC, 0x02));
        assert_eq!(m.octets()[..9], [0xAA; 9]);
        assert_eq!(m.octets()[9..], [0xBB; 9]);
        assert_eq!(a.push(&s0), None, "a completed message starts empty");
    }

    #[test]
    fn interleaved_tags_build_separately() {
        let mut a = SegmentAssembler::new();
        assert_eq!(a.push(&Segment::parse(&pdu(0x00, 0x03, 1)).unwrap()), None);
        assert_eq!(a.push(&Segment::parse(&pdu(0x00, 0x02, 2)).unwrap()), None);
        assert_eq!(a.push(&Segment::parse(&pdu(0x01, 0x03, 3)).unwrap()), None);
        let m = a
            .push(&Segment::parse(&pdu(0x01, 0x02, 4)).unwrap())
            .unwrap();
        assert_eq!(m.tag, 0x02);
        assert_eq!(m.octets().len(), 18);
        let m = a
            .push(&Segment::parse(&pdu(0x02, 0x03, 5)).unwrap())
            .unwrap();
        assert_eq!(m.tag, 0x03);
        assert_eq!(m.octets()[18..], [5; 9]);
    }

    #[test]
    fn index_past_the_count_is_rejected() {
        assert_eq!(
            Segment::parse(&pdu(0xC2, 0x02, 0)),
            Err(L2Error::SegmentIndex {
                index: 2,
                tag: 0x02
            })
        );
        assert!(Segment::parse(&pdu(0x00, 0xA0, 0)).is_err());
    }
}
