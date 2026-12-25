//! What every 15 ms slot of the control carrier contains, and its modulation.
//!
//! 1. Placement. A PCCH slot is one with `SN mod PCCH_Interleave = offset`. Within those,
//!    `PCCH_SN = (SN div PCCH_Interleave) mod BCCH_Interleave` is 0 for the BCCH and non-zero for
//!    the CCCH. Every other slot is unassigned. The control channel therefore transmits in every
//!    slot and there is no idle path.
//! 2. BCCH slots. System Information 0 and 1 are encoded at startup, cut into
//!    9-octet segments by `dimrs_l2::MessageSegments`, and placed as US iDEN sites place
//!    them: PTU 0 contains the SI0 segments in turn, PTUs 1 and 2 the SI1 segments in order. SI1
//!    therefore repeats every `ceil(segments / 2)` BCCH slots. Local Time and its version update
//!    between complete SI1 messages from an atomic value published outside the TX thread.
//! 3. CCCH slots. Up to three queued units per slot, null fill in the rest, and the $2 slot
//!    descriptor announces each unit's partial ID.
//! 4. Unassigned slots. The $0 descriptor US iDEN transmits, which describes the serving cell's
//!    PCCH, over an NTU of null fill.
//! 5. The descriptor and the NTU are channel coded, assembled into a slot and handed to
//!    [`Modulator`], which returns that slot's samples at the radio's rate.
//!
//! Nothing after construction allocates: the segment PDUs are built once, a [`CcchSlot`] and a
//! [`Slot`] are arrays, and the modulator reuses its buffers. Units reach the scheduler through
//! an `ArrayQueue`, so the transmit thread never waits on the control logic.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crossbeam_queue::ArrayQueue;
use log::{debug, info, trace, warn};
use num_complex::Complex32;

use dimrs_coding::maps::StealCode;
use dimrs_coding::ptu::{PTU_PDU_OCTETS, PtuPdu};
use dimrs_coding::{ColorCode, Slot, SlotNumber};
use dimrs_l2::ccch::{CCCH_UNIT_OCTETS, UNITS_PER_SLOT};
use dimrs_l2::sdb::{BcchSdb, CcchSdb, PcchInterleaves, Sdb, SdbPayload, UnassignedSdb};
use dimrs_l2::segment_assembler::{PDU_OCTETS, SEGMENT_PAYLOAD_OCTETS};
use dimrs_l2::{CcchSlot, CcchUnit, MessageSegments, PcchChannel, PcchSchedule};
use dimrs_tx::{Modulator, ModulatorConfig, NtuPayload, SlotAssembler, SlotPayload};

use crate::BtsError;
use crate::config::{BtsConfig, TxLevel};
use crate::control::Assignment;
use crate::dedicated::{DedicatedQueue, DedicatedTx};
use dimrs_l2::DcchFrame;
use dimrs_l2::sdb::{DedicatedSdb, TcchSdb};

/// High nibble of BCCH segment octet 0. Networks send $0 or $C, and STD-32 does not specify it.
const BCCH_SEGMENT_FLAGS: u8 = 0x0;
/// High nibble of the BCCH tag, which STD-32 §4.3.6 has the mobile track for a change of
/// broadcast contents.
const BCCH_SI0_VERSION: u8 = 0x0;
const BCCH_SI1_VERSION: u8 = 0xA;
const SEGMENT_HEADER_OCTETS: usize = PDU_OCTETS - SEGMENT_PAYLOAD_OCTETS;
const LOCAL_TIME_OCTETS: usize = 4;
const TAG_NIBBLE_MASK: u8 = 0x0F;
const TAG_VERSION_SHIFT: u32 = 4;

/// Bit 21 of a BCCH slot descriptor, "%1" in STD-32 and 1 on air.
const BCCH_DESCRIPTOR_BIT21: bool = true;

/// How many CCCH units the control logic may queue ahead of the transmitter. Three slots' worth
/// of units at the CCCH rate, which is a few hundred milliseconds of backlog.
const CCCH_QUEUE_DEPTH: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotKind {
    Bcch,
    Ccch,
    Unassigned,
    Dcch,
    Tcch,
    Tch,
}

pub struct Scheduled<'a> {
    pub sn: SlotNumber,
    pub kind: SlotKind,
    /// The slot descriptor as transmitted, before scrambling.
    pub descriptor: Sdb,
    /// The three protocol units of the slot's NTU, octet 0 first.
    pub units: [[u8; PDU_OCTETS]; UNITS_PER_SLOT],
    pub samples: &'a [Complex32],
    pub dedicated: Option<(Assignment, DcchFrame)>,
    pub transfer: Option<Assignment>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DownlinkSummary {
    pub slots: u64,
    pub bcch_slots: u64,
    pub ccch_slots: u64,
    pub unassigned_slots: u64,
    pub dcch_slots: u64,
    pub tcch_slots: u64,
    pub tch_slots: u64,
    pub ccch_units_sent: u64,
}

impl std::fmt::Display for DownlinkSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "slots={} bcch={} ccch={} unassigned={} dcch={} tcch={} tch={} ccch_units={}",
            self.slots,
            self.bcch_slots,
            self.ccch_slots,
            self.unassigned_slots,
            self.dcch_slots,
            self.tcch_slots,
            self.tch_slots,
            self.ccch_units_sent
        )
    }
}

/// Hands CCCH units to the transmitter. Cloning it shares the same queue.
#[derive(Clone, Debug)]
pub struct CcchQueue {
    queue: Arc<ArrayQueue<CcchUnit>>,
    pages: Arc<ArrayQueue<QueuedPage>>,
    paging_subchannels: u8,
}
#[derive(Clone, Copy, Debug)]
struct QueuedPage {
    unit: CcchUnit,
    subchannel: u8,
}

impl CcchQueue {
    fn new(depth: usize, paging_subchannels: u8) -> Self {
        Self {
            queue: Arc::new(ArrayQueue::new(depth)),
            pages: Arc::new(ArrayQueue::new(depth)),
            paging_subchannels,
        }
    }

    /// Queues `unit` for the next CCCH slot. `false` when the queue is full, which means the
    /// control logic is producing units faster than the CCCH can send them.
    #[must_use = "a rejected unit never reaches the air"]
    pub fn push(&self, unit: CcchUnit) -> bool {
        self.queue.push(unit).is_ok()
    }

    pub fn push_page_for_imsi(&self, unit: CcchUnit, imsi: &str) -> bool {
        let Ok(imsi) = imsi.parse::<u64>() else {
            return false;
        };
        let subchannel = ((imsi % 1000) % u64::from(self.paging_subchannels)) as u8;
        self.pages.push(QueuedPage { unit, subchannel }).is_ok()
    }
    pub fn len(&self) -> usize {
        self.queue.len() + self.pages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty() && self.pages.is_empty()
    }
}

#[derive(Clone, Debug)]
struct BroadcastCycle {
    si0: Vec<[u8; PDU_OCTETS]>,
    si1: Vec<[u8; PDU_OCTETS]>,
    next_si0: usize,
    next_si1: usize,
    local_time: Arc<AtomicU32>,
    time_offset: usize,
    current_time: u32,
    si1_version: u8,
}

impl BroadcastCycle {
    fn new(config: &BtsConfig) -> Result<Self, BtsError> {
        let si0 = segment_pdus(&config.system_information_0()?.encode()?, BCCH_SI0_VERSION)?;
        let value = crate::wall_clock::current_time();
        let mut message = config.system_information_1()?.encode()?;
        message.push(dimrs_l3::optional_ie::IEI_LOCAL_TIME);
        let time_offset = message.len();
        message.extend(value.to_be_bytes());
        let si1 = segment_pdus(&message, BCCH_SI1_VERSION)?;
        Ok(Self {
            si0,
            si1,
            next_si0: 0,
            next_si1: 0,
            local_time: Arc::new(AtomicU32::new(value)),
            time_offset,
            current_time: value,
            si1_version: BCCH_SI1_VERSION,
        })
    }

    fn next_si1_unit(&mut self) -> [u8; PDU_OCTETS] {
        if self.next_si1 == 0 {
            // One scalar holds the complete wire value. No other memory is published.
            let value = self.local_time.load(Ordering::Relaxed);
            if value != self.current_time {
                self.current_time = value;
                self.si1_version = (self.si1_version + 1) & TAG_NIBBLE_MASK;
                for (i, byte) in value
                    .to_be_bytes()
                    .into_iter()
                    .enumerate()
                    .take(LOCAL_TIME_OCTETS)
                {
                    let offset = self.time_offset + i;
                    self.si1[offset / SEGMENT_PAYLOAD_OCTETS]
                        [SEGMENT_HEADER_OCTETS + offset % SEGMENT_PAYLOAD_OCTETS] = byte;
                }
                for segment in &mut self.si1 {
                    segment[1] =
                        (self.si1_version << TAG_VERSION_SHIFT) | (segment[1] & TAG_NIBBLE_MASK);
                }
            }
        }
        let unit = self.si1[self.next_si1];
        self.next_si1 = (self.next_si1 + 1) % self.si1.len();
        unit
    }

    /// The three PTUs of the next BCCH slot: one System Information 0 segment then two of
    /// Type 1, each list advancing on its own.
    fn next_units(&mut self) -> [[u8; PDU_OCTETS]; UNITS_PER_SLOT] {
        let si0 = self.si0[self.next_si0];
        self.next_si0 = (self.next_si0 + 1) % self.si0.len();
        let first = self.next_si1_unit();
        let second = self.next_si1_unit();
        [si0, first, second]
    }
}

fn segment_pdus(message: &[u8], version: u8) -> Result<Vec<[u8; PDU_OCTETS]>, BtsError> {
    Ok(MessageSegments::new(message, BCCH_SEGMENT_FLAGS, version)?
        .map(|segment| segment.to_pdu())
        .collect())
}

/// An 11-octet protocol unit as the 88 bits the channel coder takes.
fn pdu_bits(octets: &[u8; PTU_PDU_OCTETS]) -> PtuPdu {
    let mut pdu = PtuPdu::from_uint(0);
    for (index, &octet) in octets.iter().enumerate() {
        pdu.set_uint(
            index * u8::BITS as usize,
            u8::BITS as usize,
            u64::from(octet),
        );
    }
    pdu
}

pub struct DownlinkScheduler {
    schedule: PcchSchedule,
    interleaves: PcchInterleaves,
    color_code: ColorCode,
    pcch_carrier: u16,
    assembler: SlotAssembler,
    modulator: Modulator,
    broadcast: BroadcastCycle,
    ccch: CcchQueue,
    dedicated: DedicatedTx,
    traffic: crate::traffic::TrafficTx,
    dispatch: crate::dispatch::DispatchTx,
    dispatch_tcch: crate::dispatch::tcch::TcchCycle,
    page_backlog: [Option<QueuedPage>; CCCH_QUEUE_DEPTH],
    log_slots: bool,
    summary: DownlinkSummary,
}

impl DownlinkScheduler {
    pub(crate) fn dispatch_speech_counts(&self) -> (u64, u64) {
        self.dispatch.speech_counts()
    }

    pub(crate) fn speech_counts(&self) -> (u64, u64) {
        self.traffic.speech_queue().counts()
    }

    pub(crate) fn speech_queue(&self) -> crate::traffic::SpeechQueue {
        self.traffic.speech_queue()
    }

    pub fn new(config: &BtsConfig) -> Result<Self, BtsError> {
        const AUTO_HEADROOM_DB: f32 = 0.5;
        let initial_gain = match config.radio.tx_level_db {
            TxLevel::Decibels(level_db) => dimrs_tx::Gain::from_db(level_db)?,
            TxLevel::Mode(_) => dimrs_tx::Gain::UNITY,
        };
        let mut modulator = Modulator::new(ModulatorConfig {
            output_rate_hz: config.radio.sample_rate_hz,
            gain: initial_gain,
            ..ModulatorConfig::default()
        })?;
        if matches!(config.radio.tx_level_db, TxLevel::Mode(_)) {
            modulator.set_gain(modulator.gain_for_peak(AUTO_HEADROOM_DB)?);
        }
        info!(
            "TX digital level: gain_db={:.3} scale={:.6}",
            modulator.gain().db(),
            modulator.gain().scale()
        );
        if config.dispatch.forward_speech {
            info!(
                "Dispatch speech relay enabled: received speech symbols are forwarded without error correction"
            );
        }
        Ok(Self {
            schedule: config.pcch_schedule(),
            interleaves: config.pcch_interleaves(),
            color_code: config.color_code()?,
            pcch_carrier: config.cell.carrier,
            assembler: SlotAssembler::new(),
            modulator,
            broadcast: BroadcastCycle::new(config)?,
            ccch: CcchQueue::new(CCCH_QUEUE_DEPTH, crate::protocol::PAGING_SUBCHANNELS),
            page_backlog: [None; CCCH_QUEUE_DEPTH],
            dedicated: DedicatedTx::new(),
            traffic: crate::traffic::TrafficTx::new(),
            dispatch: crate::dispatch::DispatchTx::new(config.cell.carrier),
            dispatch_tcch: crate::dispatch::tcch::TcchCycle::new(config)?,
            log_slots: config.log.slots,
            summary: DownlinkSummary::default(),
        })
    }

    pub(crate) fn local_time_source(&self) -> Arc<AtomicU32> {
        self.broadcast.local_time.clone()
    }

    pub fn ccch_queue(&self) -> CcchQueue {
        self.ccch.clone()
    }

    pub(crate) fn dedicated_queue(&self) -> DedicatedQueue {
        self.dedicated.queue()
    }

    pub fn dispatch_queue(&self) -> crate::dispatch::DispatchQueue {
        self.dispatch.queue()
    }

    pub fn summary(&self) -> DownlinkSummary {
        self.summary
    }

    /// Samples the modulator emits per slot once the stream is running. The first slot is short
    /// by the transmit pulse's group delay.
    pub fn samples_per_slot(&self) -> usize {
        self.modulator.config().output_rate_hz as usize * crate::config::SLOT_PERIOD_MS as usize
            / crate::config::SLOTS_PER_SECOND_NUMERATOR as usize
    }

    /// Group delay of the transmit pulse at the radio's rate, samples.
    ///
    /// The transmitted stream lags the slot grid by this much, so a mobile that synchronizes to
    /// the waveform sees slot `k` start this many samples after sample `k·samples_per_slot`.
    /// Its uplink burst arrives equally late.
    pub fn pulse_delay_samples(&self) -> usize {
        self.modulator.pulse_delay_samples() * self.modulator.output_rate_hz() as usize
            / dimrs_phy::SAMPLE_RATE_HZ as usize
    }

    pub fn broadcast_segments(&self) -> (usize, usize) {
        (self.broadcast.si0.len(), self.broadcast.si1.len())
    }

    /// Pure, so a test can check the schedule without a modulator.
    pub fn slot_kind(&self, sn: SlotNumber) -> SlotKind {
        match self.schedule.channel(sn) {
            Some(PcchChannel::Bcch) => SlotKind::Bcch,
            Some(PcchChannel::Ccch) => SlotKind::Ccch,
            None => SlotKind::Unassigned,
        }
    }

    pub fn next_slot(
        &mut self,
        sn: SlotNumber,
        frame_number: u8,
    ) -> Result<Scheduled<'_>, BtsError> {
        let mut kind = self.slot_kind(sn);
        let dedicated = self
            .dedicated
            .next(sn, self.summary.slots)?
            .filter(|_| kind == SlotKind::Unassigned);
        if let Some((assignment, _)) = dedicated {
            kind = if assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser {
                SlotKind::Tch
            } else {
                SlotKind::Dcch
            };
        }
        let transfer = if kind == SlotKind::Unassigned {
            self.dedicated.next_tcch(sn, self.summary.slots)
        } else {
            None
        };
        if transfer.is_some() {
            kind = SlotKind::Tcch;
        }
        let dispatch = self
            .dispatch
            .next(sn, self.summary.slots)?
            .filter(|_| kind == SlotKind::Unassigned);
        if let Some(dispatch) = dispatch {
            kind = match dispatch {
                crate::dispatch::DispatchSlot::Traffic(_) => SlotKind::Tch,
                crate::dispatch::DispatchSlot::Tcch { .. } => SlotKind::Tcch,
            };
        }
        let (descriptor, units) = match kind {
            SlotKind::Bcch => (
                self.broadcast_descriptor(sn, frame_number),
                self.broadcast.next_units(),
            ),
            SlotKind::Ccch => self.common_control_slot(sn),
            SlotKind::Tch if dispatch.is_some() => {
                let Some(crate::dispatch::DispatchSlot::Traffic(descriptor)) = dispatch else {
                    unreachable!("dispatch traffic kind requires a traffic descriptor");
                };
                (
                    Sdb {
                        c: true,
                        payload: SdbPayload::TchMultiUser(descriptor),
                    },
                    [[0; PDU_OCTETS]; UNITS_PER_SLOT],
                )
            }
            SlotKind::Dcch | SlotKind::Tch => {
                let (assignment, _) = dedicated.expect("DCCH kind has a selected assignment");
                (
                    Sdb {
                        c: true,
                        payload: {
                            let dedicated = DedicatedSdb {
                                l3_id: assignment.random_reference,
                                bits29_32: 0,
                                time_alignment: 0,
                            };
                            if kind == SlotKind::Tch {
                                SdbPayload::TchSingleUser(dedicated)
                            } else {
                                SdbPayload::Dcch(dedicated)
                            }
                        },
                    },
                    [[0; PDU_OCTETS]; UNITS_PER_SLOT],
                )
            }
            SlotKind::Tcch => {
                const US_DISPATCH_TCCH_BITS5_12: u8 = 7;
                const US_INTERCONNECT_TCCH_BITS5_12: u8 = 0;
                let (units, option) =
                    if let Some(crate::dispatch::DispatchSlot::Tcch { offset }) = dispatch {
                        (self.dispatch_tcch.next(offset), US_DISPATCH_TCCH_BITS5_12)
                    } else {
                        (
                            transfer.expect("TCCH kind has a prepared transfer").1,
                            US_INTERCONNECT_TCCH_BITS5_12,
                        )
                    };
                (
                    Sdb {
                        c: true,
                        payload: SdbPayload::Tcch(TcchSdb {
                            bits5_12: option,
                            frame_number,
                            bit21: true,
                            slot_number: sn.get(),
                        }),
                    },
                    units,
                )
            }
            SlotKind::Unassigned => (
                self.unassigned_descriptor(),
                [[0; PDU_OCTETS]; UNITS_PER_SLOT],
            ),
        };
        let traffic_last = dedicated.is_some_and(|(assignment, _)| {
            assignment.channel.channel.interleave == crate::VoiceCodec::Vselp4200.interleave()
                || self.traffic.is_last(assignment, sn)
        });
        let traffic_ntu = dedicated
            .filter(|_| kind == SlotKind::Tch)
            .map(|(assignment, frame)| {
                let slot = self.traffic.next(assignment, sn, frame);
                if slot.steal_code == StealCode::NoSteal {
                    self.traffic
                        .forwarded(assignment, self.summary.slots)
                        .unwrap_or(slot)
                } else {
                    slot
                }
            })
            .or_else(|| {
                dispatch
                    .filter(|slot| matches!(slot, crate::dispatch::DispatchSlot::Traffic(_)))
                    .map(|_| crate::traffic::TrafficSlot {
                        // Erased cells play as tones on handsets, so a slot with no speech
                        // sends encoded silence.
                        ntu: self
                            .dispatch
                            .forwarded(sn, self.summary.slots)
                            .unwrap_or_else(|| {
                                self.traffic.idle(
                                    self.dispatch
                                        .interleave(sn)
                                        .unwrap_or(crate::VoiceCodec::Vselp8000.interleave()),
                                )
                            }),
                        steal_code: StealCode::NoSteal,
                    })
            });
        let payload = SlotPayload {
            sn,
            color_code: self.color_code,
            sdb: descriptor.to_descrambled()?,
            steal_code: traffic_ntu
                .as_ref()
                .map_or(StealCode::NoSteal, |slot| slot.steal_code),
            ntu: if let Some(ntu) = traffic_ntu {
                NtuPayload::RealSymbols(ntu.ntu)
            } else if let Some((_, frame)) = dedicated {
                let mut pdu = dimrs_coding::dcch::DcchPdu::default();
                pdu.set_uint(0, dimrs_coding::dcch::DCCH_SAPI_BITS, u64::from(frame.sapi));
                for (index, octet) in frame.octets().iter().enumerate() {
                    pdu.set_uint(
                        dimrs_coding::dcch::DCCH_SAPI_BITS + index * u8::BITS as usize,
                        u8::BITS as usize,
                        u64::from(*octet),
                    );
                }
                NtuPayload::Dcch(pdu)
            } else {
                NtuPayload::DownlinkPtus(std::array::from_fn(|p| pdu_bits(&units[p])))
            },
        };
        let slot: Slot = self.assembler.assemble_payload(&payload);
        let samples = self.modulator.next_slot(&slot);
        dimrs_tx::check_sample_range(samples)?;

        self.summary.slots += 1;
        match kind {
            SlotKind::Bcch => self.summary.bcch_slots += 1,
            SlotKind::Ccch => self.summary.ccch_slots += 1,
            SlotKind::Unassigned => self.summary.unassigned_slots += 1,
            SlotKind::Dcch => self.summary.dcch_slots += 1,
            SlotKind::Tcch => self.summary.tcch_slots += 1,
            SlotKind::Tch => self.summary.tch_slots += 1,
        }
        if self.log_slots {
            trace!(
                "slot sn={sn} fn={frame_number} kind={kind:?} samples={}",
                samples.len()
            );
        }
        Ok(Scheduled {
            sn,
            kind,
            descriptor,
            units,
            samples,
            dedicated: if kind == SlotKind::Tch && !traffic_last {
                None
            } else {
                dedicated
            },
            transfer: transfer.map(|(assignment, _)| assignment),
        })
    }

    /// Modulates one slot of silence, which sends out the transmit pulse's trailing tail.
    pub fn flush(&mut self) -> &[Complex32] {
        self.modulator.flush()
    }

    /// Peak-to-average ratio of everything transmitted so far, dB.
    pub(crate) fn power(&self) -> &dimrs_tx::PowerMeter {
        self.modulator.power()
    }
    pub(crate) fn digital_gain_db(&self) -> f32 {
        self.modulator.gain().db()
    }

    pub fn papr_db(&self) -> Option<f32> {
        self.modulator.power().papr_db()
    }

    fn broadcast_descriptor(&self, sn: SlotNumber, frame_number: u8) -> Sdb {
        Sdb {
            c: true,
            payload: SdbPayload::Bcch(BcchSdb {
                interleaves: self.interleaves,
                frame_number,
                bit21: BCCH_DESCRIPTOR_BIT21,
                slot_number: sn.get(),
            }),
        }
    }

    /// The $0 descriptor US iDEN transmits in an unassigned slot: a description of the serving
    /// cell's PCCH, where STD-32 marks every field unused.
    fn unassigned_descriptor(&self) -> Sdb {
        Sdb {
            c: true,
            payload: SdbPayload::Unassigned(UnassignedSdb {
                interleaves: self.interleaves,
                bits13_16: 0,
                pcch_carrier: self.pcch_carrier,
                bits29_36: 0,
            }),
        }
    }

    fn common_control_slot(&mut self, sn: SlotNumber) -> (Sdb, [[u8; PDU_OCTETS]; UNITS_PER_SLOT]) {
        for entry in &mut self.page_backlog {
            if entry.is_none() {
                *entry = self.ccch.pages.pop();
            }
        }
        let subchannel = self
            .schedule
            .paging_subchannel(sn, self.ccch.paging_subchannels)
            .expect("CCCH slot has a paging subchannel");
        let mut slot = CcchSlot::new();
        for _ in 0..UNITS_PER_SLOT {
            let unit = self.ccch.queue.pop().or_else(|| {
                self.page_backlog
                    .iter_mut()
                    .find(|p| p.is_some_and(|p| p.subchannel == subchannel))
                    .and_then(Option::take)
                    .map(|p| p.unit)
            });
            let Some(unit) = unit else {
                break;
            };
            if let Some(rejected) = slot.place(unit) {
                warn!(
                    "CCCH slot refused a unit with three already placed, partial_id={}",
                    rejected.partial_id()
                );
                break;
            }
            self.summary.ccch_units_sent += 1;
            debug!(
                "CCCH unit queued for transmit partial_id={}",
                unit.partial_id()
            );
        }
        let partial_ids = slot.partial_ids();
        let units: [[u8; PDU_OCTETS]; UNITS_PER_SLOT] = slot.pdus();
        debug_assert_eq!(CCCH_UNIT_OCTETS, PDU_OCTETS);
        (
            Sdb {
                c: true,
                payload: SdbPayload::Ccch(CcchSdb {
                    interleaves: self.interleaves,
                    partial_ids,
                }),
            },
            units,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use dimrs_coding::ptu::pdu_octets;
    use dimrs_l2::SegmentAssembler;
    use dimrs_l2::segment_assembler::Segment;
    use dimrs_l3::BroadcastMessage;

    use super::*;

    const EXAMPLE: &str = include_str!("../tests/data/bts.example.yaml");

    fn config() -> BtsConfig {
        BtsConfig::parse(EXAMPLE, Path::new("bts.example.yaml")).expect("valid configuration")
    }

    fn scheduler() -> DownlinkScheduler {
        DownlinkScheduler::new(&config()).expect("valid configuration")
    }

    fn sn(value: u32) -> SlotNumber {
        SlotNumber::new(value).expect("slot number in range")
    }

    #[test]
    fn dispatch_waveform_carries_group_supervision_and_returns_to_idle_after_release() {
        use dimrs_phy::prep::{CenterMode, PrepConfig, SymbolRateMode};
        use dimrs_rx::{BatchConfig, BatchReceiver};

        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        config.radio.sample_rate_hz = 800_000;
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let reservation = control.reserve_dispatch(0x12_3456, 2, 0).unwrap();
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        let queue = scheduler.dispatch_queue();
        assert!(queue.install(reservation));
        let mut samples = Vec::new();
        let mut expected = Vec::new();
        let mut speech_units = Vec::new();
        for elapsed in 0..180 {
            if elapsed == 120 {
                assert!(queue.release(reservation));
            }
            if elapsed < 120 && reservation.channel.channel.contains(sn(elapsed)) {
                let levels = [-3, -1, 1, 3];
                let mut ntu = std::array::from_fn(|index| {
                    levels[((index * index + 31 * index + elapsed as usize) / 7) % levels.len()]
                });
                for index in dimrs_coding::maps::STEAL_CODE_NTU_INDEX {
                    ntu[index] = -3;
                }
                queue.speech(reservation, u64::from(elapsed), ntu);
                speech_units.push((elapsed as usize, ntu));
            }
            let base_kind = scheduler.slot_kind(sn(elapsed));
            let slot = scheduler.next_slot(sn(elapsed), 0).unwrap();
            if elapsed < 120 && reservation.channel.channel.contains(sn(elapsed)) {
                assert_eq!(slot.kind, SlotKind::Tch);
                let SdbPayload::TchMultiUser(descriptor) = slot.descriptor.payload else {
                    panic!("multi-user traffic descriptor expected");
                };
                assert_eq!(descriptor.talker_id, reservation.talker_id);
                expected.push(descriptor);
                assert!(slot.dedicated.is_none());
            } else {
                assert_ne!(slot.kind, SlotKind::Tch);
                assert_eq!(slot.kind, base_kind);
            }
            samples.extend_from_slice(slot.samples);
        }
        samples.extend_from_slice(scheduler.flush());
        let output = BatchReceiver::new(BatchConfig {
            front_end: dimrs_phy::FrontEndConfig {
                prep: PrepConfig {
                    center: CenterMode::Fixed { offset_hz: 0.0 },
                    symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .run(&samples, config.radio.sample_rate_hz)
        .unwrap();
        let recovered: Vec<_> = output
            .record
            .slots
            .iter()
            .filter_map(|slot| match slot.sdb_fields?.payload {
                SdbPayload::TchMultiUser(descriptor) => Some(descriptor),
                _ => None,
            })
            .collect();
        assert_eq!(recovered, expected);
        assert_eq!(recovered.len(), 20);
        assert_eq!(scheduler.summary().tch_slots, 20);
        assert_eq!(scheduler.dispatch_speech_counts(), (20, 20));
        let receiver = BatchConfig::default();
        let front_end = dimrs_phy::FrontEnd::new(dimrs_phy::FrontEndConfig {
            prep: PrepConfig {
                center: CenterMode::Fixed { offset_hz: 0.0 },
                symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
            },
            ..Default::default()
        })
        .run(&samples, config.radio.sample_rate_hz)
        .unwrap();
        let equalized = dimrs_phy::Equalizer::new(receiver.equalizer)
            .run(&front_end.slots, &receiver.reference)
            .unwrap();
        let dropped = dimrs_phy::deviating_cells(
            equalized
                .slots
                .iter()
                .map(|slot| (&slot.symbols, &slot.nvar)),
            &receiver.reference,
            dimrs_rx::DEFAULT_MAX_REFERENCE_DEVIATION_DEG,
        );
        let reference = dropped
            .iter()
            .fold(receiver.reference.clone(), |reference, cell| {
                reference.without(cell.sub, cell.pos)
            });
        let equalized = dimrs_phy::Equalizer::new(receiver.equalizer)
            .run(&front_end.slots, &reference)
            .unwrap();
        for (index, ntu) in speech_units {
            let recovered = dimrs_coding::maps::real_symbols(
                &equalized.slots[index].symbols,
                &dimrs_coding::maps::NTU_CELLS,
            );
            for (at, (actual, expected)) in recovered.into_iter().zip(ntu).enumerate() {
                let decided = if actual < -2.0 {
                    -3
                } else if actual < 0.0 {
                    -1
                } else if actual < 2.0 {
                    1
                } else {
                    3
                };
                assert_eq!(
                    decided, expected,
                    "slot={index} symbol={at} actual={actual} expected={expected}"
                );
            }
        }
    }

    #[test]
    fn traffic_slots_follow_three_slot_cadence_without_consuming_the_next_frame_mid_pair() {
        let config = config();
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let source = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 0xB710F8,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        let target = control
            .reserve_transfer(source, 0x19, dimrs_l3::ie::ChannelType::TchSingleUser, 0)
            .unwrap()
            .target;
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        let queue = scheduler.dedicated_queue();
        queue.install(target);
        for nr in [1, 2] {
            let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
            bytes[0] = 0x80 | nr;
            queue.frame(target, DcchFrame::from_octets(0, bytes));
        }
        let mut frames = Vec::new();
        for slot in 0..12 {
            let scheduled = scheduler.next_slot(sn(slot), 0).unwrap();
            if slot % 3 == 1 {
                assert_eq!(scheduled.kind, SlotKind::Tch);
                let SdbPayload::TchSingleUser(descriptor) = scheduled.descriptor.payload else {
                    panic!("TCH descriptor expected")
                };
                assert_eq!(descriptor.l3_id, target.random_reference);
                if let Some((_, frame)) = scheduled.dedicated {
                    frames.push((slot, frame.control_octet()));
                }
            } else {
                assert_ne!(scheduled.kind, SlotKind::Tch);
            }
        }
        assert_eq!(frames, [(4, 0x81), (10, 0x82)]);
        assert_eq!(scheduler.summary().tch_slots, 4);
    }

    #[test]
    fn full_voice_capacity_keeps_each_calls_slots_and_control_frames_separate() {
        const OBSERVED_SLOTS: u32 = 24;
        for rate in [crate::VoiceCodec::Vselp8000, crate::VoiceCodec::Vselp4200] {
            let mut config = config();
            config.voice_codec = rate;
            let mut control = crate::control::ControlPlane::new(&config).unwrap();
            let mut scheduler = DownlinkScheduler::new(&config).unwrap();
            let queue = scheduler.dedicated_queue();
            let capacity = if rate == crate::VoiceCodec::Vselp8000 {
                2
            } else {
                5
            };
            let mut targets = Vec::new();
            for reference in 1..=capacity {
                let source = control
                    .on_channel_request(
                        dimrs_l3::ChannelRequest {
                            setup_reason: dimrs_l3::SetupReason::IncomingResponse,
                            random_reference: reference,
                        },
                        sn(0),
                        0,
                        0,
                    )
                    .unwrap()
                    .assignment()
                    .unwrap();
                let transfer = control.reserve_call_transfer(source, 1).unwrap();
                control.activate_transfer(transfer, 2).unwrap();
                assert!(queue.install(transfer.target));
                let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
                bytes[0] = 0x80 | reference as u8;
                assert!(queue.frame(transfer.target, DcchFrame::from_octets(0, bytes)));
                targets.push(transfer.target);
            }
            let mut counts = vec![0; targets.len()];
            let mut control_seen = vec![false; targets.len()];
            for slot in 0..OBSERVED_SLOTS {
                let scheduled = scheduler.next_slot(sn(slot), 0).unwrap();
                if let Some((index, target)) = targets
                    .iter()
                    .enumerate()
                    .find(|(_, target)| target.channel.channel.contains(sn(slot)))
                {
                    assert_eq!(scheduled.kind, SlotKind::Tch);
                    let SdbPayload::TchSingleUser(descriptor) = scheduled.descriptor.payload else {
                        panic!("single-user traffic descriptor expected")
                    };
                    assert_eq!(descriptor.l3_id, target.random_reference);
                    if let Some((owner, frame)) = scheduled.dedicated {
                        assert_eq!(owner, *target);
                        control_seen[index] |=
                            frame.control_octet() == 0x80 | target.random_reference as u8;
                    }
                    counts[index] += 1;
                } else {
                    assert_ne!(scheduled.kind, SlotKind::Tch);
                }
            }
            assert_eq!(
                counts,
                vec![OBSERVED_SLOTS / u32::from(rate.interleave()); targets.len()]
            );
            assert!(control_seen.into_iter().all(|seen| seen));
        }
    }

    #[test]
    fn six_to_one_scheduler_records_each_control_frame_in_its_own_slot() {
        let config = config();
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let source = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 0xB710F8,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        let target = control
            .reserve_transfer(source, 0x29, dimrs_l3::ie::ChannelType::TchSingleUser, 0)
            .unwrap()
            .target;
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        let queue = scheduler.dedicated_queue();
        queue.install(target);
        for nr in [1, 2] {
            let mut bytes = [0; dimrs_coding::dcch::DCCH_OCTETS];
            bytes[0] = 0x80 | nr;
            queue.frame(target, DcchFrame::from_octets(0, bytes));
        }
        let mut frames = Vec::new();
        for slot in 0..18 {
            let scheduled = scheduler.next_slot(sn(slot), 0).unwrap();
            if slot % 6 == 1 {
                assert_eq!(scheduled.kind, SlotKind::Tch);
                let SdbPayload::TchSingleUser(descriptor) = scheduled.descriptor.payload else {
                    panic!("TCH descriptor expected")
                };
                assert_eq!(descriptor.l3_id, target.random_reference);
                if let Some((_, frame)) = scheduled.dedicated {
                    frames.push((slot, frame.control_octet()));
                }
            } else {
                assert_ne!(scheduled.kind, SlotKind::Tch);
            }
        }
        assert_eq!(frames, [(1, 0x81), (7, 0x82), (13, 0xC0)]);
        assert_eq!(scheduler.summary().tch_slots, 3);
    }

    #[test]
    fn dispatch_hang_time_uses_the_group_tcch_descriptor() {
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let reservation = control.reserve_dispatch(1, 2, 0).unwrap();
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        assert!(scheduler.dispatch_queue().install_until(reservation, 0));
        let slot = scheduler
            .next_slot(sn(u32::from(reservation.channel.channel.offset)), 0)
            .unwrap();
        assert_eq!(slot.kind, SlotKind::Tcch);
        assert!(matches!(
            slot.descriptor.payload,
            SdbPayload::Tcch(TcchSdb { bits5_12: 7, .. })
        ));
    }

    #[test]
    fn prepared_tcch_preserves_the_old_dcch_and_decodes_from_the_production_waveform() {
        use dimrs_phy::prep::{CenterMode, PrepConfig, SymbolRateMode};
        use dimrs_rx::layer2::{BroadcastChannel, Layer2EventKind};
        use dimrs_rx::{BatchConfig, BatchReceiver};
        let mut config = config();
        config.voice_codec = crate::VoiceCodec::Vselp4200;
        config.radio.sample_rate_hz = dimrs_phy::SAMPLE_RATE_HZ;
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let source = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 1,
                },
                sn(0),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        let transfer = control.reserve_call_transfer(source, 0).unwrap();
        let information = dimrs_l3::TcchSystemInformation {
            trailing: Vec::new(),
            cell_basic_prefix: [0xD3, 0xA4, 0x60, 0x70],
            octets6_7: [0, 0x86],
            foreground_max: 3,
            foreground_window: 7,
            foreground_fail_threshold: 4,
            foreground_cinr_threshold_db: 16,
            neighbors: vec![],
        };
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        let queue = scheduler.dedicated_queue();
        assert!(queue.install(source));
        assert!(
            queue
                .tcch(transfer.target, &information.encode().unwrap())
                .unwrap()
        );
        let mut samples = Vec::new();
        let mut tcch_slots = 0;
        for elapsed in 0..180 {
            if elapsed == 10 {
                let command = dimrs_l3::dcch::AssignmentCommand {
                    channel_type: transfer.target.channel_type.wire(),
                    carrier: transfer.target.carrier,
                    channel_identifier: transfer.target.channel.channel_identifier,
                    option: Vec::new(),
                }
                .encode()
                .unwrap();
                let mut octets = [0; dimrs_coding::dcch::DCCH_OCTETS];
                octets[0] = 0x10;
                octets[1] = command.len() as u8;
                octets[2..2 + command.len()].copy_from_slice(&command);
                assert!(queue.frame(source, dimrs_l2::DcchFrame::from_octets(0, octets)));
            }
            let slot = scheduler.next_slot(sn(elapsed), 0).unwrap();
            if source.channel.channel.contains(sn(elapsed)) {
                assert_eq!(slot.kind, SlotKind::Dcch);
            }
            if transfer.target.channel.channel.contains(sn(elapsed)) {
                assert_eq!(slot.kind, SlotKind::Tcch);
            }
            if slot.kind == SlotKind::Tcch {
                assert!(matches!(
                    slot.descriptor.payload,
                    SdbPayload::Tcch(TcchSdb { bits5_12: 0, .. })
                ));
                assert_eq!(elapsed % 6, 1);
                tcch_slots += 1;
            }
            samples.extend_from_slice(slot.samples);
        }
        samples.extend_from_slice(scheduler.flush());
        assert_eq!(
            tcch_slots,
            180 / u64::from(transfer.target.channel.channel.interleave)
        );
        assert_eq!(scheduler.summary().tcch_slots, tcch_slots);
        let output = BatchReceiver::new(BatchConfig {
            front_end: dimrs_phy::FrontEndConfig {
                prep: PrepConfig {
                    center: CenterMode::Fixed { offset_hz: 0.0 },
                    symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
                },
                ..Default::default()
            },
            ..Default::default()
        })
        .run(&samples, dimrs_phy::SAMPLE_RATE_HZ)
        .unwrap();
        assert!(output.record.events.iter().any(|event| {
            let Layer2EventKind::Dcch(message) = &event.kind else {
                return false;
            };
            matches!(
                &message.outcome,
                dimrs_rx::layer2::DcchOutcome::Message { octets, .. }
                    if octets == &[6, 0x2E, 0x81, 0x59, 0x29]
            )
        }));
        let recovered = output
            .record
            .events
            .iter()
            .filter_map(|event| {
                let Layer2EventKind::Broadcast(message) = &event.kind else {
                    return None;
                };
                if message.channel != BroadcastChannel::Tcch {
                    return None;
                }
                let Ok(BroadcastMessage::TcchSystemInformation(value)) = &message.message else {
                    return None;
                };
                Some(value)
            })
            .collect::<Vec<_>>();
        assert!(!recovered.is_empty());
        let mut expected = information.clone();
        let length = expected.encode().unwrap().len();
        let padded_length =
            length.next_multiple_of(dimrs_l2::segment_assembler::SEGMENT_PAYLOAD_OCTETS);
        expected
            .trailing
            .resize(expected.trailing.len() + padded_length - length, 0);
        assert!(recovered.iter().all(|value| **value == expected));
    }

    #[test]
    fn automatic_gain_is_fixed_and_unsafe_manual_levels_are_rejected() {
        let mut config = config();
        config.radio.tx_level_db = TxLevel::Mode(crate::config::TxLevelMode::Auto);
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        let gain = scheduler.modulator.gain();
        for slot in 0..100 {
            scheduler.next_slot(sn(slot), 0).unwrap();
            assert_eq!(scheduler.modulator.gain(), gain);
        }
        dimrs_tx::check_sample_range(scheduler.flush()).unwrap();
        config.radio.tx_level_db = TxLevel::Decibels(20.0);
        let mut scheduler = DownlinkScheduler::new(&config).unwrap();
        assert!(matches!(
            scheduler.next_slot(sn(0), 0),
            Err(BtsError::Tx(dimrs_tx::TxError::SampleOutOfRange { .. }))
        ));
    }

    #[test]
    fn the_placement_puts_the_bcch_every_twenty_four_slots_and_the_ccch_between() {
        let s = scheduler();
        assert_eq!(s.slot_kind(sn(0)), SlotKind::Bcch);
        assert_eq!(s.slot_kind(sn(6)), SlotKind::Ccch);
        assert_eq!(s.slot_kind(sn(12)), SlotKind::Ccch);
        assert_eq!(s.slot_kind(sn(18)), SlotKind::Ccch);
        assert_eq!(s.slot_kind(sn(24)), SlotKind::Bcch);
        for offset in 1..6 {
            assert_eq!(s.slot_kind(sn(offset)), SlotKind::Unassigned);
        }
    }

    #[test]
    fn every_slot_carries_the_control_channel_so_there_is_no_idle_path() {
        let mut s = scheduler();
        let samples_per_slot = s.samples_per_slot();
        for slot in 0..48u32 {
            let scheduled = s.next_slot(sn(slot), 0).expect("the slot builds");
            assert!(
                !scheduled.samples.is_empty(),
                "slot {slot} transmitted nothing"
            );
            if slot > 0 {
                assert_eq!(scheduled.samples.len(), samples_per_slot);
            }
        }
        let summary = s.summary();
        assert_eq!(summary.slots, 48);
        assert_eq!(summary.bcch_slots, 2);
        assert_eq!(summary.ccch_slots, 6);
        assert_eq!(summary.unassigned_slots, 40);
    }

    #[test]
    fn the_broadcast_cycle_reassembles_both_system_information_messages() {
        let mut s = scheduler();
        let (si0_segments, si1_segments) = s.broadcast_segments();
        assert_eq!(si0_segments, 2);
        assert!(si1_segments >= 4, "{si1_segments} SI1 segments");

        let mut assembler = SegmentAssembler::new();
        let mut si0 = None;
        let mut si1 = None;
        // Enough BCCH slots for the longer of the two lists to come round.
        for cycle in 0..(si0_segments.max(si1_segments) * 2) as u32 {
            let units = s.broadcast.next_units();
            for unit in units {
                let segment = Segment::parse(&unit).expect("the segment header parses");
                let Some(message) = assembler.push(&segment) else {
                    continue;
                };
                match BroadcastMessage::parse(message.octets()) {
                    Ok(BroadcastMessage::SystemInformation0(m)) => si0 = Some(m),
                    Ok(BroadcastMessage::SystemInformation1(m)) => si1 = Some(m),
                    other => panic!("BCCH cycle {cycle} reassembled {other:?}"),
                }
            }
        }
        let si0 = si0.expect("System Information 0 reassembled");
        let si1 = si1.expect("System Information 1 reassembled");
        assert_eq!(si0.cell_identifier.cell_id, 48);
        assert_eq!(si1.cell_basic.pcch_carrier, 345);
        assert_eq!(si1.cell_basic.color_code, 4);
    }

    #[test]
    fn a_queued_unit_reaches_the_next_common_control_slot_and_its_descriptor() {
        let mut s = scheduler();
        let queue = s.ccch_queue();
        let octets = [0xAB; CCCH_UNIT_OCTETS];
        assert!(queue.push(CcchUnit::immediate_assignment(octets)));
        // An unassigned slot must not consume it.
        let scheduled = s.next_slot(sn(1), 0).expect("the slot builds");
        assert_eq!(scheduled.kind, SlotKind::Unassigned);
        assert_eq!(queue.len(), 1);

        let scheduled = s.next_slot(sn(6), 0).expect("the slot builds");
        assert_eq!(scheduled.kind, SlotKind::Ccch);
        assert_eq!(scheduled.units[0], octets);
        let SdbPayload::Ccch(ccch) = scheduled.descriptor.payload else {
            panic!("a CCCH slot carries a $2 descriptor");
        };
        assert_eq!(
            ccch.partial_ids,
            [dimrs_l2::ccch::PARTIAL_ID_IMMEDIATE_ASSIGNMENT, 0, 0]
        );
        assert!(queue.is_empty());
        assert_eq!(s.summary().ccch_units_sent, 1);
    }

    #[test]
    fn a_page_waits_for_the_imsi_subchannel_without_delaying_an_assignment() {
        let mut scheduler = scheduler();
        let queue = scheduler.ccch_queue();
        let page = dimrs_l3::ccch::PageRequest {
            mobile_identity: dimrs_l3::ie::MobileIdentity::Tmsi(0x7000_0001),
        }
        .encode()
        .unwrap();
        assert!(queue.push_page_for_imsi(CcchUnit::page_request(page), "316010123450001"));
        let assignment = [0xAB; CCCH_UNIT_OCTETS];
        assert!(queue.push(CcchUnit::immediate_assignment(assignment)));
        let first = scheduler.next_slot(sn(6), 0).unwrap();
        assert_eq!(first.units[0], assignment);
        assert_eq!(first.units[1], [0; PDU_OCTETS]);
        let next = scheduler.next_slot(sn(12), 0).unwrap();
        assert_eq!(next.units[0], page);
        let SdbPayload::Ccch(sdb) = next.descriptor.payload else {
            panic!("CCCH")
        };
        assert_eq!(
            sdb.partial_ids,
            [dimrs_l2::ccch::PARTIAL_ID_PAGE_REQUEST, 0, 0]
        );
        assert_eq!(scheduler.summary().ccch_units_sent, 2);
    }

    #[test]
    fn an_empty_queue_fills_the_common_control_slot_with_null_units() {
        let mut s = scheduler();
        let scheduled = s.next_slot(sn(6), 0).expect("the slot builds");
        assert_eq!(scheduled.units, [[0; PDU_OCTETS]; UNITS_PER_SLOT]);
        let SdbPayload::Ccch(ccch) = scheduled.descriptor.payload else {
            panic!("a CCCH slot carries a $2 descriptor");
        };
        assert_eq!(ccch.partial_ids, [0, 0, 0]);
    }

    #[test]
    fn an_unassigned_slot_describes_the_serving_cell_pcch() {
        let mut s = scheduler();
        let scheduled = s.next_slot(sn(3), 0).expect("the slot builds");
        let SdbPayload::Unassigned(unassigned) = scheduled.descriptor.payload else {
            panic!("an unassigned slot carries a $0 descriptor");
        };
        assert_eq!(unassigned.pcch_carrier, 345);
        assert_eq!(unassigned.interleaves.pcch_interleave, 6);
        assert_eq!(unassigned.interleaves.bcch_interleave, 4);
    }

    #[test]
    fn the_broadcast_descriptor_carries_the_slot_and_frame_number() {
        let mut s = scheduler();
        let scheduled = s.next_slot(sn(24), 79).expect("the slot builds");
        let SdbPayload::Bcch(bcch) = scheduled.descriptor.payload else {
            panic!("a BCCH slot carries a $1 descriptor");
        };
        assert_eq!(bcch.slot_number, 24);
        assert_eq!(bcch.frame_number, 79);
        assert!(bcch.bit21);
        assert_eq!(
            Sdb::from_descrambled(&scheduled.descriptor.to_descrambled().unwrap()),
            scheduled.descriptor
        );
    }

    #[test]
    fn protocol_unit_bits_round_trip_through_the_channel_coder_representation() {
        let octets: [u8; PTU_PDU_OCTETS] =
            std::array::from_fn(|i| (i as u8).wrapping_mul(37) ^ 0x5A);
        assert_eq!(pdu_octets(&pdu_bits(&octets)), octets);
    }

    #[test]
    fn a_full_queue_refuses_a_unit_rather_than_blocking_the_transmitter() {
        let s = scheduler();
        let queue = s.ccch_queue();
        let unit = CcchUnit::null();
        for _ in 0..CCCH_QUEUE_DEPTH {
            assert!(queue.push(unit));
        }
        assert!(!queue.push(unit));
    }

    #[test]
    fn local_time_changes_only_between_complete_si1_messages_and_changes_the_version() {
        use dimrs_l2::{SegmentAssembler, segment_assembler::Segment};
        use dimrs_l3::{
            BroadcastMessage,
            optional_ie::{LocalTime, OptionalIe},
        };
        let config = BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            std::path::Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut cycle = BroadcastCycle::new(&config).unwrap();
        let count = cycle.si1.len();
        cycle.local_time.store(
            u32::from_be_bytes([0xA4, 14, 0x32, 0x95]),
            Ordering::Relaxed,
        );
        let mut assembler = SegmentAssembler::new();
        let mut times = Vec::new();
        let mut versions = Vec::new();
        for i in 0..2 * count {
            if i == 1 {
                cycle
                    .local_time
                    .store(u32::from_be_bytes([0xA5, 15, 0, 0]), Ordering::Relaxed);
            }
            let unit = cycle.next_si1_unit();
            if i % count == 0 {
                versions.push(unit[1] >> TAG_VERSION_SHIFT);
            }
            if let Some(message) = assembler.push(&Segment::parse(&unit).unwrap()) {
                let BroadcastMessage::SystemInformation1(si) =
                    BroadcastMessage::parse(message.octets()).unwrap()
                else {
                    panic!("SI1");
                };
                times.extend(si.optional_ies.into_iter().filter_map(|ie| {
                    if let OptionalIe::LocalTime(t) = ie {
                        Some(t)
                    } else {
                        None
                    }
                }));
            }
        }
        assert_eq!(
            times,
            [
                LocalTime {
                    month: 10,
                    weekday: 4,
                    day: 14,
                    hour: 23,
                    minute: 59
                },
                LocalTime {
                    month: 10,
                    weekday: 5,
                    day: 15,
                    hour: 0,
                    minute: 0
                }
            ]
        );
        assert_ne!(versions[0], versions[1]);
    }
}
