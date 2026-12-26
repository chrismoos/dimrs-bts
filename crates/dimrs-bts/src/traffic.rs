use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use crossbeam_queue::ArrayQueue;

use dimrs_coding::acch::{Acch1, AcchMessage, DispatchAcchAssembler, InterconnectAcchAssembler};
use dimrs_coding::maps::{NTU_RS, STEAL_CODE_NTU_INDEX, StealCode};
use dimrs_coding::{Bits, SlotNumber};
use dimrs_l2::DcchFrame;
use dimrs_rx::BasicSlotBurst;

use crate::BtsError;
use crate::control::Assignment;

pub(crate) const VSELP_8000_INTERLEAVE_SLOTS: u16 = crate::VoiceCodec::VSELP_8000_INTERLEAVE as u16;
pub(crate) const CONTROL_PAYLOAD_OCTETS: usize = 4;
const CONTROL_HEADER_OCTETS: usize = 2;
const CONTROL_OCTETS: usize = CONTROL_PAYLOAD_OCTETS + CONTROL_HEADER_OCTETS;
const CONTROL_BITS: usize = 51;
const SAPI_BITS: usize = dimrs_coding::dcch::DCCH_SAPI_BITS;
const FIRST_CONTROL_RS: usize = 2;
const PAIR_SLOTS: usize = 2;
const CHANNEL_IDENTIFIERS: usize = u8::MAX as usize + 1;
const MIN_STEAL_AMPLITUDE: f32 = 0.5;
const SINGLE_USER_STEAL_RS: [usize; 4] = [6, 7, 8, 9];

pub(crate) struct TrafficRx {
    pub assignment: Assignment,
    assembler: SignalingAssembler,
    last_speech: Option<SlotNumber>,
    last_heard: Option<u64>,
}

enum SignalingAssembler {
    Vselp8000(InterconnectAcchAssembler),
    Vselp4200(DispatchAcchAssembler),
}

impl SignalingAssembler {
    fn reset(&mut self) {
        match self {
            Self::Vselp8000(value) => value.reset(),
            Self::Vselp4200(value) => value.reset(),
        }
    }

    fn push(
        &mut self,
        ntu: &[f32; NTU_RS],
        variance: &[f32; NTU_RS],
        sn: SlotNumber,
        code: StealCode,
    ) -> Option<Result<AcchMessage, dimrs_coding::CodingError>> {
        match self {
            Self::Vselp8000(value) => value.push(ntu, variance, sn, code),
            Self::Vselp4200(value) => value.push(ntu, variance, sn, code),
        }
    }
}

impl TrafficRx {
    pub fn new(assignment: Assignment) -> Self {
        Self {
            assignment,
            assembler: if assignment.channel.channel.interleave
                == crate::VoiceCodec::Vselp4200.interleave()
            {
                SignalingAssembler::Vselp4200(DispatchAcchAssembler::new(
                    std::num::NonZeroU16::new(u16::from(assignment.channel.channel.interleave))
                        .expect("voice interleave is nonzero"),
                ))
            } else {
                SignalingAssembler::Vselp8000(InterconnectAcchAssembler::new())
            },
            last_speech: None,
            last_heard: None,
        }
    }

    /// Records a burst from the handset when every steal-code symbol is decisive, so noise on an
    /// abandoned channel cannot keep it alive.
    pub fn hear(&mut self, burst: &BasicSlotBurst, now: u64) {
        if burst
            .steal_code
            .iter()
            .all(|level| level.is_finite() && level.abs() > MIN_STEAL_AMPLITUDE)
        {
            self.last_heard = Some(now);
        }
    }

    /// Whether the handset has been silent for `timeout` slots. Supervision starts at the first call.
    pub fn link_lost(&mut self, now: u64, timeout: u64) -> bool {
        now.saturating_sub(*self.last_heard.get_or_insert(now)) >= timeout
    }

    pub fn interrupted(&mut self, slots: u64) {
        self.assembler.reset();
        if let Some(heard) = &mut self.last_heard {
            *heard = heard.saturating_add(slots);
        }
    }

    pub fn has_speech(&self) -> bool {
        self.last_speech.is_some()
    }

    pub fn speech(
        &mut self,
        burst: &BasicSlotBurst,
        sn: SlotNumber,
    ) -> Option<crate::voice::SpeechUnit> {
        if self.last_speech == Some(sn)
            || !burst
                .steal_code
                .iter()
                .all(|level| level.is_finite() && *level < -MIN_STEAL_AMPLITUDE)
        {
            return None;
        }
        let symbols = std::array::from_fn(|index| burst.ntu_rs[FIRST_CONTROL_RS + index]);
        let variance = std::array::from_fn(|index| burst.ntu_var[FIRST_CONTROL_RS + index]);
        let rate = crate::VoiceCodec::from_interleave(self.assignment.channel.channel.interleave)?;
        let unit = crate::voice::SpeechUnit::decode(rate, &symbols, &variance).ok()?;
        self.last_speech = Some(sn);
        Some(unit)
    }

    pub fn push(
        &mut self,
        burst: &BasicSlotBurst,
        sn: SlotNumber,
    ) -> Result<Option<DcchFrame>, BtsError> {
        let code = StealCode::nearest(&burst.steal_code);
        if !burst
            .steal_code
            .iter()
            .zip(code.levels())
            .all(|(&value, level)| {
                value.is_finite()
                    && value.abs() > MIN_STEAL_AMPLITUDE
                    && value.is_sign_positive() == level.is_positive()
            })
        {
            self.assembler.reset();
            return Ok(None);
        }
        let Some(message) = self.assembler.push(&burst.ntu_rs, &burst.ntu_var, sn, code) else {
            return Ok(None);
        };
        let message = message?;
        let bits = message.bits();
        let sapi = bits[..SAPI_BITS].iter().fold(0, |n, bit| (n << 1) | bit);
        let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
        for (byte, bits) in octets
            .iter_mut()
            .zip(bits[SAPI_BITS..].as_chunks::<{ u8::BITS as usize }>().0)
        {
            *byte = bits.iter().fold(0, |n, bit| (n << 1) | bit);
        }
        let frame = DcchFrame::from_octets(sapi, octets);
        let capacity = (bits.len() - SAPI_BITS) / u8::BITS as usize - CONTROL_HEADER_OCTETS;
        if usize::from(frame.length) > capacity.min(octets.len() - CONTROL_HEADER_OCTETS) {
            self.assembler.reset();
            return Ok(None);
        }
        Ok(Some(frame))
    }
}

const SPEECH_QUEUE_UNITS: usize = 4;
#[cfg(test)]
const SPEECH_MAX_AGE_SLOTS: u64 = 12;

struct QueuedSpeech {
    assignment: Assignment,
    expires_at_slot: u64,
    ntu: [i8; NTU_RS],
}

#[derive(Clone)]
pub(crate) struct SpeechQueue {
    channels: Arc<Vec<ArrayQueue<QueuedSpeech>>>,
    queued: Arc<AtomicU64>,
    forwarded: Arc<AtomicU64>,
}

impl SpeechQueue {
    fn new() -> Self {
        Self {
            channels: Arc::new(
                (0..CHANNEL_IDENTIFIERS)
                    .map(|_| ArrayQueue::new(SPEECH_QUEUE_UNITS))
                    .collect(),
            ),
            queued: Arc::new(AtomicU64::new(0)),
            forwarded: Arc::new(AtomicU64::new(0)),
        }
    }

    #[cfg(test)]
    pub fn push(
        &self,
        assignment: Assignment,
        now: u64,
        frames: &[dimrs_coding::speech::PrioritizedSpeechFrame;
             dimrs_coding::speech::FRAMES_PER_UNIT],
    ) {
        self.push_ntu(assignment, now, speech_ntu(frames));
    }

    pub fn push_unit(&self, assignment: Assignment, now: u64, unit: &crate::voice::SpeechUnit) {
        if unit.codec().interleave() == assignment.channel.channel.interleave {
            self.push_ntu(assignment, now, unit.ntu());
        }
    }

    pub fn push_ntu(&self, assignment: Assignment, now: u64, ntu: [i8; NTU_RS]) {
        let mut item = QueuedSpeech {
            assignment,
            expires_at_slot: now.saturating_add(
                u64::from(assignment.channel.channel.interleave) * SPEECH_QUEUE_UNITS as u64,
            ),
            ntu,
        };
        let queue = &self.channels[usize::from(assignment.channel.channel_identifier)];
        loop {
            match queue.push(item) {
                Ok(()) => {
                    self.queued.fetch_add(1, Ordering::Relaxed);
                    break;
                }
                Err(returned) => {
                    item = returned;
                    queue.pop();
                }
            }
        }
    }

    pub fn buffered(&self, assignment: Assignment) -> usize {
        self.channels[usize::from(assignment.channel.channel_identifier)].len()
    }

    pub fn counts(&self) -> (u64, u64) {
        (
            self.queued.load(Ordering::Relaxed),
            self.forwarded.load(Ordering::Relaxed),
        )
    }

    fn pop(&self, assignment: Assignment, now: u64) -> Option<[i8; NTU_RS]> {
        let queue = &self.channels[usize::from(assignment.channel.channel_identifier)];
        while let Some(item) = queue.pop() {
            if item.assignment == assignment && now < item.expires_at_slot {
                self.forwarded.fetch_add(1, Ordering::Relaxed);
                return Some(item.ntu);
            }
        }
        None
    }
}

pub(crate) fn speech_ntu(
    frames: &[dimrs_coding::speech::PrioritizedSpeechFrame; dimrs_coding::speech::FRAMES_PER_UNIT],
) -> [i8; NTU_RS] {
    let speech = dimrs_coding::speech::encode(frames);
    let mut ntu = [-3; NTU_RS];
    for (at, level) in (0..NTU_RS)
        .filter(|at| !STEAL_CODE_NTU_INDEX.contains(at))
        .zip(speech)
    {
        ntu[at] = level;
    }
    ntu
}

pub(crate) struct TrafficSlot {
    pub ntu: [i8; NTU_RS],
    pub steal_code: StealCode,
}

#[derive(Clone, Copy)]
struct PendingControl {
    assignment: Assignment,
    last: SlotNumber,
    ntu: [i8; NTU_RS],
}

pub(crate) struct TrafficTx {
    speech: SpeechQueue,
    idle: [i8; NTU_RS],
    idle_dispatch: [i8; NTU_RS],
    pending: Box<[Option<PendingControl>; CHANNEL_IDENTIFIERS]>,
}

impl TrafficTx {
    pub fn new() -> Self {
        let idle = {
            let frames = [dimrs_coding::speech::PrioritizedSpeechFrame::idle();
                dimrs_coding::speech::FRAMES_PER_UNIT];
            speech_ntu(&frames)
        };
        Self {
            speech: SpeechQueue::new(),
            pending: Box::new([None; CHANNEL_IDENTIFIERS]),
            idle,
            idle_dispatch: crate::voice::SpeechUnit::Vselp4200(
                [dimrs_vocoder::dispatch::Parameters::silence()
                    .to_frame()
                    .expect("silence parameters fit");
                    dimrs_coding::speech_dispatch::FRAMES_PER_UNIT],
            )
            .ntu(),
        }
    }

    pub fn idle(&self, interleave: u8) -> [i8; NTU_RS] {
        if interleave == crate::VoiceCodec::Vselp4200.interleave() {
            self.idle_dispatch
        } else {
            self.idle
        }
    }

    pub fn speech_queue(&self) -> SpeechQueue {
        self.speech.clone()
    }

    pub fn forwarded(&self, assignment: Assignment, now: u64) -> Option<TrafficSlot> {
        self.speech.pop(assignment, now).map(|ntu| TrafficSlot {
            ntu,
            steal_code: StealCode::NoSteal,
        })
    }

    pub fn is_last(&self, assignment: Assignment, sn: SlotNumber) -> bool {
        self.pending[usize::from(assignment.channel.channel_identifier)]
            .as_ref()
            .is_some_and(|pending| pending.assignment == assignment && pending.last == sn)
    }

    pub fn next(
        &mut self,
        assignment: Assignment,
        sn: SlotNumber,
        frame: DcchFrame,
    ) -> TrafficSlot {
        if let Some(pending) =
            self.pending[usize::from(assignment.channel.channel_identifier)].take()
            && pending.assignment == assignment
            && pending.last == sn
        {
            return TrafficSlot {
                ntu: pending.ntu,
                steal_code: StealCode::StolenLast,
            };
        }
        let mut ntus = [[0; NTU_RS]; PAIR_SLOTS];
        for ntu in &mut ntus {
            for at in STEAL_CODE_NTU_INDEX.into_iter().chain(SINGLE_USER_STEAL_RS) {
                ntu[at] = -3;
            }
        }
        if frame.control == dimrs_l2::DcchControl::Idle {
            return TrafficSlot {
                ntu: self.idle(assignment.channel.channel.interleave),
                steal_code: StealCode::NoSteal,
            };
        }
        let mut pdu = Bits::<CONTROL_BITS>::zeros();
        pdu.set_uint(0, SAPI_BITS, u64::from(frame.sapi));
        for (i, byte) in frame.octets()[..CONTROL_OCTETS].iter().enumerate() {
            pdu.set_uint(
                SAPI_BITS + i * u8::BITS as usize,
                u8::BITS as usize,
                u64::from(*byte),
            );
        }
        if assignment.channel.channel.interleave == crate::VoiceCodec::Vselp4200.interleave() {
            let coded = Acch1::encode(&pdu, sn);
            ntus[0][FIRST_CONTROL_RS..FIRST_CONTROL_RS + dimrs_coding::acch::STOLEN_RS]
                .copy_from_slice(&coded[0]);
            for (at, level) in STEAL_CODE_NTU_INDEX
                .into_iter()
                .zip(StealCode::StolenLast.levels())
            {
                ntus[0][at] = level;
            }
            return TrafficSlot {
                ntu: ntus[0],
                steal_code: StealCode::StolenLast,
            };
        }
        let last = sn.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS);
        for (i, level) in Acch1::encode(&pdu, last)[0].into_iter().enumerate() {
            ntus[i % PAIR_SLOTS][FIRST_CONTROL_RS + i / PAIR_SLOTS] = level;
        }
        for (ntu, code) in ntus
            .iter_mut()
            .zip([StealCode::StolenMoreFollow, StealCode::StolenLast])
        {
            for (at, level) in STEAL_CODE_NTU_INDEX.into_iter().zip(code.levels()) {
                ntu[at] = level;
            }
        }
        self.pending[usize::from(assignment.channel.channel_identifier)] = Some(PendingControl {
            assignment,
            last,
            ntu: ntus[1],
        });
        TrafficSlot {
            ntu: ntus[0],
            steal_code: StealCode::StolenMoreFollow,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BtsConfig;
    use crate::control::ControlPlane;
    use dimrs_coding::ColorCode;
    use dimrs_rx::{BasicSlotConfig, BasicSlotReceiver};

    fn idle_frame() -> DcchFrame {
        let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
        const IDLE_CONTROL: u8 = 0xC0;
        bytes[0] = IDLE_CONTROL;
        DcchFrame::from_octets(0, bytes)
    }

    #[test]
    fn idle_preserves_downlink_flags_and_recovers_speech_across_a_waveform() {
        use dimrs_coding::speech::{FRAMES_PER_UNIT, PrioritizedSpeechFrame};
        let mut tx = TrafficTx::new();
        let sn = SlotNumber::new(1).unwrap();
        let transmitted = tx.next(target(), sn, idle_frame());
        assert_eq!(transmitted.steal_code, StealCode::NoSteal);
        assert_eq!(STEAL_CODE_NTU_INDEX.map(|at| transmitted.ntu[at]), [-3; 4]);
        let slot = dimrs_tx::SlotAssembler::new().assemble(&dimrs_tx::SlotRealSymbols {
            color_code: ColorCode::new(4).unwrap(),
            sdb_type: dimrs_l2::SdbType::TchSingleUser,
            steal_code: transmitted.steal_code,
            situ: [0; dimrs_coding::maps::SITU_RS],
            ntu: transmitted.ntu,
        });
        assert_eq!(
            dimrs_coding::maps::real_symbols(&slot, &dimrs_coding::maps::NTU_CELLS),
            transmitted.ntu.map(f32::from)
        );
        const STEAL_COPY_POSITION: usize = 49;
        for subcarrier in [1, 2] {
            let copied = slot[subcarrier][STEAL_COPY_POSITION];
            assert_eq!((copied.re, copied.im), (-3.0, -3.0));
        }

        assert!(
            transmitted
                .ntu
                .iter()
                .all(|level| matches!(level, -3 | -1 | 1 | 3))
        );
        let receiver = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let samples = receiver.modulate(&transmitted.ntu, ColorCode::new(4).unwrap());
        let burst = receiver
            .read_at(
                &samples,
                receiver.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap();
        assert_eq!(
            TrafficRx::new(target()).speech(&burst, sn).unwrap(),
            crate::voice::SpeechUnit::from([PrioritizedSpeechFrame::idle(); FRAMES_PER_UNIT])
        );
        let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
        bytes[..4].copy_from_slice(&[0, 2, 0x83, 0x41]);
        let first = tx.next(
            target(),
            sn.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS),
            DcchFrame::from_octets(0, bytes),
        );
        let last = tx.next(
            target(),
            sn.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS * 2),
            idle_frame(),
        );
        assert_eq!(first.steal_code, StealCode::StolenMoreFollow);
        assert_eq!(last.steal_code, StealCode::StolenLast);
        assert_eq!(
            tx.next(
                target(),
                sn.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS * 3),
                idle_frame()
            )
            .ntu,
            transmitted.ntu
        );
    }

    fn target() -> Assignment {
        let config = BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut control = ControlPlane::new(&config).unwrap();
        let source = control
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
            .unwrap();
        control
            .reserve_transfer(source, 0x19, dimrs_l3::ie::ChannelType::TchSingleUser, 1)
            .unwrap()
            .target
    }

    #[test]
    fn six_to_one_control_fits_one_slot_and_idle_decodes_as_silence() {
        let mut assignment = target();
        assignment.channel.channel_identifier = 0x29;
        assignment.channel.channel = dimrs_l2::ChannelIdTable::UsIden.decode(0x29).unwrap();
        let mut tx = TrafficTx::new();
        let sn = SlotNumber::new(1).unwrap();
        let idle = tx.next(assignment, sn, idle_frame());
        let symbols = std::array::from_fn(|i| f32::from(idle.ntu[i + FIRST_CONTROL_RS]));
        let sections = dimrs_coding::speech_dispatch::decode(
            &symbols,
            &[1.0; dimrs_coding::speech_dispatch::UNIT_REAL_SYMBOLS],
        )
        .sections;
        for frame in sections.frames() {
            assert_eq!(
                dimrs_vocoder::dispatch::Parameters::from_frame(&frame).r0,
                0
            );
        }
        let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
        bytes[..4].copy_from_slice(&[0, 2, 0x83, 0x41]);
        let transmitted = tx.next(assignment, sn, DcchFrame::from_octets(0, bytes));
        assert_eq!(transmitted.steal_code, StealCode::StolenLast);
        assert!(!tx.is_last(assignment, sn.wrapping_add(6)));
        let receiver = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let samples = receiver.modulate(&transmitted.ntu, ColorCode::new(4).unwrap());
        let burst = receiver
            .read_at(
                &samples,
                receiver.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap();
        let decoded = TrafficRx::new(assignment)
            .push(&burst, sn)
            .unwrap()
            .unwrap();
        assert_eq!(decoded.octets()[..4], bytes[..4]);
    }

    #[test]
    fn speech_relay_bounds_backlog_and_rejects_expired_and_reused_channels() {
        let tx = TrafficTx::new();
        let queue = tx.speech_queue();
        let owner = target();
        let frames = [dimrs_coding::speech::PrioritizedSpeechFrame::idle();
            dimrs_coding::speech::FRAMES_PER_UNIT];
        for _ in 0..SPEECH_QUEUE_UNITS + 2 {
            queue.push(owner, 10, &frames);
        }
        for _ in 0..SPEECH_QUEUE_UNITS {
            assert!(tx.forwarded(owner, 11).is_some());
        }
        assert!(tx.forwarded(owner, 11).is_none());
        queue.push(owner, 10, &frames);
        assert!(tx.forwarded(owner, 10 + SPEECH_MAX_AGE_SLOTS).is_none());
        queue.push(owner, 20, &frames);
        let mut reused = owner;
        reused.random_reference += 1;
        assert!(tx.forwarded(reused, 21).is_none());
        queue.push(reused, 21, &frames);
        let slot = tx.forwarded(reused, 22).unwrap();
        let positions: Vec<_> = (0..NTU_RS)
            .filter(|at| !STEAL_CODE_NTU_INDEX.contains(at))
            .collect();
        let rs = std::array::from_fn(|index| f32::from(slot.ntu[positions[index]]));
        assert_eq!(
            dimrs_coding::speech::decode(&rs, &[1.0; dimrs_coding::speech::UNIT_REAL_SYMBOLS])
                .unwrap()
                .frames,
            frames
        );
        assert_eq!(
            queue.counts(),
            (
                (SPEECH_QUEUE_UNITS + 5) as u64,
                (SPEECH_QUEUE_UNITS + 1) as u64
            )
        );
    }

    #[test]
    fn a_call_channel_is_lost_only_after_the_handset_falls_silent() {
        const TIMEOUT: u64 = 100;
        let mut ntu = [-3; NTU_RS];
        ntu[0] = 3;
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let iq = reader.modulate(&ntu, ColorCode::new(4).unwrap());
        let mut burst = reader
            .read_at(
                &iq,
                reader.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(SlotNumber::new(1).unwrap()),
            )
            .unwrap()
            .unwrap();
        let mut rx = TrafficRx::new(target());
        assert!(!rx.link_lost(10, TIMEOUT));
        rx.hear(&burst, 90);
        assert!(!rx.link_lost(10 + TIMEOUT, TIMEOUT));
        burst.steal_code = [0.0; 4];
        rx.hear(&burst, 150);
        assert!(!rx.link_lost(90 + TIMEOUT - 1, TIMEOUT));
        assert!(rx.link_lost(90 + TIMEOUT, TIMEOUT));
        const BLIND_SLOTS: u64 = 1000;
        rx.interrupted(BLIND_SLOTS);
        assert!(!rx.link_lost(90 + BLIND_SLOTS + TIMEOUT - 1, TIMEOUT));
        assert!(rx.link_lost(90 + BLIND_SLOTS + TIMEOUT, TIMEOUT));
    }

    #[test]
    fn received_speech_crosses_a_waveform_and_is_forwarded_only_once() {
        let owner = target();
        let frames = [dimrs_coding::speech::PrioritizedSpeechFrame::idle();
            dimrs_coding::speech::FRAMES_PER_UNIT];
        let encoded = dimrs_coding::speech::encode(&frames);
        let mut ntu = [-3; NTU_RS];
        ntu[FIRST_CONTROL_RS..FIRST_CONTROL_RS + encoded.len()].copy_from_slice(&encoded);
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let iq = reader.modulate(&ntu, ColorCode::new(4).unwrap());
        let sn = SlotNumber::new(1).unwrap();
        let mut burst = reader
            .read_at(
                &iq,
                reader.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap();
        let mut rx = TrafficRx::new(owner);
        assert_eq!(rx.speech(&burst, sn).unwrap(), frames.into());
        assert!(rx.speech(&burst, sn).is_none());
        burst.steal_code = StealCode::StolenLast.levels().map(f32::from);
        assert!(
            rx.speech(&burst, sn.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS))
                .is_none()
        );
    }

    #[test]
    fn six_to_one_uplink_waveform_recovers_native_frames_once() {
        let mut owner = target();
        owner.channel.channel_identifier = 0x29;
        owner.channel.channel = dimrs_l2::ChannelIdTable::UsIden.decode(0x29).unwrap();
        let rate = crate::VoiceCodec::Vselp4200;
        let pcm: Vec<_> = (0..rate.samples())
            .map(|index| (index as f32 * 0.1).sin() * 0.2)
            .collect();
        let unit = crate::voice::Encoder::new(rate).encode(&pcm).unwrap();
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let iq = reader.modulate(&unit.ntu(), ColorCode::new(4).unwrap());
        let sn = SlotNumber::new(1).unwrap();
        let burst = reader
            .read_at(
                &iq,
                reader.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap();
        let mut rx = TrafficRx::new(owner);
        assert_eq!(rx.speech(&burst, sn), Some(unit));
        assert!(rx.speech(&burst, sn).is_none());
    }

    #[test]
    fn two_interleaved_call_legs_preserve_their_own_acch_pairs() {
        let first_owner = target();
        let mut second_owner = first_owner;
        second_owner.channel.channel_identifier = 0x1A;
        second_owner.channel.channel.offset = 2;
        second_owner.random_reference += 1;
        let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
        bytes[..4].copy_from_slice(&[0, 2, 0x83, 0x41]);
        let frame = DcchFrame::from_octets(0, bytes);
        let mut shared = TrafficTx::new();
        let mut isolated = TrafficTx::new();
        let mut expected = Vec::new();
        for owner in [first_owner, second_owner] {
            let first = SlotNumber::new(u32::from(owner.channel.channel.offset)).unwrap();
            let last = first.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS);
            isolated.next(owner, first, frame);
            expected.push(isolated.next(owner, last, idle_frame()).ntu);
            shared.next(owner, first, frame);
            assert!(shared.is_last(owner, last));
        }
        for (owner, expected) in [first_owner, second_owner].into_iter().zip(expected) {
            let last = SlotNumber::new(u32::from(owner.channel.channel.offset))
                .unwrap()
                .wrapping_add(VSELP_8000_INTERLEAVE_SLOTS);
            let slot = shared.next(owner, last, idle_frame());
            assert_eq!(slot.steal_code, StealCode::StolenLast);
            assert_eq!(slot.ntu, expected);
        }
    }

    #[test]
    fn short_crc19_ack_crosses_the_uplink_waveform_into_a_supervisory_frame() {
        use dimrs_coding::acch::{INTERCONNECT_SHORT_PDU_BITS, InterconnectShort};
        let assignment = target();
        let sn = SlotNumber::new(1243).unwrap();
        let mut pdu = Bits::<INTERCONNECT_SHORT_PDU_BITS>::zeros();
        pdu.set_uint(SAPI_BITS, 8, 0x81);
        let mut ntu = [0; NTU_RS];
        let encoded = InterconnectShort::encode(&pdu, sn);
        ntu[FIRST_CONTROL_RS..FIRST_CONTROL_RS + encoded.len()].copy_from_slice(&encoded);
        for (at, level) in STEAL_CODE_NTU_INDEX
            .into_iter()
            .zip(StealCode::StolenLast.levels())
        {
            ntu[at] = level;
        }
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let iq = reader.modulate(&ntu, ColorCode::new(4).unwrap());
        let burst = reader
            .read_at(
                &iq,
                reader.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap();
        let frame = TrafficRx::new(assignment)
            .push(&burst, sn)
            .unwrap()
            .unwrap();
        assert_eq!(frame.control, dimrs_l2::DcchControl::ReceiveReady { nr: 1 });
        assert_eq!(frame.sapi, 0);
        assert_eq!(frame.length, 0);
    }

    #[test]
    fn four_burst_disconnect_recovers_all_call_control_bytes_through_the_uplink_waveform() {
        use dimrs_coding::{ColorCode, acch::Acch2};
        use dimrs_rx::uplink_basic::{BasicSlotConfig, BasicSlotReceiver};

        let assignment = target();
        let payload = [0x23, 0x25, 2, 0x80, 0x90];
        let mut pdu = Bits::<131>::zeros();
        let mut bytes = vec![0, payload.len() as u8];
        bytes.extend(payload);
        for (i, byte) in bytes.iter().enumerate() {
            pdu.set_uint(
                SAPI_BITS + i * u8::BITS as usize,
                u8::BITS as usize,
                u64::from(*byte),
            );
        }
        let first = SlotNumber::new(1).unwrap();
        let last = first.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS * 3);
        let coded = Acch2::encode(&pdu, last);
        let mut ntus = [[-3; NTU_RS]; 4];
        for i in 0..166 {
            ntus[i % 4][FIRST_CONTROL_RS + i / 4] = coded[i % 2][i / 2];
        }
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let mut rx = TrafficRx::new(assignment);
        for (i, mut ntu) in ntus.into_iter().enumerate() {
            let code = if i == 3 {
                StealCode::StolenLast
            } else {
                StealCode::StolenMoreFollow
            };
            for (at, level) in STEAL_CODE_NTU_INDEX.into_iter().zip(code.levels()) {
                ntu[at] = level;
            }
            let sn = first.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS * i as u16);
            let iq = reader.modulate(&ntu, ColorCode::new(4).unwrap());
            let burst = reader
                .read_at(
                    &iq,
                    reader.modulate_lead_samples() as f64 / 100_000.0,
                    0,
                    Some(sn),
                )
                .unwrap()
                .unwrap();
            let result = rx.push(&burst, sn).unwrap();
            if i == 3 {
                assert_eq!(result.unwrap().payload(), payload);
            } else {
                assert!(result.is_none());
            }
        }
    }

    #[test]
    fn traffic_signaling_crosses_the_uplink_waveform_and_rejects_stale_pair_ownership() {
        let assignment = target();
        let first = SlotNumber::new(1).unwrap();
        let last = first.wrapping_add(VSELP_8000_INTERLEAVE_SLOTS);
        let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
        bytes[..4].copy_from_slice(&[0, 2, 0x83, 0x41]);
        let frame = DcchFrame::from_octets(0, bytes);
        let mut tx = TrafficTx::new();
        let ntus = [
            tx.next(assignment, first, frame).ntu,
            tx.next(assignment, last, frame).ntu,
        ];
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let mut rx = TrafficRx::new(assignment);
        let mut recovered = None;
        for (index, ntu) in ntus.into_iter().enumerate() {
            let sn = first.wrapping_add(index as u16 * VSELP_8000_INTERLEAVE_SLOTS);
            let iq = reader.modulate(&ntu, ColorCode::new(4).unwrap());
            let time_s = reader.modulate_lead_samples() as f64 / 100_000.0;
            let burst = reader
                .read_at(&iq, time_s, index, Some(sn))
                .unwrap()
                .unwrap();
            recovered = rx.push(&burst, sn).unwrap();
            if index == 0 {
                assert!(recovered.is_none());
            }
        }
        assert_eq!(recovered.unwrap(), frame);
        let mut other = assignment;
        other.random_reference += 1;
        tx.next(assignment, first, frame);
        let changed = tx.next(other, last, frame);
        assert_eq!(
            STEAL_CODE_NTU_INDEX.map(|i| changed.ntu[i]),
            StealCode::StolenMoreFollow.levels()
        );
    }
}
