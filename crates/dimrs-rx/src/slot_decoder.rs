//! Per-slot channel decoding of equalized slots.
//!
//! 1. SDB: Viterbi and CRC-16 on the 56 SI-TU real symbols of every slot.
//! 2. Color code: unless configured, the sign of CC0..CC3 of the 1/nvar-weighted mean slot
//!    (first copy).
//! 3. Slot numbering from the CRC-valid BCCH SDBs (or as configured), then the typed SDB fields
//!    of every CRC-valid SDB and the PCCH placement from the C = 1 BCCH and CCCH SDBs.
//! 4. The NTU, by slot:
//!
//!    | Slot | NTU decode |
//!    |---|---|
//!    | PCCH slot (from the placement) | three 112-RS PTUs, CRC-21, descrambled with SN |
//!    | SDB $3 TCCH | three 112-RS PTUs in the PCCH format |
//!    | SDB $4 DCCH | one 332-RS PTU, CRC-29, descrambled with SN |
//!    | SDB failed, and the latest CRC-valid SDB on the same 12-slot channel was $4 | DCCH, as above |
//!    | SDB $8 or $9 | traffic, counted only |
//!
//! The DCCH runs on interleave-12 channels. A slot with a failed SDB is still tried
//! as DCCH when its channel held a DCCH SDB within the last [`DCCH_LOOKBACK_SLOTS`]. CRC-29
//! makes a false pass on any other slot negligible, so this only decides where to spend the
//! Viterbi.
//!
//! Nothing past step 2 runs until SN is known, so a carrier without a BCCH needs the slot
//! numbering of its control carrier ([`SlotNumberingSource::Known`]).

use num_complex::Complex64;
use serde::Serialize;

use dimrs_coding::dcch::{DCCH_PDU_BITS, decode_dcch};
use dimrs_coding::interleave::DL_PTUS_PER_NTU;
use dimrs_coding::maps::{
    COLOR_CODE_CELLS, NTU_CELLS, color_code_copies, real_symbol_vars, real_symbols,
};
use dimrs_coding::ptu::{PTU_PDU_BITS, decode_dl_ptus};
use dimrs_coding::sdb::{SDB_INFO_BITS, decode_sdb_slot, descramble_sdb};
use dimrs_coding::{ColorCode, DecodedBlock, SlotNumber};
use dimrs_l2::{PcchChannel, PcchSchedule, Sdb, SdbType, SlotNumbering};
use dimrs_phy::{EqSlot, SLOT_SYMBOLS, SUBCARRIERS, Slot};

use crate::layer2::{Layer2Decoder, Layer2Event, Layer2Summary};

/// DCCH channel interleave on US iDEN, as used by the Immediate Assignment channel identifiers $6n.
pub const DCCH_INTERLEAVE: usize = 12;

/// How far back a failed-SDB slot looks for a DCCH SDB on its channel, slots.
pub const DCCH_LOOKBACK_SLOTS: usize = 133;

pub type DlPtus = [Option<DecodedBlock<PTU_PDU_BITS>>; DL_PTUS_PER_NTU];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PcchSlot {
    pub channel: PcchChannel,
    /// Descrambled PDU per PTU, `None` where CRC-21 failed.
    pub ptus: DlPtus,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SlotChannel {
    Undecoded,
    Pcch(PcchSlot),
    /// TCCH PTUs, descrambled, `None` where CRC-21 failed.
    Tcch(DlPtus),
    /// DCCH PDU, descrambled, `None` where CRC-29 failed.
    Dcch(Option<DecodedBlock<DCCH_PDU_BITS>>),
    Traffic,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedSlot {
    pub index: usize,
    pub sn: Option<SlotNumber>,
    /// Raw (scrambled) SDB bits, `None` where CRC-16 failed.
    pub sdb: Option<DecodedBlock<SDB_INFO_BITS>>,
    /// Typed SDB fields, when the SDB passed and SN is known.
    pub sdb_fields: Option<Sdb>,
    pub channel: SlotChannel,
    pub eq: EqSlot,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlotNumberingSource {
    #[default]
    FromBcch,
    Known {
        sn0: SlotNumber,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DecodeSummary {
    pub slots: usize,
    pub sdb_crc_valid: usize,
    pub sdb_by_type: [usize; 16],
    pub pcch_slots: usize,
    pub ptus: usize,
    pub ptu_crc_valid: usize,
    pub bcch_ptus: usize,
    pub bcch_ptu_crc_valid: usize,
    pub ccch_ptus: usize,
    pub ccch_ptu_crc_valid: usize,
    pub tcch_slots: usize,
    pub tcch_ptus: usize,
    pub tcch_ptu_crc_valid: usize,
    pub dcch_attempts: usize,
    pub dcch_crc_valid: usize,
    pub traffic_slots: usize,
}

impl DecodeSummary {
    pub fn sdb_count(&self, sdb_type: SdbType) -> usize {
        self.sdb_by_type[usize::from(sdb_type.wire())]
    }

    fn add(&mut self, slot: &DecodedSlot) {
        if let Some(sdb) = slot.sdb {
            self.sdb_crc_valid += 1;
            self.sdb_by_type[usize::from(SdbType::of(&sdb.bits).wire())] += 1;
        }
        match &slot.channel {
            SlotChannel::Undecoded => {}
            SlotChannel::Pcch(p) => {
                let valid = p.ptus.iter().flatten().count();
                self.pcch_slots += 1;
                self.ptus += DL_PTUS_PER_NTU;
                self.ptu_crc_valid += valid;
                let (total, ok) = match p.channel {
                    PcchChannel::Bcch => (&mut self.bcch_ptus, &mut self.bcch_ptu_crc_valid),
                    PcchChannel::Ccch => (&mut self.ccch_ptus, &mut self.ccch_ptu_crc_valid),
                };
                *total += DL_PTUS_PER_NTU;
                *ok += valid;
            }
            SlotChannel::Tcch(ptus) => {
                self.tcch_slots += 1;
                self.tcch_ptus += DL_PTUS_PER_NTU;
                self.tcch_ptu_crc_valid += ptus.iter().flatten().count();
            }
            SlotChannel::Dcch(block) => {
                self.dcch_attempts += 1;
                self.dcch_crc_valid += usize::from(block.is_some());
            }
            SlotChannel::Traffic => self.traffic_slots += 1,
        }
    }
}

impl std::fmt::Display for DecodeSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "slots={} sdb_crc_valid={}/{} pcch_slots={} ptu_crc_valid={}/{} \
             bcch_ptu={}/{} ccch_ptu={}/{} tcch_slots={} tcch_ptu={}/{} dcch_crc_valid={}/{} \
             traffic_slots={}",
            self.slots,
            self.sdb_crc_valid,
            self.slots,
            self.pcch_slots,
            self.ptu_crc_valid,
            self.ptus,
            self.bcch_ptu_crc_valid,
            self.bcch_ptus,
            self.ccch_ptu_crc_valid,
            self.ccch_ptus,
            self.tcch_slots,
            self.tcch_ptu_crc_valid,
            self.tcch_ptus,
            self.dcch_crc_valid,
            self.dcch_attempts,
            self.traffic_slots
        )
    }
}

#[derive(Clone, Debug)]
pub struct DecodedRecord {
    pub color_code: ColorCode,
    pub slot_numbering: Option<SlotNumbering>,
    pub pcch: Option<PcchSchedule>,
    pub slots: Vec<DecodedSlot>,
    pub summary: DecodeSummary,
    pub events: Vec<Layer2Event>,
    pub layer2: Layer2Summary,
}

pub fn estimate_color_code(slots: &[EqSlot]) -> ColorCode {
    let mut num = [[Complex64::new(0.0, 0.0); SLOT_SYMBOLS]; SUBCARRIERS];
    let mut den = [[0.0f64; SLOT_SYMBOLS]; SUBCARRIERS];
    for s in slots {
        for k in 0..SUBCARRIERS {
            for p in 0..SLOT_SYMBOLS {
                let w = 1.0 / f64::from(s.nvar[k][p].max(dimrs_coding::trellis::VAR_FLOOR));
                let v = s.symbols[k][p];
                num[k][p] += Complex64::new(f64::from(v.re), f64::from(v.im)) * w;
                den[k][p] += w;
            }
        }
    }
    let mean: Slot = std::array::from_fn(|k| {
        std::array::from_fn(|p| {
            let m = num[k][p] / den[k][p];
            num_complex::Complex32::new(m.re as f32, m.im as f32)
        })
    });
    color_code_copies(&real_symbols(&mean, &COLOR_CODE_CELLS))[0]
}

pub fn decode_record(
    slots: Vec<EqSlot>,
    color_code: Option<ColorCode>,
    numbering_source: SlotNumberingSource,
) -> DecodedRecord {
    let color_code = color_code.unwrap_or_else(|| estimate_color_code(&slots));
    let sdbs: Vec<Option<DecodedBlock<SDB_INFO_BITS>>> = slots
        .iter()
        .map(|s| decode_sdb_slot(&s.symbols, &s.nvar).ok())
        .collect();
    let slot_numbering = match numbering_source {
        SlotNumberingSource::FromBcch => SlotNumbering::from_sdbs(
            sdbs.iter()
                .enumerate()
                .filter_map(|(i, d)| Some((i, &d.as_ref()?.bits))),
            color_code,
        ),
        SlotNumberingSource::Known { sn0 } => Some(SlotNumbering { sn0, votes: 0 }),
    };
    let fields: Vec<Option<Sdb>> = sdbs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let sn = slot_numbering?.sn(i);
            Some(Sdb::from_descrambled(&descramble_sdb(
                &d.as_ref()?.bits,
                sn,
                color_code,
            )))
        })
        .collect();
    let pcch = slot_numbering.and_then(|numbering| {
        let descrambled: Vec<(SlotNumber, _)> = sdbs
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                let sn = numbering.sn(i);
                Some((sn, descramble_sdb(&d.as_ref()?.bits, sn, color_code)))
            })
            .collect();
        PcchSchedule::from_sdbs(descrambled.iter().map(|(sn, b)| (*sn, b)))
    });

    let mut summary = DecodeSummary {
        slots: slots.len(),
        ..DecodeSummary::default()
    };
    let mut layer2 = Layer2Decoder::new();
    let mut events = Vec::new();
    let mut decoded = Vec::with_capacity(slots.len());
    for (index, eq) in slots.into_iter().enumerate() {
        let sn = slot_numbering.map(|n| n.sn(index));
        let channel = match sn {
            Some(sn) => decode_ntu(&eq, sn, pcch, &fields, index),
            None => SlotChannel::Undecoded,
        };
        let slot = DecodedSlot {
            index,
            sn,
            sdb: sdbs[index],
            sdb_fields: fields[index],
            channel,
            eq,
        };
        summary.add(&slot);
        layer2.push(&slot, &mut events);
        decoded.push(slot);
    }
    DecodedRecord {
        color_code,
        slot_numbering,
        pcch,
        slots: decoded,
        summary,
        events,
        layer2: layer2.into_summary(),
    }
}

fn ntu_plan(
    sn: SlotNumber,
    pcch: Option<PcchSchedule>,
    fields: &[Option<Sdb>],
    index: usize,
) -> NtuPlan {
    if let Some(channel) = pcch.and_then(|p| p.channel(sn)) {
        return NtuPlan::Pcch(channel);
    }
    match fields[index].map(|f| f.sdb_type()) {
        Some(SdbType::Tcch) => NtuPlan::Tcch,
        Some(SdbType::Dcch) => NtuPlan::Dcch,
        Some(SdbType::TchMultiUser | SdbType::TchSingleUser) => NtuPlan::Traffic,
        Some(_) => NtuPlan::None,
        None if dcch_channel_active(fields, index) => NtuPlan::Dcch,
        None => NtuPlan::None,
    }
}

enum NtuPlan {
    Pcch(PcchChannel),
    Tcch,
    Dcch,
    Traffic,
    None,
}

fn dcch_channel_active(fields: &[Option<Sdb>], index: usize) -> bool {
    (1..=DCCH_LOOKBACK_SLOTS / DCCH_INTERLEAVE)
        .map_while(|k| index.checked_sub(k * DCCH_INTERLEAVE))
        .find_map(|j| fields[j])
        .is_some_and(|f| f.sdb_type() == SdbType::Dcch)
}

fn decode_ntu(
    eq: &EqSlot,
    sn: SlotNumber,
    pcch: Option<PcchSchedule>,
    fields: &[Option<Sdb>],
    index: usize,
) -> SlotChannel {
    match ntu_plan(sn, pcch, fields, index) {
        NtuPlan::Pcch(channel) => SlotChannel::Pcch(decode_pcch_slot(eq, sn, channel)),
        NtuPlan::Tcch => SlotChannel::Tcch(decode_dl_ptus_slot(eq, sn)),
        NtuPlan::Dcch => {
            let rs = real_symbols(&eq.symbols, &NTU_CELLS);
            let var = real_symbol_vars(&eq.nvar, &NTU_CELLS);
            SlotChannel::Dcch(decode_dcch(&rs, &var, sn).ok())
        }
        NtuPlan::Traffic => SlotChannel::Traffic,
        NtuPlan::None => SlotChannel::Undecoded,
    }
}

fn decode_dl_ptus_slot(eq: &EqSlot, sn: SlotNumber) -> DlPtus {
    let rs = real_symbols(&eq.symbols, &NTU_CELLS);
    let var = real_symbol_vars(&eq.nvar, &NTU_CELLS);
    decode_dl_ptus(&rs, &var, sn).map(Result::ok)
}

pub fn decode_pcch_slot(eq: &EqSlot, sn: SlotNumber, channel: PcchChannel) -> PcchSlot {
    PcchSlot {
        channel,
        ptus: decode_dl_ptus_slot(eq, sn),
    }
}
