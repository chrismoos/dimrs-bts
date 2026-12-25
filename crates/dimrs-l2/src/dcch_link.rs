//! DCCH and dispatch ACCH segment reassembly and retransmission detection.
//!
//! Per SAPI:
//!
//! 1. A frame with a Layer 3 part that repeats the previous frame's control, M/L and Layer 3
//!    octets is a retransmission and is dropped. The echo frame ($C4) is never one.
//! 2. Otherwise the Layer 3 part is appended to the SAPI's pending message. With M = 1 the frame
//!    is a segment. With M = 0 the pending octets are a complete Layer 3 message.
//!
//! Framing only: the Layer 3 octets are not parsed here.

#[cfg(test)]
use dimrs_coding::dcch::DCCH_OCTETS;

use crate::L2Error;
use crate::dcch_frame::{DCCH_MAX_PAYLOAD_OCTETS, DcchControl, DcchFrame};

/// Segments one reassembled message may span.
pub const DCCH_MAX_SEGMENTS: usize = 8;
pub const DCCH_MAX_MESSAGE_OCTETS: usize = DCCH_MAX_SEGMENTS * DCCH_MAX_PAYLOAD_OCTETS;

const SAPI_COUNT: usize = 8;

/// A reassembled DCCH Layer 3 message, borrowed from the link until its next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DcchMessage<'a> {
    pub sapi: u8,
    pub octets: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DcchFrameOutcome<'a> {
    /// No Layer 3 part: idle fill, receive ready, or an empty I-frame.
    NoPayload,
    /// A repeat of the previous I-frame on this SAPI, dropped.
    Retransmission,
    /// A segment with M = 1. The message continues in a later frame.
    Segment,
    /// The frame completes a Layer 3 message.
    Message(DcchMessage<'a>),
}

#[derive(Clone, Copy, Debug)]
struct SapiState {
    pending: [u8; DCCH_MAX_MESSAGE_OCTETS],
    pending_len: usize,
    /// `pending` holds a message already returned, so the next payload starts a new one.
    completed: bool,
    last: Option<([u8; crate::dcch_frame::MAX_CONTROL_OCTETS], usize)>,
}

impl Default for SapiState {
    fn default() -> Self {
        Self {
            pending: [0; DCCH_MAX_MESSAGE_OCTETS],
            pending_len: 0,
            completed: false,
            last: None,
        }
    }
}

/// Keep one link per mobile session, with independent reassembly for each SAPI.
#[derive(Clone, Debug, Default)]
pub struct DcchLink {
    sapis: [SapiState; SAPI_COUNT],
}

impl DcchLink {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds the next frame of the session. Fails when a message grows past
    /// [`DCCH_MAX_MESSAGE_OCTETS`], which drops the pending octets.
    pub fn push<const OCTETS: usize>(
        &mut self,
        frame: &DcchFrame<OCTETS>,
    ) -> Result<DcchFrameOutcome<'_>, L2Error> {
        const { assert!(OCTETS <= crate::dcch_frame::MAX_CONTROL_OCTETS) };
        let payload = frame.payload();
        if payload.is_empty() {
            return Ok(DcchFrameOutcome::NoPayload);
        }
        let state = &mut self.sapis[usize::from(frame.sapi) % SAPI_COUNT];
        let content = frame.content();
        let repeats_last = state
            .last
            .is_some_and(|(last, len)| &last[..len] == content);
        if frame.control != DcchControl::Echo && repeats_last {
            return Ok(DcchFrameOutcome::Retransmission);
        }
        let mut last = [0; crate::dcch_frame::MAX_CONTROL_OCTETS];
        last[..content.len()].copy_from_slice(content);
        state.last = Some((last, content.len()));

        if state.completed {
            state.pending_len = 0;
            state.completed = false;
        }
        let end = state.pending_len + payload.len();
        if end > DCCH_MAX_MESSAGE_OCTETS {
            state.pending_len = 0;
            return Err(L2Error::DcchMessageTooLong {
                sapi: frame.sapi,
                octets: end,
            });
        }
        state.pending[state.pending_len..end].copy_from_slice(payload);
        state.pending_len = end;
        if frame.more {
            return Ok(DcchFrameOutcome::Segment);
        }
        state.completed = true;
        Ok(DcchFrameOutcome::Message(DcchMessage {
            sapi: frame.sapi,
            octets: &state.pending[..end],
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dcch_frame::SAPI_SIGNALLING;

    fn frame(control: u8, more: bool, payload: &[u8]) -> DcchFrame {
        let mut o = [0x5A; DCCH_OCTETS];
        o[0] = control;
        o[1] = (u8::from(more) << 7) | payload.len() as u8;
        o[2..2 + payload.len()].copy_from_slice(payload);
        DcchFrame::from_octets(SAPI_SIGNALLING, o)
    }

    #[test]
    fn variable_length_control_frames_reassemble_without_dcch_sized_truncation() {
        const LONG_OCTETS: usize = crate::dcch_frame::MAX_CONTROL_OCTETS;
        const LONG_PAYLOAD: usize = LONG_OCTETS - 2;
        const SHORT_OCTETS: usize = 6;
        let mut first = [0xAA; LONG_OCTETS];
        first[0] = 0;
        first[1] = 0x80 | LONG_PAYLOAD as u8;
        let first = DcchFrame::from_octets(SAPI_SIGNALLING, first);
        let mut link = DcchLink::new();
        assert_eq!(link.push(&first).unwrap(), DcchFrameOutcome::Segment);
        assert_eq!(link.push(&first).unwrap(), DcchFrameOutcome::Retransmission);
        let last = DcchFrame::<SHORT_OCTETS>::from_octets(SAPI_SIGNALLING, [0x10, 4, 1, 2, 3, 4]);
        let DcchFrameOutcome::Message(message) = link.push(&last).unwrap() else {
            panic!("second frame must complete the message");
        };
        assert_eq!(message.octets.len(), LONG_PAYLOAD + last.payload().len());
        assert_eq!(&message.octets[..LONG_PAYLOAD], &[0xAA; LONG_PAYLOAD]);
        assert_eq!(&message.octets[LONG_PAYLOAD..], last.payload());
    }

    #[test]
    fn segments_concatenate_and_a_repeat_is_a_retransmission() {
        let mut link = DcchLink::new();
        let first = frame(0x00, true, &[0x05; 34]);
        let last = frame(0x10, false, &[0xFF, 0x28, 0x00, 0x01]);
        assert_eq!(link.push(&first).unwrap(), DcchFrameOutcome::Segment);
        let DcchFrameOutcome::Message(m) = link.push(&last).unwrap() else {
            panic!("second frame completes the message");
        };
        assert_eq!(m.octets.len(), 38);
        assert_eq!(m.octets[34..], [0xFF, 0x28, 0x00, 0x01]);
        assert_eq!(link.push(&last).unwrap(), DcchFrameOutcome::Retransmission);
    }

    #[test]
    fn echo_frames_are_never_retransmissions() {
        let mut link = DcchLink::new();
        let echo = frame(0xC4, false, &[0x06, 0x27]);
        assert!(matches!(
            link.push(&echo).unwrap(),
            DcchFrameOutcome::Message(_)
        ));
        assert!(matches!(
            link.push(&echo).unwrap(),
            DcchFrameOutcome::Message(_)
        ));
    }

    #[test]
    fn frames_without_payload_leave_the_state_alone() {
        let mut link = DcchLink::new();
        let rr = frame(0x81, false, &[]);
        assert_eq!(link.push(&rr).unwrap(), DcchFrameOutcome::NoPayload);
    }

    #[test]
    fn overlong_messages_are_rejected() {
        let mut link = DcchLink::new();
        for ns in 0..DCCH_MAX_SEGMENTS as u8 {
            let f = frame(ns << 4, true, &[ns; 34]);
            assert_eq!(link.push(&f).unwrap(), DcchFrameOutcome::Segment);
        }
        assert!(matches!(
            link.push(&frame(0x70, false, &[1])),
            Err(L2Error::DcchMessageTooLong { .. })
        ));
    }
}
