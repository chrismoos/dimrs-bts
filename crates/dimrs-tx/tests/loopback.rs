//! Loopback of the modulator through `dimrs-rx`: a synthetic control carrier is assembled,
//! modulated and handed straight to [`BatchReceiver`], which must recover every slot descriptor
//! and every control-channel PDU bit for bit.
//!
//! The cell is 300 slots of a continuous PCCH carrier: SN from 1000, color code 12,
//! PCCH_Interleave 6 and BCCH_Interleave 4, so every sixth slot holds the PCCH and every fourth
//! of those the BCCH. Slot descriptors and PTU payloads are deterministic, so
//! the assertions are exact counts and exact bits.
//!
//! [`CellContents::WithTraffic`] fills the odd idle slots with single-user traffic instead, which
//! is the record that exercises the default [`dimrs_tx::InnerPilotPolicy`]: unassigned and traffic
//! slots send code copies at positions 49 and 57 of sub-carriers 1 and 2 while the PCCH slots
//! send STD-32 pilots, so the receiver sees a mixture at those four cells and drops them.

use num_complex::Complex32;

use dimrs_coding::maps::{NTU_RS, StealCode};
use dimrs_coding::ptu::PtuPdu;
use dimrs_coding::sdb::{SDB_INFO_BITS, SdbBits};
use dimrs_coding::{ColorCode, Slot, SlotNumber};
use dimrs_l2::pcch_schedule::INTERLEAVE_BY_CODE;
use dimrs_l2::{PcchChannel, PcchSchedule, SdbType};
use dimrs_phy::prep::{CenterMode, PrepConfig, SymbolRateMode};
use dimrs_phy::slot_sync::slot_rotation;
use dimrs_phy::{FrontEndConfig, SAMPLE_RATE_HZ};
use dimrs_rx::slot_decoder::{SlotChannel, decode_pcch_slot};
use dimrs_rx::{BatchConfig, BatchOutput, BatchReceiver};
use dimrs_tx::{
    InnerPilotPolicy, Modulator, ModulatorConfig, NtuPayload, SlotAssembler, SlotPayload,
};

const SLOTS: usize = 300;
const COLOR_CODE: u8 = 12;
const FIRST_SN: u32 = 1000;
const PCCH_INTERLEAVE: u16 = 6;
const BCCH_INTERLEAVE: u16 = 4;
/// Interleave code of [`PCCH_INTERLEAVE`] and [`BCCH_INTERLEAVE`] (Table 4.2.2.3-1).
const PCCH_INTERLEAVE_CODE: u64 = 5;
const BCCH_INTERLEAVE_CODE: u64 = 3;
/// PTUs per PCCH or TCCH slot.
const PTUS_PER_SLOT: usize = 3;

/// SDB bit positions (STD-32 §4.2.5).
const C_BIT: usize = 0;
const TYPE_START: usize = 1;
const TYPE_BITS: usize = 4;
const PCCH_CODE_START: usize = 5;
const BCCH_CODE_START: usize = 9;
const CODE_BITS: usize = 4;
const FN_START: usize = 13;
const FN_BITS: usize = 8;
const CONSTANT_BIT: usize = 21;
const SN_START: usize = 22;
const SN_BITS: usize = 15;
const PARTIAL_ID_START: usize = 13;
const PARTIAL_ID_BITS: usize = 8;
const UNASSIGNED_TAIL_START: usize = 13;
const UNASSIGNED_TAIL_BITS: usize = 24;
const L3_ID_START: usize = 5;
const L3_ID_BITS: usize = 24;
const TIME_ALIGNMENT_START: usize = 33;
const TIME_ALIGNMENT_BITS: usize = 4;

/// The known cells the receiver's adaptive rule removes from a record when its slot types disagree
/// at positions 49 and 57 of sub-carriers 1 and 2, in the order
/// [`BatchOutput::dropped_reference_cells`] reports them. Sub-carrier 2 position 49 stays: the
/// STD-32 pilot and the code copy are 34° apart there against 180° or more at the other three, and
/// the decision-directed equalizer pulls a disagreement that small back inside the 15° threshold.
const DROPPED_INNER_PILOT_CELLS: [(usize, usize); 3] = [(1, 49), (1, 57), (2, 57)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellContents {
    /// Unassigned slots only.
    ControlOnly,
    /// Single-user traffic on the odd ones, unassigned on the rest.
    WithTraffic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotPlan {
    Pcch(PcchChannel),
    Traffic,
    Unassigned,
}

struct TransmittedSlot {
    sn: SlotNumber,
    scrambled_sdb: SdbBits,
    sdb_type: SdbType,
    /// `None` on a traffic slot, because its NTU holds raw real symbols instead of PTUs.
    pdus: Option<[PtuPdu; PTUS_PER_SLOT]>,
    slot: Slot,
}

fn color_code() -> ColorCode {
    ColorCode::new(COLOR_CODE).expect("color code 12 is in range")
}

fn pcch_channel(sn: SlotNumber) -> Option<PcchChannel> {
    if !sn.get().is_multiple_of(PCCH_INTERLEAVE) {
        return None;
    }
    Some(
        if (sn.get() / PCCH_INTERLEAVE).is_multiple_of(BCCH_INTERLEAVE) {
            PcchChannel::Bcch
        } else {
            PcchChannel::Ccch
        },
    )
}

/// `len` bits of `value` placed at bit `start` of the 37-bit SDB, MSB first.
fn sdb_field(start: usize, len: usize, value: u64) -> u64 {
    let mask = (1u64 << len) - 1;
    (value & mask) << (SDB_INFO_BITS - start - len)
}

fn slot_plan(sn: SlotNumber, contents: CellContents) -> SlotPlan {
    if let Some(channel) = pcch_channel(sn) {
        return SlotPlan::Pcch(channel);
    }
    if contents == CellContents::WithTraffic && !sn.get().is_multiple_of(2) {
        return SlotPlan::Traffic;
    }
    SlotPlan::Unassigned
}

fn sdb_bits(sn: SlotNumber, plan: SlotPlan) -> (SdbType, SdbBits) {
    let interleaves = sdb_field(PCCH_CODE_START, CODE_BITS, PCCH_INTERLEAVE_CODE)
        | sdb_field(BCCH_CODE_START, CODE_BITS, BCCH_INTERLEAVE_CODE);
    let mut value = sdb_field(C_BIT, 1, 1);
    let sdb_type = match plan {
        SlotPlan::Pcch(PcchChannel::Bcch) => {
            value |= interleaves
                | sdb_field(FN_START, FN_BITS, 0)
                | sdb_field(CONSTANT_BIT, 1, 1)
                | sdb_field(SN_START, SN_BITS, u64::from(sn.get()));
            SdbType::Bcch
        }
        SlotPlan::Pcch(PcchChannel::Ccch) => {
            value |= interleaves;
            for p in 0..PTUS_PER_SLOT {
                let partial_id = u64::from(sn.get()).wrapping_mul(7).wrapping_add(p as u64);
                value |= sdb_field(
                    PARTIAL_ID_START + PARTIAL_ID_BITS * p,
                    PARTIAL_ID_BITS,
                    partial_id,
                );
            }
            SdbType::Ccch
        }
        SlotPlan::Traffic => {
            value |= sdb_field(L3_ID_START, L3_ID_BITS, u64::from(sn.get()) * 0x5A3)
                | sdb_field(
                    TIME_ALIGNMENT_START,
                    TIME_ALIGNMENT_BITS,
                    u64::from(sn.get() % 16),
                );
            SdbType::TchSingleUser
        }
        SlotPlan::Unassigned => {
            value |= interleaves
                | sdb_field(
                    UNASSIGNED_TAIL_START,
                    UNASSIGNED_TAIL_BITS,
                    u64::from(sn.get()) * 0x3F5,
                );
            SdbType::Unassigned
        }
    };
    value |= sdb_field(TYPE_START, TYPE_BITS, u64::from(sdb_type.wire()));
    (sdb_type, SdbBits::from_uint(u128::from(value)))
}

fn pdu(sn: SlotNumber, ptu: usize) -> PtuPdu {
    let seed = u128::from(sn.get()) << 8 | ptu as u128;
    PtuPdu::from_uint(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15_1234_5679))
}

fn traffic_real_symbols(sn: SlotNumber) -> [i8; NTU_RS] {
    let levels = [-3i8, -1, 1, 3];
    std::array::from_fn(|i| levels[(i + sn.get() as usize) % levels.len()])
}

fn transmitted_cell(contents: CellContents) -> Vec<TransmittedSlot> {
    let assembler = SlotAssembler::new();
    let cc = color_code();
    let sn0 = SlotNumber::new(FIRST_SN).expect("SN 1000 is in range");
    std::iter::successors(Some(sn0), |sn| Some(sn.wrapping_add(1)))
        .take(SLOTS)
        .map(|sn| {
            let plan = slot_plan(sn, contents);
            let (sdb_type, sdb) = sdb_bits(sn, plan);
            let pdus: Option<[PtuPdu; PTUS_PER_SLOT]> =
                (plan != SlotPlan::Traffic).then(|| std::array::from_fn(|p| pdu(sn, p)));
            let payload = SlotPayload {
                sn,
                color_code: cc,
                sdb,
                // A traffic slot's own steal code reaches the copy at position 49, so vary it.
                steal_code: match plan {
                    SlotPlan::Traffic => StealCode::ALL[(sn.get() % 3) as usize],
                    _ => StealCode::NoSteal,
                },
                ntu: match pdus {
                    Some(pdus) => NtuPayload::DownlinkPtus(pdus),
                    None => NtuPayload::RealSymbols(traffic_real_symbols(sn)),
                },
            };
            TransmittedSlot {
                sn,
                scrambled_sdb: payload.scrambled_sdb(),
                sdb_type,
                pdus,
                slot: assembler.assemble_payload(&payload),
            }
        })
        .collect()
}

fn dropped_cells(out: &BatchOutput) -> Vec<(usize, usize)> {
    out.dropped_reference_cells
        .iter()
        .map(|d| (d.sub, d.pos))
        .collect()
}

fn modulate(slots: &[Slot]) -> (Vec<Complex32>, f32) {
    let mut modulator =
        Modulator::new(ModulatorConfig::default()).expect("the default configuration is valid");
    let mut samples = Vec::new();
    modulator.modulate_record(slots, &mut samples);
    let papr_db = modulator
        .power()
        .papr_db()
        .expect("the record is not silent");
    (samples, papr_db)
}

/// No band search and no symbol-rate measurement, because the modulator is centered at exactly
/// 4000 Bd by construction.
fn receiver() -> BatchReceiver {
    BatchReceiver::new(BatchConfig {
        front_end: FrontEndConfig {
            prep: PrepConfig {
                center: CenterMode::Fixed { offset_hz: 0.0 },
                symbol_rate: SymbolRateMode::Fixed { rate_hz: 4000.0 },
            },
            ..FrontEndConfig::default()
        },
        ..BatchConfig::default()
    })
}

fn receive(samples: &[Complex32]) -> BatchOutput {
    receiver()
        .run(samples, SAMPLE_RATE_HZ)
        .expect("the record is long enough for every front-end stage")
}

fn add_noise(samples: &mut [Complex32], snr_db: f64, seed: u64) {
    let mean_power: f64 =
        samples.iter().map(|s| f64::from(s.norm_sqr())).sum::<f64>() / samples.len() as f64;
    let sigma = (mean_power / 10.0f64.powf(snr_db / 10.0) / 2.0).sqrt();
    let mut rng = Xoshiro(seed | 1);
    for s in samples.iter_mut() {
        let (re, im) = rng.normal_pair();
        *s += Complex32::new((sigma * re) as f32, (sigma * im) as f32);
    }
}

/// xorshift64* with Box-Muller, so the noise is reproducible without a dependency.
struct Xoshiro(u64);

impl Xoshiro {
    fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal_pair(&mut self) -> (f64, f64) {
        let u = self.unit().max(f64::MIN_POSITIVE);
        let r = (-2.0 * u.ln()).sqrt();
        let theta = std::f64::consts::TAU * self.unit();
        (r * theta.cos(), r * theta.sin())
    }
}

/// Every slot decodes with a valid CRC and the exact bits that went in, and the receiver recovers
/// the cell's color code, slot numbering and PCCH placement on its own.
#[test]
fn loopback_decodes_every_slot_descriptor_and_every_control_channel_pdu() {
    let cell = transmitted_cell(CellContents::ControlOnly);
    let slots: Vec<Slot> = cell.iter().map(|t| t.slot).collect();
    let (samples, papr_db) = modulate(&slots);
    let out = receive(&samples);
    let record = &out.record;

    println!(
        "loopback {SLOTS} slots: {} evm={:.2}% papr={papr_db:.2}dB dropped_reference_cells={}",
        record.summary,
        out.data_evm * 100.0,
        out.dropped_reference_cells.len()
    );

    assert_eq!(record.slots.len(), SLOTS);
    assert_eq!(record.color_code, color_code());
    assert_eq!(
        record.slot_numbering.expect("BCCH SDBs carry SN").sn0,
        SlotNumber::new(FIRST_SN).unwrap()
    );
    assert_eq!(
        record.pcch,
        Some(PcchSchedule {
            pcch_interleave: INTERLEAVE_BY_CODE[PCCH_INTERLEAVE_CODE as usize],
            bcch_interleave: INTERLEAVE_BY_CODE[BCCH_INTERLEAVE_CODE as usize],
            offset: 0,
        })
    );
    // The default policy sends code copies in the 250 unassigned slots and STD-32 pilots in the
    // 50 PCCH slots, so the mean of those cells matches neither and the receiver drops them.
    assert_eq!(dropped_cells(&out), DROPPED_INNER_PILOT_CELLS);
    assert_eq!(record.summary.sdb_crc_valid, SLOTS);

    let pcch_slots: Vec<&TransmittedSlot> = cell
        .iter()
        .filter(|t| pcch_channel(t.sn).is_some())
        .collect();
    let bcch_slots = pcch_slots
        .iter()
        .filter(|t| t.sdb_type == SdbType::Bcch)
        .count();
    assert_eq!((pcch_slots.len(), bcch_slots), (50, 13));
    assert_eq!(record.summary.pcch_slots, pcch_slots.len());
    assert_eq!(
        record.summary.ptu_crc_valid,
        pcch_slots.len() * PTUS_PER_SLOT
    );
    assert_eq!(
        record.summary.bcch_ptu_crc_valid,
        bcch_slots * PTUS_PER_SLOT
    );
    assert_eq!(
        record.summary.ccch_ptu_crc_valid,
        (pcch_slots.len() - bcch_slots) * PTUS_PER_SLOT
    );
    for t in SdbType::ALL {
        let want = cell.iter().filter(|s| s.sdb_type == t).count();
        assert_eq!(record.summary.sdb_count(t), want, "SDB {t:?}");
    }

    let mut ptus_checked = 0;
    for (sent, got) in cell.iter().zip(&record.slots) {
        assert_eq!(got.sn, Some(sent.sn));
        assert_eq!(
            got.sdb.expect("every SDB passes CRC-16").bits,
            sent.scrambled_sdb,
            "SDB of SN {}",
            sent.sn
        );
        // Every slot holds three PTUs. The receiver decodes them only where the placement says
        // the PCCH is, so the rest are read here against the same decoder.
        if let SlotChannel::Pcch(p) = got.channel {
            assert_eq!(p.channel, pcch_channel(sent.sn).unwrap());
        }
        let sent_pdus = sent
            .pdus
            .expect("every slot of a control-only cell carries PTUs");
        let pcch = decode_pcch_slot(&got.eq, sent.sn, PcchChannel::Bcch);
        for (p, decoded) in pcch.ptus.iter().enumerate() {
            assert_eq!(
                decoded.expect("every PTU passes CRC-21").bits,
                sent_pdus[p],
                "PTU {p} of SN {}",
                sent.sn
            );
            ptus_checked += 1;
        }
    }
    assert_eq!(ptus_checked, SLOTS * PTUS_PER_SLOT);
}

/// Slot counts of [`CellContents::WithTraffic`]: every sixth slot is PCCH, the odd rest is
/// single-user traffic and the even rest unassigned.
const TRAFFIC_CELL_PCCH_SLOTS: usize = 50;
const TRAFFIC_CELL_TRAFFIC_SLOTS: usize = 150;
const TRAFFIC_CELL_UNASSIGNED_SLOTS: usize = 100;

/// The default inner-pilot policy transmitted and received: a record of unassigned, PCCH and
/// single-user traffic slots, where the two former types disagree about positions 49 and 57 of
/// sub-carriers 1 and 2. Every slot descriptor and every control-channel PDU still comes back
/// bit for bit, on 36 known reference cells instead of 40.
#[test]
fn loopback_decodes_a_mixed_unassigned_pcch_and_traffic_record_under_the_default_policy() {
    let cell = transmitted_cell(CellContents::WithTraffic);
    let slots: Vec<Slot> = cell.iter().map(|t| t.slot).collect();
    let (samples, _) = modulate(&slots);
    let out = receive(&samples);
    let record = &out.record;

    println!(
        "mixed loopback {SLOTS} slots: {} evm={:.2}% dropped_reference_cells={:?}",
        record.summary,
        out.data_evm * 100.0,
        dropped_cells(&out)
    );

    assert_eq!(dropped_cells(&out), DROPPED_INNER_PILOT_CELLS);
    assert_eq!(record.slots.len(), SLOTS);
    assert_eq!(record.color_code, color_code());
    assert_eq!(
        record.slot_numbering.expect("BCCH SDBs carry SN").sn0,
        SlotNumber::new(FIRST_SN).unwrap()
    );
    assert_eq!(
        record.pcch,
        Some(PcchSchedule {
            pcch_interleave: INTERLEAVE_BY_CODE[PCCH_INTERLEAVE_CODE as usize],
            bcch_interleave: INTERLEAVE_BY_CODE[BCCH_INTERLEAVE_CODE as usize],
            offset: 0,
        })
    );

    assert_eq!(record.summary.sdb_crc_valid, SLOTS);
    assert_eq!(
        record.summary.sdb_count(SdbType::Unassigned),
        TRAFFIC_CELL_UNASSIGNED_SLOTS
    );
    assert_eq!(
        record.summary.sdb_count(SdbType::TchSingleUser),
        TRAFFIC_CELL_TRAFFIC_SLOTS
    );
    assert_eq!(record.summary.traffic_slots, TRAFFIC_CELL_TRAFFIC_SLOTS);
    assert_eq!(record.summary.pcch_slots, TRAFFIC_CELL_PCCH_SLOTS);
    assert_eq!(
        record.summary.ptu_crc_valid,
        TRAFFIC_CELL_PCCH_SLOTS * PTUS_PER_SLOT
    );
    for t in SdbType::ALL {
        let want = cell.iter().filter(|s| s.sdb_type == t).count();
        assert_eq!(record.summary.sdb_count(t), want, "SDB {t:?}");
    }

    let mut ptus_checked = 0;
    for (sent, got) in cell.iter().zip(&record.slots) {
        assert_eq!(got.sn, Some(sent.sn));
        assert_eq!(
            got.sdb.expect("every SDB passes CRC-16").bits,
            sent.scrambled_sdb,
            "SDB of SN {}",
            sent.sn
        );
        match (sent.pdus, got.channel) {
            (Some(sent_pdus), _) => {
                let pcch = decode_pcch_slot(&got.eq, sent.sn, PcchChannel::Bcch);
                for (p, decoded) in pcch.ptus.iter().enumerate() {
                    assert_eq!(
                        decoded.expect("every PTU passes CRC-21").bits,
                        sent_pdus[p],
                        "PTU {p} of SN {}",
                        sent.sn
                    );
                    ptus_checked += 1;
                }
            }
            (None, SlotChannel::Traffic) => {}
            (None, channel) => panic!("SN {} decoded as {channel:?}", sent.sn),
        }
    }
    assert_eq!(
        ptus_checked,
        (TRAFFIC_CELL_PCCH_SLOTS + TRAFFIC_CELL_UNASSIGNED_SLOTS) * PTUS_PER_SLOT
    );
    // Sub-carrier 2 position 49 stays a reference cell while 250 of the 300 slots transmit a code
    // copy there, which costs about 3.5 points of data EVM against the control-only record.
    assert!(
        out.data_evm < MIXED_EVM_CEILING,
        "data EVM {:.4}",
        out.data_evm
    );
}

/// Data EVM ceiling of the mixed record, which measures about 6.8 %.
const MIXED_EVM_CEILING: f64 = 0.09;

/// Overriding the policy to STD-32 everywhere, as some networks transmit, leaves the
/// receiver all 40 reference cells on the same record.
#[test]
fn an_all_std32_policy_leaves_every_reference_cell_in_place() {
    let cc = color_code();
    let sn0 = SlotNumber::new(FIRST_SN).expect("SN 1000 is in range");
    let assembler = SlotAssembler::with_policy(InnerPilotPolicy::all_std32());
    let slots: Vec<Slot> = std::iter::successors(Some(sn0), |sn| Some(sn.wrapping_add(1)))
        .take(SLOTS)
        .map(|sn| {
            let plan = slot_plan(sn, CellContents::WithTraffic);
            let (_, sdb) = sdb_bits(sn, plan);
            assembler.assemble_payload(&SlotPayload {
                sn,
                color_code: cc,
                sdb,
                steal_code: StealCode::NoSteal,
                ntu: match plan {
                    SlotPlan::Traffic => NtuPayload::RealSymbols(traffic_real_symbols(sn)),
                    _ => NtuPayload::DownlinkPtus(std::array::from_fn(|p| pdu(sn, p))),
                },
            })
        })
        .collect();
    let (samples, _) = modulate(&slots);
    let out = receive(&samples);
    println!(
        "all-STD-32 policy: {} evm={:.2}%",
        out.record.summary,
        out.data_evm * 100.0
    );
    assert!(
        out.dropped_reference_cells.is_empty(),
        "{:?}",
        dropped_cells(&out)
    );
    assert_eq!(out.record.summary.sdb_crc_valid, SLOTS);
    assert_eq!(
        out.record.summary.ptu_crc_valid,
        TRAFFIC_CELL_PCCH_SLOTS * PTUS_PER_SLOT
    );
}

/// The EVM the receiver measures on our own transmission. The four sub-carriers are 4500 Hz
/// apart and each occupies about 4800 Hz, so they overlap and the matched filter cannot separate
/// them completely. That sets a floor no transmitter change can lower: this chain measures about 3.1 %. Anything above
/// [`EVM_CEILING`] is the modulator, not the channel.
const EVM_CEILING: f64 = 0.04;

#[test]
fn loopback_data_evm_stays_under_the_subcarrier_overlap_floor() {
    let cell = transmitted_cell(CellContents::ControlOnly);
    let slots: Vec<Slot> = cell.iter().map(|t| t.slot).collect();
    let (samples, _) = modulate(&slots);
    let out = receive(&samples);
    println!("clean loopback data EVM {:.3}%", out.data_evm * 100.0);
    assert!(out.data_evm < EVM_CEILING, "data EVM {:.4}", out.data_evm);
}

/// 300 of 300 SDBs decode at 30 dB SNR.
#[test]
fn loopback_decodes_all_slots_at_thirty_decibels_of_noise() {
    let cell = transmitted_cell(CellContents::ControlOnly);
    let slots: Vec<Slot> = cell.iter().map(|t| t.slot).collect();
    let (mut samples, _) = modulate(&slots);
    add_noise(&mut samples, 30.0, 1);
    let out = receive(&samples);
    println!(
        "loopback at 30 dB: {} evm={:.2}%",
        out.record.summary,
        out.data_evm * 100.0
    );
    assert_eq!(out.record.summary.sdb_crc_valid, SLOTS);
    for (sent, got) in cell.iter().zip(&out.record.slots) {
        assert_eq!(got.sdb.unwrap().bits, sent.scrambled_sdb);
    }
    assert_eq!(
        out.record.summary.ptu_crc_valid,
        out.record.summary.pcch_slots * PTUS_PER_SLOT
    );
}

/// Pre-rotating slot m by the rotation a receiver applies to it cancels the modulator's per-slot
/// phase factor, so the waveform is the one a mixer that never restarts would emit. The slot
/// tensor then turns a quarter of a turn per slot, in opposite directions on the inner and outer
/// sub-carriers, which no stage of the receiver can follow: the equalizer loses the constellation
/// and the control channel stops decoding.
///
/// The 56-symbol slot descriptor still mostly survives on its coding margin, so the broken stage
/// is the payload and the measurement that shows it is the EVM.
#[test]
fn removing_the_per_slot_phase_restart_breaks_the_decode() {
    let cell = transmitted_cell(CellContents::ControlOnly);
    let no_restart: Vec<Slot> = cell
        .iter()
        .enumerate()
        .map(|(m, t)| {
            std::array::from_fn(|sub| {
                let rot = slot_rotation(m, sub);
                std::array::from_fn(|pos| t.slot[sub][pos] * rot)
            })
        })
        .collect();
    let (samples, _) = modulate(&no_restart);
    let out = receive(&samples);
    println!(
        "no phase restart: {} evm={:.1}%",
        out.record.summary,
        out.data_evm * 100.0
    );
    let ptus = out.record.summary.pcch_slots * PTUS_PER_SLOT;
    assert!(
        out.record.summary.ptu_crc_valid * 5 < ptus,
        "{}/{ptus} PTUs still decoded without the per-slot phase restart",
        out.record.summary.ptu_crc_valid
    );
    assert!(
        out.data_evm > 10.0 * EVM_CEILING,
        "the equalizer should have lost the constellation, EVM {:.4}",
        out.data_evm
    );
}

/// The modulator interpolates to a radio rate without changing what decodes, which is the path a
/// base station takes.
#[test]
fn loopback_decodes_every_slot_at_a_one_megasample_radio_rate() {
    const RADIO_RATE_HZ: u32 = 1_000_000;
    let cell = transmitted_cell(CellContents::ControlOnly);
    let mut modulator = Modulator::new(ModulatorConfig {
        output_rate_hz: RADIO_RATE_HZ,
        ..ModulatorConfig::default()
    })
    .unwrap();
    let mut samples = Vec::new();
    for t in &cell {
        samples.extend_from_slice(modulator.next_slot(&t.slot));
    }
    samples.extend_from_slice(modulator.flush());

    let out = receiver()
        .run(&samples, RADIO_RATE_HZ)
        .expect("the record is long enough");
    println!(
        "loopback at {RADIO_RATE_HZ} S/s: {} evm={:.2}%",
        out.record.summary,
        out.data_evm * 100.0
    );
    assert_eq!(out.record.summary.sdb_crc_valid, SLOTS);
    assert_eq!(
        out.record.summary.ptu_crc_valid,
        out.record.summary.pcch_slots * PTUS_PER_SLOT
    );
    let first = out
        .record
        .slots
        .iter()
        .find(|s| s.sn == Some(cell[0].sn))
        .expect("SN 1000 is in the record");
    assert_eq!(first.sdb.unwrap().bits, cell[0].scrambled_sdb);
}

/// A real transmitter needs its amplifier backed off by the waveform's peak-to-average ratio, so
/// the modulator measures it as it runs. 300 slots measure about 9.2 dB.
#[test]
fn modulator_reports_its_peak_to_average_ratio() {
    let cell = transmitted_cell(CellContents::ControlOnly);
    let slots: Vec<Slot> = cell.iter().map(|t| t.slot).collect();
    let (_, papr_db) = modulate(&slots);
    println!("papr_db={papr_db:.2}");
    assert!(
        (7.0..11.0).contains(&papr_db),
        "four summed 16QAM sub-carriers should peak 7 to 11 dB above their RMS, got {papr_db:.2}"
    );
}
