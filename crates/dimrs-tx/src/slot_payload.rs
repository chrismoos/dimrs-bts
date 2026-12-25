//! What one downlink slot holds, and its channel encoding into real symbols
//! (STD-32 §4.2.4–4.2.6).
//!
//! The SDB is scrambled with the slot's SN and color code, then rate-1/2 trellis encoded into the
//! 56 SI-TU real symbols D0..D55 in coded order. The NTU holds one of the channels of
//! [`NtuPayload`], each with its own CRC, scrambling and §4.2.4 interleave. The encoders are
//! `dimrs-coding`'s, so a receiver's decode of the result is the exact inverse.

use dimrs_coding::dcch::{DcchPdu, encode_dcch_ntu};
use dimrs_coding::interleave::DL_PTUS_PER_NTU;
use dimrs_coding::maps::{NTU_RS, SITU_RS, StealCode};
use dimrs_coding::ptu::{PtuPdu, encode_dl_ntu};
use dimrs_coding::sdb::{SdbBits, descramble_sdb, encode_sdb};
use dimrs_coding::{ColorCode, SlotNumber};
use dimrs_l2::SdbType;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NtuPayload {
    /// Three PCCH or TCCH PTUs (STD-32 §4.2.4.2 (2)).
    DownlinkPtus([PtuPdu; DL_PTUS_PER_NTU]),
    /// One DCCH PDU (§4.2.4.2 (3)).
    Dcch(DcchPdu),
    /// Coded real symbols T0..T335 for a channel with no encoder here, already scrambled and
    /// interleaved.
    RealSymbols([i8; NTU_RS]),
}

impl NtuPayload {
    /// The PTU and DCCH payloads are scrambled with `sn`.
    pub fn real_symbols(&self, sn: SlotNumber) -> [i8; NTU_RS] {
        match self {
            Self::DownlinkPtus(pdus) => encode_dl_ntu(pdus, sn),
            Self::Dcch(pdu) => encode_dcch_ntu(pdu, sn),
            Self::RealSymbols(rs) => *rs,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotPayload {
    pub sn: SlotNumber,
    pub color_code: ColorCode,
    /// The 37 SDB information bits before scrambling (STD-32 §4.2.5). Bits 1-4 are the slot's
    /// type, which chooses its inner-pilot form ([`crate::InnerPilotPolicy`]).
    pub sdb: SdbBits,
    /// The steal code of the slot's NTU, which the inner-pilot copy at position 49 repeats where
    /// the policy puts one there. An unassigned slot has no NTU steal code and transmits
    /// [`StealCode::NoSteal`] in the copy.
    pub steal_code: StealCode,
    pub ntu: NtuPayload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotRealSymbols {
    pub color_code: ColorCode,
    /// The slot's SDB type, which chooses its inner-pilot form ([`crate::InnerPilotPolicy`]).
    pub sdb_type: SdbType,
    pub steal_code: StealCode,
    pub situ: [i8; SITU_RS],
    pub ntu: [i8; NTU_RS],
}

impl SlotPayload {
    pub fn encode(&self) -> SlotRealSymbols {
        SlotRealSymbols {
            color_code: self.color_code,
            sdb_type: SdbType::of(&self.sdb),
            steal_code: self.steal_code,
            situ: encode_sdb(&self.scrambled_sdb()),
            ntu: self.ntu.real_symbols(self.sn),
        }
    }

    /// The SDB bits as a receiver recovers them, before it removes the scrambling. The scrambler
    /// is an XOR, so applying and removing it are the same operation.
    pub fn scrambled_sdb(&self) -> SdbBits {
        descramble_sdb(&self.sdb, self.sn, self.color_code)
    }
}

#[cfg(test)]
mod tests {
    use dimrs_coding::dcch::decode_dcch;
    use dimrs_coding::ptu::decode_dl_ptus;
    use dimrs_coding::sdb::decode_sdb;

    use super::*;

    fn payload(ntu: NtuPayload) -> SlotPayload {
        SlotPayload {
            sn: SlotNumber::new(3666).unwrap(),
            color_code: ColorCode::new(12).unwrap(),
            sdb: SdbBits::from_uint(0b1_0001_0101_0011_0100_1010_0110_0101_1100_0011),
            steal_code: StealCode::NoSteal,
            ntu,
        }
    }

    #[test]
    fn coded_situ_symbols_decode_to_the_scrambled_sdb() {
        let p = payload(NtuPayload::RealSymbols([1; NTU_RS]));
        let rs = p.encode().situ.map(f32::from);
        let decoded = decode_sdb(&rs, &[0.2; SITU_RS]).unwrap();
        assert_eq!(decoded.bits, p.scrambled_sdb());
        assert_ne!(p.scrambled_sdb(), p.sdb);
    }

    #[test]
    fn coded_ntu_symbols_decode_to_the_three_ptus() {
        let pdus: [PtuPdu; DL_PTUS_PER_NTU] =
            std::array::from_fn(|i| PtuPdu::from_uint(0x07_1112_3456_5A5A_0000_0000 + i as u128));
        let p = payload(NtuPayload::DownlinkPtus(pdus));
        let rs = p.encode().ntu.map(f32::from);
        let decoded = decode_dl_ptus(&rs, &[0.2; NTU_RS], p.sn);
        for (i, d) in decoded.iter().enumerate() {
            assert_eq!(d.as_ref().unwrap().bits, pdus[i]);
        }
    }

    #[test]
    fn coded_ntu_symbols_decode_to_the_dcch_pdu() {
        let pdu = DcchPdu::from_fn(|i| i % 5 == 1);
        let p = payload(NtuPayload::Dcch(pdu));
        let rs = p.encode().ntu.map(f32::from);
        assert_eq!(decode_dcch(&rs, &[0.2; NTU_RS], p.sn).unwrap().bits, pdu);
    }

    #[test]
    fn encoding_carries_the_slot_type_and_steal_code_to_the_assembler() {
        let p = SlotPayload {
            steal_code: StealCode::StolenMoreFollow,
            ..payload(NtuPayload::RealSymbols([1; NTU_RS]))
        };
        let rs = p.encode();
        assert_eq!(rs.sdb_type, SdbType::Bcch);
        assert_eq!(rs.steal_code, StealCode::StolenMoreFollow);
        assert_eq!(rs.color_code, p.color_code);
    }

    #[test]
    fn raw_real_symbols_pass_through_unchanged() {
        let rs: [i8; NTU_RS] = std::array::from_fn(|i| [-3i8, -1, 1, 3][i % 4]);
        let p = payload(NtuPayload::RealSymbols(rs));
        assert_eq!(p.encode().ntu, rs);
    }
}
