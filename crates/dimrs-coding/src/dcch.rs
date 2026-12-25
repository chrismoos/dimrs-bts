//! Downlink DCCH PTU (STD-32 §4.2.4.2 (4), §4.2.6.8).
//!
//! One PTU per slot: 291 PDU bits scrambled with stream(2·SN + 1), CRC-29 over the scrambled bits,
//! 12 flush bits (the m = 4 row of the DCCH / ACCH table), rate-1/2 trellis, 332 RS interleaved
//! into the NTU with k = 2 + (i div 4) + 83·(i mod 4). NTU RS T0, T1, T334, T335 hold the
//! no-steal code (−3), where STD-32 says −1.
//!
//! The PDU is bits 0–2 SAPI, then 36 octets (Layer 2 control, M and length, Layer 3). Layer 2
//! parsing belongs to `dimrs-l2`.

use crate::crc::CrcWidth;
use crate::interleave::{DCCH_PTU_RS, deinterleave_dcch, interleave_dcch};
use crate::maps::{NTU_RS, StealCode};
use crate::rate12_block::{self, DecodedBlock};
use crate::scrambler::scramble_pdu;
use crate::{Bits, CodingError, SlotNumber};

/// PDU bits per DCCH PTU: 51 + 80·(m − 1) with m = 4.
pub const DCCH_PDU_BITS: usize = 291;
pub const DCCH_CRC: CrcWidth = CrcWidth::Crc29;
pub const DCCH_FLUSH_BITS: usize = 12;
pub const DCCH_CODED_BITS: usize = DCCH_PTU_RS;
pub const DCCH_SAPI_BITS: usize = 3;
pub const DCCH_OCTETS: usize = 36;

const _: () = assert!(DCCH_PDU_BITS + DCCH_CRC.bits() + DCCH_FLUSH_BITS == DCCH_CODED_BITS);
const _: () = assert!(DCCH_SAPI_BITS + 8 * DCCH_OCTETS == DCCH_PDU_BITS);

pub type DcchPdu = Bits<DCCH_PDU_BITS>;

/// Viterbi and CRC-29 of the DCCH PTU given in coded order, leaving the PDU scrambled.
///
/// The CRC covers the **scrambled** PDU, so whether a burst holds a well-formed block is
/// answerable without knowing its slot number. Only reading the bits needs the slot number.
pub fn decode_dcch_block(
    rs: &[f32; DCCH_CODED_BITS],
    var: &[f32; DCCH_CODED_BITS],
) -> Result<DecodedBlock<DCCH_PDU_BITS>, CodingError> {
    rate12_block::decode(rs, var, DCCH_CRC)
}

pub fn decode_dcch_ptu(
    rs: &[f32; DCCH_CODED_BITS],
    var: &[f32; DCCH_CODED_BITS],
    sn: SlotNumber,
) -> Result<DecodedBlock<DCCH_PDU_BITS>, CodingError> {
    let mut block = decode_dcch_block(rs, var)?;
    scramble_pdu(&mut block.bits, sn);
    Ok(block)
}

/// Trellis paths CRC-29 may choose among for a block the single-survivor decode fails.
///
/// The false-accept probability of a list of L against an r-bit CRC is about L / 2^r, so CRC-29
/// holds this depth at 1e-6 per block, a thousand times the margin CRC-19 has at the same
/// depth. An uplink basic slot from a handset at the edge of the cell is where the best path is
/// the wrong codeword by a small margin.
pub const DCCH_LIST_LANES: usize = 512;

pub fn decode_dcch_block_list(
    rs: &[f32; DCCH_CODED_BITS],
    var: &[f32; DCCH_CODED_BITS],
    lanes: usize,
) -> Result<DecodedBlock<DCCH_PDU_BITS>, CodingError> {
    rate12_block::decode_list(rs, var, DCCH_CRC, lanes)
}

pub fn decode_dcch_ntu_block_list(
    ntu_rs: &[f32; NTU_RS],
    ntu_var: &[f32; NTU_RS],
    lanes: usize,
) -> Result<DecodedBlock<DCCH_PDU_BITS>, CodingError> {
    decode_dcch_block_list(
        &deinterleave_dcch(ntu_rs),
        &deinterleave_dcch(ntu_var),
        lanes,
    )
}

pub fn decode_dcch_ntu_block(
    ntu_rs: &[f32; NTU_RS],
    ntu_var: &[f32; NTU_RS],
) -> Result<DecodedBlock<DCCH_PDU_BITS>, CodingError> {
    decode_dcch_block(&deinterleave_dcch(ntu_rs), &deinterleave_dcch(ntu_var))
}

pub fn descramble_dcch(pdu: &mut DcchPdu, sn: SlotNumber) {
    scramble_pdu(pdu, sn);
}

pub fn decode_dcch(
    ntu_rs: &[f32; NTU_RS],
    ntu_var: &[f32; NTU_RS],
    sn: SlotNumber,
) -> Result<DecodedBlock<DCCH_PDU_BITS>, CodingError> {
    decode_dcch_ptu(&deinterleave_dcch(ntu_rs), &deinterleave_dcch(ntu_var), sn)
}

pub fn dcch_codeword(pdu: &DcchPdu, sn: SlotNumber) -> Bits<DCCH_CODED_BITS> {
    let mut scrambled = *pdu;
    scramble_pdu(&mut scrambled, sn);
    rate12_block::codeword(&scrambled, DCCH_CRC)
}

pub fn encode_dcch_ntu(pdu: &DcchPdu, sn: SlotNumber) -> [i8; NTU_RS] {
    let coded = crate::trellis::encode(&dcch_codeword(pdu, sn));
    let mut ntu = interleave_dcch(&coded, 0);
    let levels = StealCode::NoSteal.levels();
    for (k, level) in crate::maps::STEAL_CODE_NTU_INDEX.iter().zip(levels) {
        ntu[*k] = level;
    }
    ntu
}

pub fn dcch_sapi(pdu: &DcchPdu) -> u8 {
    pdu.uint(0, DCCH_SAPI_BITS) as u8
}

pub fn dcch_octets(pdu: &DcchPdu) -> [u8; DCCH_OCTETS] {
    let mut out = [0; DCCH_OCTETS];
    pdu.octets_into(DCCH_SAPI_BITS, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dcch_round_trip_through_the_ntu() {
        let sn = SlotNumber::new(13083).unwrap();
        let pdu = DcchPdu::from_fn(|i| (i * 13 + 5) % 7 < 3);
        let ntu = encode_dcch_ntu(&pdu, sn).map(f32::from);
        let decoded = decode_dcch(&ntu, &[0.5; NTU_RS], sn).unwrap();
        assert_eq!(decoded.bits, pdu);
        assert_eq!(decoded.metric, 0.0);
    }

    #[test]
    fn sapi_and_octets_split_the_pdu() {
        let mut pdu = DcchPdu::zeros();
        pdu.set(0, true);
        pdu.set(1, true);
        pdu.set(DCCH_SAPI_BITS, true);
        pdu.set(DCCH_SAPI_BITS + 1, true);
        assert_eq!(dcch_sapi(&pdu), 0b110);
        assert_eq!(dcch_octets(&pdu)[0], 0xC0);
    }
}
