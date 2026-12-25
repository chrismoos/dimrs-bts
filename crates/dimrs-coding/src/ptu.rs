//! Downlink PCCH and TCCH PTUs (STD-32 §4.2.4.2 (2), §4.2.6.8).
//!
//! A PCCH or TCCH slot holds three PTUs in its NTU. Each is an 88-bit PDU scrambled with
//! stream(2·SN + 1), CRC-21 over the scrambled bits, 3 flush bits, rate-1/2 trellis, 112 RS,
//! interleaved into the NTU with k = 112·p + (i div 4) + 28·(i mod 4).
//!
//! Decode: de-interleave, Viterbi, CRC-21, descramble with the slot's SN. The returned PDU is
//! descrambled.

use crate::crc::CrcWidth;
use crate::interleave::{DL_PTU_RS, DL_PTUS_PER_NTU, deinterleave_dl_ptus, interleave_dl_ptus};
use crate::maps::NTU_RS;
use crate::rate12_block::{self, DecodedBlock};
use crate::scrambler::scramble_pdu;
use crate::{Bits, CodingError, SlotNumber};

pub const PTU_PDU_BITS: usize = 88;
pub const PTU_PDU_OCTETS: usize = PTU_PDU_BITS / 8;
pub const PTU_CRC: CrcWidth = CrcWidth::Crc21;
pub const PTU_FLUSH_BITS: usize = 3;
pub const PTU_CODED_BITS: usize = DL_PTU_RS;

const _: () = assert!(PTU_PDU_BITS + PTU_CRC.bits() + PTU_FLUSH_BITS == PTU_CODED_BITS);

pub type PtuPdu = Bits<PTU_PDU_BITS>;

pub fn decode_ptu(
    rs: &[f32; PTU_CODED_BITS],
    var: &[f32; PTU_CODED_BITS],
    sn: SlotNumber,
) -> Result<DecodedBlock<PTU_PDU_BITS>, CodingError> {
    let mut block = rate12_block::decode(rs, var, PTU_CRC)?;
    scramble_pdu(&mut block.bits, sn);
    Ok(block)
}

pub fn decode_dl_ptus(
    ntu_rs: &[f32; NTU_RS],
    ntu_var: &[f32; NTU_RS],
    sn: SlotNumber,
) -> [Result<DecodedBlock<PTU_PDU_BITS>, CodingError>; DL_PTUS_PER_NTU] {
    let rs = deinterleave_dl_ptus(ntu_rs);
    let var = deinterleave_dl_ptus(ntu_var);
    std::array::from_fn(|p| decode_ptu(&rs[p], &var[p], sn))
}

pub fn ptu_codeword(pdu: &PtuPdu, sn: SlotNumber) -> Bits<PTU_CODED_BITS> {
    let mut scrambled = *pdu;
    scramble_pdu(&mut scrambled, sn);
    rate12_block::codeword(&scrambled, PTU_CRC)
}

pub fn encode_dl_ntu(pdus: &[PtuPdu; DL_PTUS_PER_NTU], sn: SlotNumber) -> [i8; NTU_RS] {
    let coded = pdus
        .each_ref()
        .map(|pdu| crate::trellis::encode(&ptu_codeword(pdu, sn)));
    interleave_dl_ptus(&coded)
}

pub fn pdu_octets(pdu: &PtuPdu) -> [u8; PTU_PDU_OCTETS] {
    let mut out = [0; PTU_PDU_OCTETS];
    pdu.octets_into(0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_ptus_round_trip_through_the_ntu() {
        let sn = SlotNumber::new(3666).unwrap();
        let pdus: [PtuPdu; 3] =
            std::array::from_fn(|p| PtuPdu::from_uint(0x07_1112_3456_0000_0000_0000 + p as u128));
        let ntu = encode_dl_ntu(&pdus, sn).map(f32::from);
        let decoded = decode_dl_ptus(&ntu, &[0.4; NTU_RS], sn);
        for (p, d) in decoded.iter().enumerate() {
            assert_eq!(d.as_ref().unwrap().bits, pdus[p]);
        }
    }

    #[test]
    fn wrong_slot_number_still_passes_crc_but_descrambles_differently() {
        let sn = SlotNumber::new(100).unwrap();
        let pdu = PtuPdu::zeros();
        let coded = crate::trellis::encode(&ptu_codeword(&pdu, sn)).map(f32::from);
        let other = decode_ptu(&coded, &[0.4; PTU_CODED_BITS], sn.wrapping_add(1)).unwrap();
        assert_ne!(other.bits, pdu);
    }

    #[test]
    fn octets_are_msb_first() {
        let pdu = PtuPdu::from_uint(0x07_1112_3456_0000_0000_0000);
        assert_eq!(
            pdu_octets(&pdu),
            [0x07, 0x11, 0x12, 0x34, 0x56, 0, 0, 0, 0, 0, 0]
        );
    }
}
