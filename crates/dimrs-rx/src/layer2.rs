//! Layer 2 and the broadcast and common control part of Layer 3 over decoded slots, in slot
//! order.
//!
//! | Slot | Output |
//! |---|---|
//! | BCCH PTUs | segments reassembled per (flags, tag), then [`BroadcastMessage`] |
//! | TCCH PTUs | the same, on a separate assembler |
//! | CCCH PTUs | one [`CcchMessage`] per CRC-valid PTU, with the SDB partial ID |
//! | DCCH blocks | Layer 2 frames, per-session segment reassembly and retransmission detection |
//!
//! DCCH sessions are keyed by the Layer-3 ID of the slot's $4 SDB. A block with a failed SDB
//! joins the session last seen on the same 12-slot channel within [`DCCH_LOOKBACK_SLOTS`].

use std::collections::{BTreeMap, HashMap};

use serde::{Serialize, Serializer};

use dimrs_coding::SlotNumber;
use dimrs_coding::ptu::{PTU_PDU_OCTETS, pdu_octets};
use dimrs_l2::segment_assembler::{AssembledMessage, Segment, SegmentAssembler};
use dimrs_l2::{
    DcchControl, DcchFrame, DcchFrameOutcome, DcchLink, L2Error, PcchChannel, SdbPayload,
};
use dimrs_l3::{BroadcastMessage, CcchMessage, DcchL3Message, Header, L3Error};

use crate::slot_decoder::{DCCH_INTERLEAVE, DCCH_LOOKBACK_SLOTS, DecodedSlot, DlPtus, SlotChannel};

fn hex<S: Serializer, T: AsRef<[u8]>>(octets: &T, serializer: S) -> Result<S::Ok, S::Error> {
    let text: String = octets.as_ref().iter().map(|o| format!("{o:02X}")).collect();
    serializer.serialize_str(&text)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastChannel {
    Bcch,
    Tcch,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BroadcastEvent {
    pub channel: BroadcastChannel,
    /// High nibble of the segment header octet.
    pub flags: u8,
    pub tag: u8,
    #[serde(serialize_with = "hex")]
    pub octets: Vec<u8>,
    pub message: Result<BroadcastMessage, L3Error>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CcchEvent {
    pub ptu: u8,
    /// `None` when the slot's CCCH SDB failed.
    pub partial_id: Option<u8>,
    #[serde(serialize_with = "hex")]
    pub octets: [u8; PTU_PDU_OCTETS],
    pub message: Result<CcchMessage, L3Error>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum DcchOutcome {
    NoPayload,
    Retransmission,
    Segment,
    Message {
        header: Option<Header>,
        #[serde(serialize_with = "hex")]
        octets: Vec<u8>,
        message: Result<DcchL3Message, L3Error>,
    },
    Error {
        error: L2Error,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DcchEvent {
    /// Layer-3 ID of the session, `None` when no $4 SDB identified it.
    pub session: Option<u32>,
    pub sapi: u8,
    pub control: DcchControl,
    pub more: bool,
    pub length: u8,
    pub outcome: DcchOutcome,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Layer2EventKind {
    Broadcast(BroadcastEvent),
    Ccch(CcchEvent),
    Dcch(DcchEvent),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Layer2Event {
    pub slot: usize,
    pub sn: u16,
    #[serde(flatten)]
    pub kind: Layer2EventKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CcchKind {
    Null,
    Message { pd: u8, message_type: u8 },
}

impl std::fmt::Display for CcchKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Null => f.write_str("null"),
            Self::Message { pd, message_type } => write!(f, "pd${pd:X}_type${message_type:02X}"),
        }
    }
}

/// Serialized as a string, because it keys [`Layer2Summary::ccch_messages`] and a JSON object
/// key cannot be a struct.
impl Serialize for CcchKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Layer2Summary {
    pub bcch_messages: BTreeMap<u8, usize>,
    pub system_information_0: usize,
    pub system_information_1: usize,
    pub tcch_messages: usize,
    /// BCCH and TCCH PTUs with an invalid segment header.
    pub segment_errors: usize,
    pub broadcast_parse_errors: usize,
    pub ccch_messages: BTreeMap<CcchKind, usize>,
    pub ccch_parse_errors: usize,
    pub dcch_sessions: usize,
    pub dcch_frames: usize,
    pub dcch_idle: usize,
    pub dcch_echo: usize,
    pub dcch_receive_ready: usize,
    pub dcch_information: usize,
    pub dcch_establish: usize,
    pub dcch_retransmissions: usize,
    pub dcch_segments: usize,
    pub dcch_messages: usize,
    pub dcch_messages_by_pd: BTreeMap<u8, usize>,
    pub dcch_errors: usize,
}

#[derive(Debug, Default)]
pub struct Layer2Decoder {
    bcch: SegmentAssembler,
    tcch: SegmentAssembler,
    dcch_sessions: HashMap<Option<u32>, DcchLink>,
    /// Session and slot index of the latest DCCH block per 12-slot channel.
    dcch_last: [Option<(Option<u32>, usize)>; DCCH_INTERLEAVE],
    summary: Layer2Summary,
}

impl Layer2Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, slot: &DecodedSlot, events: &mut Vec<Layer2Event>) {
        let Some(sn) = slot.sn else {
            return;
        };
        let mut emit = |kind| {
            events.push(Layer2Event {
                slot: slot.index,
                sn: sn.get(),
                kind,
            })
        };
        match &slot.channel {
            SlotChannel::Pcch(p) if p.channel == PcchChannel::Bcch => {
                self.broadcast(BroadcastChannel::Bcch, &p.ptus, &mut emit)
            }
            SlotChannel::Pcch(p) => self.ccch(slot, &p.ptus, &mut emit),
            SlotChannel::Tcch(ptus) => self.broadcast(BroadcastChannel::Tcch, ptus, &mut emit),
            SlotChannel::Dcch(Some(block)) => {
                let frame = DcchFrame::from_pdu(&block.bits);
                emit(Layer2EventKind::Dcch(self.dcch(slot, sn, &frame)));
            }
            SlotChannel::Dcch(None) | SlotChannel::Traffic | SlotChannel::Undecoded => {}
        }
    }

    pub fn into_summary(self) -> Layer2Summary {
        self.summary
    }

    fn broadcast(
        &mut self,
        channel: BroadcastChannel,
        ptus: &DlPtus,
        emit: &mut impl FnMut(Layer2EventKind),
    ) {
        for block in ptus.iter().flatten() {
            let segment = match Segment::parse(&pdu_octets(&block.bits)) {
                Ok(s) => s,
                Err(_) => {
                    self.summary.segment_errors += 1;
                    continue;
                }
            };
            let assembler = match channel {
                BroadcastChannel::Bcch => &mut self.bcch,
                BroadcastChannel::Tcch => &mut self.tcch,
            };
            if let Some(message) = assembler.push(&segment) {
                emit(Layer2EventKind::Broadcast(
                    self.broadcast_message(channel, &message),
                ));
            }
        }
    }

    fn broadcast_message(
        &mut self,
        channel: BroadcastChannel,
        assembled: &AssembledMessage,
    ) -> BroadcastEvent {
        let message = BroadcastMessage::parse(assembled.octets());
        let s = &mut self.summary;
        match channel {
            BroadcastChannel::Bcch => *s.bcch_messages.entry(assembled.tag).or_default() += 1,
            BroadcastChannel::Tcch => s.tcch_messages += 1,
        }
        match &message {
            Ok(BroadcastMessage::SystemInformation0(_)) => s.system_information_0 += 1,
            Ok(BroadcastMessage::SystemInformation1(_)) => s.system_information_1 += 1,
            Ok(_) => {}
            Err(_) => s.broadcast_parse_errors += 1,
        }
        BroadcastEvent {
            channel,
            flags: assembled.flags,
            tag: assembled.tag,
            octets: assembled.octets().to_vec(),
            message,
        }
    }

    fn ccch(&mut self, slot: &DecodedSlot, ptus: &DlPtus, emit: &mut impl FnMut(Layer2EventKind)) {
        let partial_ids = match slot.sdb_fields.map(|f| f.payload) {
            Some(SdbPayload::Ccch(c)) => Some(c.partial_ids),
            _ => None,
        };
        for (p, block) in ptus.iter().enumerate() {
            let Some(block) = block else {
                continue;
            };
            let octets = pdu_octets(&block.bits);
            let message = CcchMessage::parse(&octets);
            let kind = match &message {
                Ok(m) => Some(
                    m.message_key()
                        .map_or(CcchKind::Null, |(pd, message_type)| CcchKind::Message {
                            pd: pd.wire(),
                            message_type,
                        }),
                ),
                Err(_) => None,
            };
            match kind {
                Some(kind) => *self.summary.ccch_messages.entry(kind).or_default() += 1,
                None => self.summary.ccch_parse_errors += 1,
            }
            emit(Layer2EventKind::Ccch(CcchEvent {
                ptu: p as u8,
                partial_id: partial_ids.map(|ids| ids[p]),
                octets,
                message,
            }));
        }
    }

    fn dcch(&mut self, slot: &DecodedSlot, sn: SlotNumber, frame: &DcchFrame) -> DcchEvent {
        let channel = usize::from(sn.get()) % DCCH_INTERLEAVE;
        let sdb_id = match slot.sdb_fields.map(|f| f.payload) {
            Some(SdbPayload::Dcch(d)) => Some(d.l3_id),
            _ => None,
        };
        let session = sdb_id.or_else(|| {
            self.dcch_last[channel]
                .filter(|&(_, last)| slot.index - last <= DCCH_LOOKBACK_SLOTS)
                .and_then(|(key, _)| key)
        });
        if session.is_some() {
            self.dcch_last[channel] = Some((session, slot.index));
        }
        let s = &mut self.summary;
        let link = self.dcch_sessions.entry(session).or_insert_with(|| {
            s.dcch_sessions += 1;
            DcchLink::new()
        });
        s.dcch_frames += 1;
        match frame.control {
            DcchControl::Idle => s.dcch_idle += 1,
            DcchControl::Echo => s.dcch_echo += 1,
            DcchControl::Establish => s.dcch_establish += 1,
            DcchControl::ReceiveReady { .. } => s.dcch_receive_ready += 1,
            DcchControl::Information { .. } => s.dcch_information += 1,
        }
        let outcome = match link.push(frame) {
            Ok(DcchFrameOutcome::NoPayload) => DcchOutcome::NoPayload,
            Ok(DcchFrameOutcome::Retransmission) => {
                s.dcch_retransmissions += 1;
                DcchOutcome::Retransmission
            }
            Ok(DcchFrameOutcome::Segment) => {
                s.dcch_segments += 1;
                DcchOutcome::Segment
            }
            Ok(DcchFrameOutcome::Message(m)) => {
                s.dcch_messages += 1;
                let header = Header::parse(m.octets).ok();
                if let Some(h) = header {
                    *s.dcch_messages_by_pd.entry(h.pd.wire()).or_default() += 1;
                }
                DcchOutcome::Message {
                    header,
                    octets: m.octets.to_vec(),
                    message: DcchL3Message::parse(m.octets),
                }
            }
            Err(error) => {
                s.dcch_errors += 1;
                DcchOutcome::Error { error }
            }
        };
        DcchEvent {
            session,
            sapi: frame.sapi,
            control: frame.control,
            more: frame.more,
            length: frame.length,
            outcome,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ccch_kinds_serialize_as_json_object_keys() {
        let counts = BTreeMap::from([
            (CcchKind::Null, 3usize),
            (
                CcchKind::Message {
                    pd: 0x6,
                    message_type: 0x3F,
                },
                28,
            ),
        ]);
        assert_eq!(
            serde_json::to_string(&counts).unwrap(),
            r#"{"null":3,"pd$6_type$3F":28}"#
        );
    }
}
