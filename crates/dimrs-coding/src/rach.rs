//! Random-access channel coding, the uplink PCCH and TCCH column of STD-32 Table 4.2.6.8-2.
//!
//! The chain is the downlink PTU chain with different parameters: an 88-bit PDU, scrambled with
//! stream(2·SN + 1), CRC-19 over the scrambled bits, 3 flush bits, the §4.2.6.5 rate-1/2 trellis
//! to 110 real symbols, 6 of them punctured, and the remaining 104 interleaved into the burst's
//! STU with `k = (i div 4) + 26·(i mod 4)`.
//!
//! **SN is the downlink PCCH slot number of the random-access slot**, not a separate uplink
//! number. The CRC covers the scrambled PDU, so a burst can be checked before SN is known and
//! descrambled afterwards: [`decode_rach`] returns the scrambled PDU and [`descramble`] applies
//! the slot number.
//!
//! De-puncturing inserts a real symbol of variance [`PUNCTURED_VARIANCE`] at each punctured
//! index, which zeroes its branch-metric contribution in the soft Viterbi.

use crate::crc::CrcWidth;
use crate::interleave::{UL_PTU_RS, deinterleave_ul_ptu, interleave_ul_ptu};
use crate::rate12_block::{self, DecodedBlock};
use crate::scrambler::scramble_pdu;
use crate::{Bits, CodingError, SlotNumber};

pub const RACH_PDU_BITS: usize = 88;
pub const RACH_PDU_OCTETS: usize = RACH_PDU_BITS / 8;
pub const RACH_CRC: CrcWidth = CrcWidth::Crc19;
pub const RACH_FLUSH_BITS: usize = 3;
/// Trellis input bits, and coded real symbols before puncturing.
pub const RACH_CODED_RS: usize = RACH_PDU_BITS + RACH_CRC.bits() + RACH_FLUSH_BITS;
/// Real symbols per burst after puncturing, one STU.
pub const RACH_STU_RS: usize = UL_PTU_RS;

/// Coded real symbols dropped by the puncture, counted from 0.
pub const RACH_PUNCTURE_INDEX: [usize; 6] = [13, 27, 41, 55, 69, 83];

const _: () = assert!(RACH_CODED_RS - RACH_PUNCTURE_INDEX.len() == RACH_STU_RS);

/// Noise variance given to a punctured real symbol, large enough that its branch metric is zero
/// in `f32`.
pub const PUNCTURED_VARIANCE: f32 = 1e9;

pub type RachPdu = Bits<RACH_PDU_BITS>;

const fn is_punctured(index: usize) -> bool {
    let mut i = 0;
    while i < RACH_PUNCTURE_INDEX.len() {
        if RACH_PUNCTURE_INDEX[i] == index {
            return true;
        }
        i += 1;
    }
    false
}

const KEPT_INDEX: [usize; RACH_STU_RS] = {
    let mut kept = [0usize; RACH_STU_RS];
    let mut i = 0;
    let mut j = 0;
    while i < RACH_CODED_RS {
        if !is_punctured(i) {
            kept[j] = i;
            j += 1;
        }
        i += 1;
    }
    assert!(j == RACH_STU_RS);
    kept
};

pub fn puncture<T: Copy>(coded: &[T; RACH_CODED_RS]) -> [T; RACH_STU_RS] {
    std::array::from_fn(|j| coded[KEPT_INDEX[j]])
}

pub fn depuncture(
    rs: &[f32; RACH_STU_RS],
    var: &[f32; RACH_STU_RS],
) -> ([f32; RACH_CODED_RS], [f32; RACH_CODED_RS]) {
    let mut out_rs = [0.0f32; RACH_CODED_RS];
    let mut out_var = [PUNCTURED_VARIANCE; RACH_CODED_RS];
    for (j, &i) in KEPT_INDEX.iter().enumerate() {
        out_rs[i] = rs[j];
        out_var[i] = var[j];
    }
    (out_rs, out_var)
}

pub fn decode_rach(
    stu_rs: &[f32; RACH_STU_RS],
    stu_var: &[f32; RACH_STU_RS],
) -> Result<DecodedBlock<RACH_PDU_BITS>, CodingError> {
    let coded_rs = deinterleave_ul_ptu(stu_rs);
    let coded_var = deinterleave_ul_ptu(stu_var);
    let (rs, var) = depuncture(&coded_rs, &coded_var);
    rate12_block::decode(&rs, &var, RACH_CRC)
}

/// Paths the list decode of a random-access burst considers.
///
/// The false-accept probability of a list of L against an r-bit CRC is about L / 2^r, so this
/// depth puts CRC-19 at 1e-3 per burst. Only bursts the single-survivor decode already failed
/// reach it, and what they yield is checkable at Layer 3: a false accept gives 88 random bits,
/// not a well-formed Channel Request.
pub const RACH_LIST_LANES: usize = 512;

pub fn decode_rach_list(
    stu_rs: &[f32; RACH_STU_RS],
    stu_var: &[f32; RACH_STU_RS],
    lanes: usize,
) -> Result<DecodedBlock<RACH_PDU_BITS>, CodingError> {
    let coded_rs = deinterleave_ul_ptu(stu_rs);
    let coded_var = deinterleave_ul_ptu(stu_var);
    let (rs, var) = depuncture(&coded_rs, &coded_var);
    rate12_block::decode_list(&rs, &var, RACH_CRC, lanes)
}

/// Applies stream(2·SN + 1) to a random-access PDU. Scrambling is an XOR, so this also
/// descrambles.
pub fn descramble(pdu: &RachPdu, sn: SlotNumber) -> RachPdu {
    let mut out = *pdu;
    scramble_pdu(&mut out, sn);
    out
}

pub fn rach_codeword(pdu: &RachPdu, sn: SlotNumber) -> Bits<RACH_CODED_RS> {
    rate12_block::codeword(&descramble(pdu, sn), RACH_CRC)
}

pub fn encode_rach(pdu: &RachPdu, sn: SlotNumber) -> [i8; RACH_STU_RS] {
    let coded = crate::trellis::encode(&rach_codeword(pdu, sn));
    interleave_ul_ptu(&puncture(&coded))
}

pub fn pdu_octets(pdu: &RachPdu) -> [u8; RACH_PDU_OCTETS] {
    let mut out = [0; RACH_PDU_OCTETS];
    pdu.octets_into(0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Channel Request with setup reason $80 and random reference $6E1394.
    const PDU_OCTETS: [u8; RACH_PDU_OCTETS] = [0x06, 0x39, 0x80, 0x6E, 0x13, 0x94, 0, 0, 0, 0, 0];
    const PDU_SLOT_NUMBER: u32 = 17364;

    fn pdu(octets: [u8; RACH_PDU_OCTETS]) -> RachPdu {
        RachPdu::from_fn(|i| (octets[i / 8] >> (7 - i % 8)) & 1 == 1)
    }

    #[test]
    fn puncture_drops_the_six_listed_indices() {
        let coded: [u16; RACH_CODED_RS] = std::array::from_fn(|i| i as u16);
        let kept = puncture(&coded);
        assert_eq!(kept.len(), RACH_STU_RS);
        for i in RACH_PUNCTURE_INDEX {
            assert!(!kept.contains(&(i as u16)), "index {i} survived");
        }
        assert_eq!(kept[12], 12);
        assert_eq!(kept[13], 14);
    }

    #[test]
    fn depuncture_restores_positions_and_blanks_the_punctured_ones() {
        let rs: [f32; RACH_STU_RS] = std::array::from_fn(|j| j as f32 + 1.0);
        let (out_rs, out_var) = depuncture(&rs, &[0.5; RACH_STU_RS]);
        for i in RACH_PUNCTURE_INDEX {
            assert_eq!(out_rs[i], 0.0);
            assert_eq!(out_var[i], PUNCTURED_VARIANCE);
        }
        assert_eq!(puncture(&out_rs), rs);
        assert_eq!(out_var[0], 0.5);
    }

    #[test]
    fn pdu_round_trips_through_the_whole_chain() {
        let sn = SlotNumber::new(PDU_SLOT_NUMBER).unwrap();
        let plain = pdu(PDU_OCTETS);
        let stu = encode_rach(&plain, sn).map(f32::from);
        let decoded = decode_rach(&stu, &[0.4; RACH_STU_RS]).unwrap();
        assert_eq!(descramble(&decoded.bits, sn), plain);
        assert_eq!(pdu_octets(&descramble(&decoded.bits, sn)), PDU_OCTETS);
        assert!(decoded.metric < 1e-6, "{}", decoded.metric);
    }

    #[test]
    fn a_wrong_slot_number_keeps_the_crc_and_breaks_the_payload() {
        let sn = SlotNumber::new(PDU_SLOT_NUMBER).unwrap();
        let plain = pdu(PDU_OCTETS);
        let stu = encode_rach(&plain, sn).map(f32::from);
        let decoded = decode_rach(&stu, &[0.4; RACH_STU_RS]).unwrap();
        for delta in 1..=4u16 {
            assert_ne!(descramble(&decoded.bits, sn.wrapping_add(delta)), plain);
        }
    }

    fn noisy_stu(plain: &RachPdu, sn: SlotNumber, rms: f32) -> [f32; RACH_STU_RS] {
        let mut stu = encode_rach(plain, sn).map(f32::from);
        let mut x = 0x1234_5678u32;
        for v in stu.iter_mut() {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            *v += rms * ((x >> 16) as f32 / 32_768.0 - 1.0);
        }
        stu
    }

    #[test]
    fn the_trellis_corrects_noise_at_half_a_level_rms() {
        let sn = SlotNumber::new(600).unwrap();
        let plain = pdu([0x06, 0x39, 0x00, 0xAA, 0x55, 0x3C, 0, 0, 0, 0, 0]);
        let stu = noisy_stu(&plain, sn, 0.5);
        let decoded = decode_rach(&stu, &[0.25; RACH_STU_RS]).unwrap();
        assert_eq!(descramble(&decoded.bits, sn), plain);
    }

    #[test]
    fn a_high_variance_weights_a_ruined_symbol_out_of_the_decision() {
        let sn = SlotNumber::new(600).unwrap();
        let plain = pdu([0x06, 0x39, 0x00, 0xAA, 0x55, 0x3C, 0, 0, 0, 0, 0]);
        let mut stu = noisy_stu(&plain, sn, 0.3);
        let mut var = [0.09f32; RACH_STU_RS];
        for k in [7usize, 44, 70] {
            stu[k] = -5.0;
            var[k] = 1e6;
        }
        let decoded = decode_rach(&stu, &var).unwrap();
        assert_eq!(descramble(&decoded.bits, sn), plain);
        assert!(decode_rach(&stu, &[0.09; RACH_STU_RS]).is_err());
    }

    #[test]
    fn noise_on_a_punctured_index_cannot_reach_the_decoder() {
        let sn = SlotNumber::new(42).unwrap();
        let plain = pdu(PDU_OCTETS);
        let stu = encode_rach(&plain, sn).map(f32::from);
        let (rs, var) = depuncture(
            &deinterleave_ul_ptu(&stu),
            &deinterleave_ul_ptu(&[0.4; RACH_STU_RS]),
        );
        let mut spoiled = rs;
        for i in RACH_PUNCTURE_INDEX {
            spoiled[i] = 1e3;
        }
        let a = rate12_block::decode::<RACH_CODED_RS, RACH_PDU_BITS>(&rs, &var, RACH_CRC).unwrap();
        let b =
            rate12_block::decode::<RACH_CODED_RS, RACH_PDU_BITS>(&spoiled, &var, RACH_CRC).unwrap();
        assert_eq!(a.bits, b.bits);
    }
}
