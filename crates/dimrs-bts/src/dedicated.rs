//! Fixed-size TX mirror for assigned DCCHs. Commands and frames stay off shared locks.

use std::sync::Arc;

use crossbeam_queue::ArrayQueue;
use dimrs_coding::SlotNumber;
use dimrs_l2::ccch::UNITS_PER_SLOT;
use dimrs_l2::dcch_frame::SAPI_SIGNALLING;
use dimrs_l2::segment_assembler::{MAX_SEGMENTS, PDU_OCTETS};
use dimrs_l2::{DcchFrame, MessageSegments};

use crate::BtsError;
use crate::control::{Assignment, DEDICATED_INTERLEAVE};

const COMMAND_CAPACITY: usize = 256;
const FRAMES_PER_CHANNEL: usize = 16;
const SAPI_COUNT: usize = 8;
const IDLE_CONTROL: u8 = 0xC0;

#[derive(Clone, Copy, Debug)]
enum AfterFrame {
    KeepChannel,
    RetireChannel,
}

#[derive(Clone, Copy)]
struct QueuedFrame {
    frame: DcchFrame,
    after: AfterFrame,
}

#[derive(Clone, Copy, Debug)]
enum Command {
    Install(Assignment),
    Frame {
        assignment: Assignment,
        frame: DcchFrame,
        after: AfterFrame,
    },
    Release(Assignment),
    Acknowledge {
        assignment: Assignment,
        frame: DcchFrame,
    },
    Tcch {
        assignment: Assignment,
        segments: TcchSegments,
    },
}

#[derive(Clone, Copy, Debug)]
struct TcchSegments {
    units: [[u8; PDU_OCTETS]; MAX_SEGMENTS],
    count: usize,
}

struct TcchChannel {
    assignment: Assignment,
    segments: TcchSegments,
    next: usize,
}

#[derive(Clone)]
pub(crate) struct DedicatedQueue(Arc<ArrayQueue<Command>>);

impl DedicatedQueue {
    fn push(&self, command: Command) -> bool {
        self.0.push(command).is_ok()
    }
    pub fn install(&self, assignment: Assignment) -> bool {
        self.push(Command::Install(assignment))
    }
    pub fn tcch(&self, assignment: Assignment, message: &[u8]) -> Result<bool, BtsError> {
        let encoded = MessageSegments::new(message, 0, 0)?;
        let mut segments = TcchSegments {
            units: [[0; PDU_OCTETS]; MAX_SEGMENTS],
            count: encoded.len(),
        };
        for (unit, segment) in segments.units.iter_mut().zip(encoded) {
            *unit = segment.to_pdu();
        }
        Ok(self.push(Command::Tcch {
            assignment,
            segments,
        }))
    }
    pub fn frame(&self, assignment: Assignment, frame: DcchFrame) -> bool {
        self.push(Command::Frame {
            assignment,
            frame,
            after: AfterFrame::KeepChannel,
        })
    }
    pub fn transfer_frame(&self, assignment: Assignment, frame: DcchFrame) -> bool {
        self.push(Command::Frame {
            assignment,
            frame,
            after: AfterFrame::RetireChannel,
        })
    }
    pub fn acknowledge(&self, assignment: Assignment, frame: DcchFrame) -> bool {
        self.push(Command::Acknowledge { assignment, frame })
    }
    pub fn release(&self, assignment: Assignment) -> bool {
        self.push(Command::Release(assignment))
    }
}

struct Channel {
    assignment: Assignment,
    current: DcchFrame,
    traffic_last: Option<(SlotNumber, DcchFrame)>,
    last_sent_ns: [Option<u8>; SAPI_COUNT],
    echo_sent: [bool; SAPI_COUNT],
    frames: [Option<QueuedFrame>; FRAMES_PER_CHANNEL],
    read: usize,
    count: usize,
}

impl Channel {
    fn new(assignment: Assignment) -> Self {
        let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
        octets[0] = IDLE_CONTROL;
        Self {
            assignment,
            current: DcchFrame::from_octets(SAPI_SIGNALLING, octets),
            traffic_last: None,
            last_sent_ns: [None; SAPI_COUNT],
            echo_sent: [false; SAPI_COUNT],
            frames: [None; FRAMES_PER_CHANNEL],
            read: 0,
            count: 0,
        }
    }
    fn matches(&self, assignment: Assignment) -> bool {
        self.assignment.assigned_at_slot == assignment.assigned_at_slot
            && self.assignment.random_reference == assignment.random_reference
            && self.assignment.channel == assignment.channel
            && self.assignment.channel_type == assignment.channel_type
    }
    fn push(&mut self, frame: DcchFrame, after: AfterFrame) -> bool {
        if self.count == FRAMES_PER_CHANNEL {
            return false;
        }
        self.frames[(self.read + self.count) % FRAMES_PER_CHANNEL] =
            Some(QueuedFrame { frame, after });
        self.count += 1;
        true
    }
    fn acknowledge(&mut self, acknowledged: DcchFrame) {
        let sapi = usize::from(acknowledged.sapi);
        let dimrs_l2::DcchControl::Information { ns, .. } = acknowledged.control else {
            return;
        };
        let matches_information = |frame: DcchFrame| {
            frame.sapi == acknowledged.sapi
                && matches!(frame.control, dimrs_l2::DcchControl::Information { ns: sent, .. } if sent == ns)
        };
        let matches_echo = |frame: DcchFrame| {
            frame.sapi == acknowledged.sapi && frame.control == dimrs_l2::DcchControl::Echo
        };
        let Some(last_sent_ns) = self.last_sent_ns.get(sapi) else {
            return;
        };
        // A stale acknowledgment must not suppress the first transmission of a message.
        let mut information_kept = *last_sent_ns == Some(ns);
        let mut echo_kept = self.echo_sent[sapi];
        let mut kept = 0;
        for offset in 0..self.count {
            let queued = self.frames[(self.read + offset) % FRAMES_PER_CHANNEL]
                .take()
                .expect("queued frame exists");
            let discard = if matches_information(queued.frame) {
                std::mem::replace(&mut information_kept, true)
            } else if matches_echo(queued.frame) {
                std::mem::replace(&mut echo_kept, true)
            } else {
                false
            };
            if !discard {
                self.frames[(self.read + kept) % FRAMES_PER_CHANNEL] = Some(queued);
                kept += 1;
            }
        }
        self.count = kept;
        if matches_information(self.current) || matches_echo(self.current) {
            let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
            octets[0] = IDLE_CONTROL;
            self.current = DcchFrame::from_octets(acknowledged.sapi, octets);
        }
    }
    fn next(&mut self) -> QueuedFrame {
        let mut after = AfterFrame::KeepChannel;
        if self.count != 0 {
            let queued = self.frames[self.read]
                .take()
                .expect("nonempty frame queue contains a frame");
            self.current = queued.frame;
            after = queued.after;
            self.read = (self.read + 1) % FRAMES_PER_CHANNEL;
            self.count -= 1;
        }
        match self.current.control {
            dimrs_l2::DcchControl::Information { ns, .. } => {
                if let Some(sent) = self.last_sent_ns.get_mut(usize::from(self.current.sapi)) {
                    *sent = Some(ns);
                }
            }
            dimrs_l2::DcchControl::Echo => {
                if let Some(sent) = self.echo_sent.get_mut(usize::from(self.current.sapi)) {
                    *sent = true;
                }
            }
            _ => {}
        }
        QueuedFrame {
            frame: self.current,
            after,
        }
    }
}

pub(crate) struct DedicatedTx {
    queue: DedicatedQueue,
    channels: [Option<Channel>; DEDICATED_INTERLEAVE as usize],
    tcch: [Option<TcchChannel>; DEDICATED_INTERLEAVE as usize],
}

impl DedicatedTx {
    pub fn new() -> Self {
        Self {
            queue: DedicatedQueue(Arc::new(ArrayQueue::new(COMMAND_CAPACITY))),
            channels: std::array::from_fn(|_| None),
            tcch: std::array::from_fn(|_| None),
        }
    }
    pub fn queue(&self) -> DedicatedQueue {
        self.queue.clone()
    }
    pub fn next_tcch(
        &mut self,
        sn: SlotNumber,
        elapsed: u64,
    ) -> Option<(Assignment, [[u8; PDU_OCTETS]; UNITS_PER_SLOT])> {
        for channel in &mut self.tcch {
            if channel
                .as_ref()
                .is_some_and(|current| elapsed >= current.assignment.expires_at_slot)
            {
                *channel = None;
            }
        }
        let channel = self
            .tcch
            .iter_mut()
            .flatten()
            .find(|current| current.assignment.channel.channel.contains(sn))?;
        let units = std::array::from_fn(|_| {
            let unit = channel.segments.units[channel.next];
            channel.next = (channel.next + 1) % channel.segments.count;
            unit
        });
        Some((channel.assignment, units))
    }
    pub fn next(
        &mut self,
        sn: SlotNumber,
        elapsed: u64,
    ) -> Result<Option<(Assignment, DcchFrame)>, BtsError> {
        while let Some(command) = self.queue.0.pop() {
            let assignment = match command {
                Command::Install(a)
                | Command::Release(a)
                | Command::Acknowledge { assignment: a, .. }
                | Command::Frame { assignment: a, .. }
                | Command::Tcch { assignment: a, .. } => a,
            };
            let index = usize::from(assignment.channel.channel.offset);
            let Some(channel) = self.channels.get_mut(index) else {
                continue;
            };
            match command {
                Command::Install(a) => *channel = Some(Channel::new(a)),
                Command::Tcch {
                    assignment,
                    segments,
                } => {
                    self.tcch[index] = Some(TcchChannel {
                        assignment,
                        segments,
                        next: 0,
                    });
                }
                Command::Release(a) => {
                    if self.tcch[index]
                        .as_ref()
                        .is_some_and(|current| current.assignment == a)
                    {
                        self.tcch[index] = None;
                    }
                    if channel.as_ref().is_some_and(|c| c.matches(a)) {
                        *channel = None;
                    }
                }
                Command::Acknowledge { assignment, frame } => {
                    if let Some(channel) = channel.as_mut().filter(|c| c.matches(assignment)) {
                        channel.acknowledge(frame);
                    }
                }
                Command::Frame {
                    assignment,
                    frame,
                    after,
                } => {
                    // A full ring drops the frame. L2 retransmission recovers it, and the
                    // transmit loop must not stop for one channel's backlog.
                    if let Some(channel) = channel.as_mut().filter(|c| c.matches(assignment))
                        && !channel.push(frame, after)
                    {
                        log::warn!(
                            "Dedicated channel frame dropped: channel={} queue full",
                            assignment.channel.channel_identifier
                        );
                    }
                }
            }
        }
        for channel in &mut self.channels {
            if channel
                .as_ref()
                .is_some_and(|c| elapsed >= c.assignment.expires_at_slot)
            {
                *channel = None;
            }
        }
        let Some(index) = self.channels.iter().position(|channel| {
            channel
                .as_ref()
                .is_some_and(|channel| channel.assignment.channel.channel.contains(sn))
        }) else {
            return Ok(None);
        };
        let channel = self.channels[index]
            .as_mut()
            .expect("selected channel exists");
        let assignment = channel.assignment;
        if assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser
            && let Some((last, frame)) = channel.traffic_last.take()
            && last == sn
        {
            return Ok(Some((assignment, frame)));
        }
        let queued = channel.next();
        if assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser {
            if assignment.channel.channel.interleave == crate::VoiceCodec::Vselp8000.interleave() {
                channel.traffic_last = Some((
                    sn.wrapping_add(crate::traffic::VSELP_8000_INTERLEAVE_SLOTS),
                    queued.frame,
                ));
            }
            if matches!(
                queued.frame.control,
                dimrs_l2::DcchControl::ReceiveReady { .. }
            ) {
                let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
                octets[0] = IDLE_CONTROL;
                channel.current = DcchFrame::from_octets(queued.frame.sapi, octets);
            }
        }
        // STD-32 §4.3.8 requires only TCCH SDBs on the target after the mobile transfers.
        if matches!(queued.after, AfterFrame::RetireChannel) {
            self.channels[index] = None;
        }
        Ok(Some((assignment, queued.frame)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BtsConfig, control::ControlPlane};
    use std::path::Path;

    fn assignment() -> Assignment {
        let config = BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        ControlPlane::new(&config)
            .unwrap()
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 1,
                },
                SlotNumber::new(0).unwrap(),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap()
    }
    #[test]
    fn transfer_command_is_emitted_once_before_the_old_signaling_channel_retires() {
        let mut tx = DedicatedTx::new();
        let source = assignment();
        let queue = tx.queue();
        assert!(queue.install(source));
        let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
        octets[0] = 0x10;
        let command = DcchFrame::from_octets(SAPI_SIGNALLING, octets);
        assert!(queue.transfer_frame(source, command));
        let sn = SlotNumber::new(u32::from(source.channel.channel.offset)).unwrap();
        assert_eq!(tx.next(sn, 1).unwrap(), Some((source, command)));
        assert!(tx.next(sn, 2).unwrap().is_none());
    }

    #[test]
    fn traffic_receive_ready_finishes_its_pair_and_yields_to_speech() {
        const RECEIVE_READY: u8 = 0x81;
        const TCH_IDENTIFIER: u8 = 0x19;
        let mut owner = assignment();
        owner.channel = crate::control::DedicatedChannel {
            channel: dimrs_l2::Channel {
                interleave: 3,
                offset: 1,
            },
            channel_identifier: TCH_IDENTIFIER,
        };
        owner.channel_type = dimrs_l3::ie::ChannelType::TchSingleUser;
        let mut tx = DedicatedTx::new();
        let queue = tx.queue();
        assert!(queue.install(owner));
        let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
        octets[0] = RECEIVE_READY;
        let ready = DcchFrame::from_octets(SAPI_SIGNALLING, octets);
        assert!(queue.frame(owner, ready));
        let first = SlotNumber::new(u32::from(owner.channel.channel.offset)).unwrap();
        let mut traffic = crate::traffic::TrafficTx::new();
        for (index, expected) in [
            dimrs_coding::maps::StealCode::StolenMoreFollow,
            dimrs_coding::maps::StealCode::StolenLast,
            dimrs_coding::maps::StealCode::NoSteal,
            dimrs_coding::maps::StealCode::NoSteal,
        ]
        .into_iter()
        .enumerate()
        {
            let sn = first.wrapping_add(index as u16 * crate::traffic::VSELP_8000_INTERLEAVE_SLOTS);
            let (_, frame) = tx.next(sn, index as u64).unwrap().unwrap();
            assert_eq!(traffic.next(owner, sn, frame).steal_code, expected);
        }
    }

    #[test]
    fn frames_are_ordered_repeated_and_never_cross_reassigned_channels() {
        let mut tx = DedicatedTx::new();
        let queue = tx.queue();
        let first = assignment();
        let slot = SlotNumber::new(u32::from(first.channel.channel.offset)).unwrap();
        assert!(queue.install(first));
        for control in [0xC4, 0x00, 0x10] {
            let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
            octets[0] = control;
            assert!(queue.frame(first, DcchFrame::from_octets(0, octets)));
        }
        for control in [0xC4, 0x00, 0x10, 0x10] {
            assert_eq!(
                tx.next(slot, 1).unwrap().unwrap().1.control_octet(),
                control
            );
        }
        assert!(tx.next(slot.wrapping_add(1), 2).unwrap().is_none());
        let mut second = first;
        second.assigned_at_slot = 20;
        second.random_reference = 2;
        assert!(queue.install(second));
        assert!(queue.release(first));
        assert_eq!(tx.next(slot, 21).unwrap().unwrap().0, second);
        assert!(tx.next(slot, second.expires_at_slot).unwrap().is_none());
    }
    #[test]
    fn acknowledgement_removes_sent_copies_across_ring_wrap_and_preserves_other_sapis() {
        let mut tx = DedicatedTx::new();
        let queue = tx.queue();
        let assignment = assignment();
        assert!(queue.install(assignment));
        let slot = SlotNumber::new(u32::from(assignment.channel.channel.offset)).unwrap();
        let make = |sapi, control| {
            let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
            octets[0] = control;
            DcchFrame::from_octets(sapi, octets)
        };
        for _ in 0..FRAMES_PER_CHANNEL - 2 {
            assert!(queue.frame(assignment, make(0, 0x80)));
            tx.next(slot, 1).unwrap();
        }
        let echo = make(0, 0xC4);
        let setup = make(0, 0);
        for frame in [echo, setup] {
            assert!(queue.frame(assignment, frame));
            assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, frame);
        }
        for frame in [echo, setup, make(0, 1), make(3, 0), make(0, 0x10)] {
            assert!(queue.frame(assignment, frame));
        }
        assert!(queue.acknowledge(assignment, setup));
        assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, make(3, 0));
        assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, make(0, 0x10));
        assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, make(0, 0x10));
    }

    #[test]
    fn acknowledgement_cannot_remove_a_frame_that_has_never_been_transmitted() {
        let mut tx = DedicatedTx::new();
        let queue = tx.queue();
        let assignment = assignment();
        assert!(queue.install(assignment));
        let slot = SlotNumber::new(u32::from(assignment.channel.channel.offset)).unwrap();
        let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
        octets[0] = 0xC4;
        let echo = DcchFrame::from_octets(0, octets);
        octets[0] = 0;
        let setup = DcchFrame::from_octets(0, octets);
        for frame in [echo, setup, echo, setup] {
            assert!(queue.frame(assignment, frame));
        }
        assert!(queue.acknowledge(assignment, setup));
        assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, echo);
        assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, setup);
        assert!(queue.acknowledge(assignment, setup));
        assert_eq!(
            tx.next(slot, 1).unwrap().unwrap().1.control,
            dimrs_l2::DcchControl::Idle
        );
        let mut replacement = assignment;
        replacement.random_reference += 1;
        assert!(queue.install(replacement));
        assert!(queue.frame(replacement, echo));
        assert!(queue.frame(replacement, setup));
        assert!(queue.acknowledge(assignment, setup));
        assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, echo);
        assert_eq!(tx.next(slot, 1).unwrap().unwrap().1, setup);
    }
}
