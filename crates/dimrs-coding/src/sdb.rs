//! Slot Descriptor Block on the SICH (STD-32 §4.2.5, §4.2.6.8).
//!
//! Every downlink slot has one SDB: 37 information bits, CRC-16, 3 flush bits, rate-1/2
//! trellis, 56 RS in the SI-TU in coded order. Bit 0 is C (1 when the carrier holds the PCCH),
//! bits 1–4 the SDB type, and bits 5–36 the scrambled payload.
//!
//! The decoder returns the raw (still scrambled) 37 bits, since descrambling needs SN and the
//! receiver may not know SN yet. [`descramble_sdb`] undoes it once SN and CC are known.

use crate::crc::CrcWidth;
use crate::maps::{SITU_CELLS, SITU_RS, Slot, SlotNoiseVar, real_symbol_vars, real_symbols};
use crate::rate12_block::{self, DecodedBlock};
use crate::scrambler::scramble_sdb;
use crate::{Bits, CodingError, ColorCode, SlotNumber};

pub const SDB_INFO_BITS: usize = 37;
pub const SDB_CRC: CrcWidth = CrcWidth::Crc16;
pub const SDB_FLUSH_BITS: usize = 3;
pub const SDB_CODED_BITS: usize = SITU_RS;

const _: () = assert!(SDB_INFO_BITS + SDB_CRC.bits() + SDB_FLUSH_BITS == SDB_CODED_BITS);

pub type SdbBits = Bits<SDB_INFO_BITS>;

/// SDB type $1, BCCH (STD-32 §4.2.5.2).
pub const SDB_TYPE_BCCH: u8 = 0b0001;
/// SDB type $3, TCCH (STD-32 §4.2.5.4).
pub const SDB_TYPE_TCCH: u8 = 0b0011;

/// First bit of the SDB type nibble (bit 1 of the PDU figure).
pub const SDB_TYPE_START: usize = 1;
pub const SDB_TYPE_BITS: usize = 4;

/// The SDB type nibble, bits 1–4. It is never scrambled.
pub fn sdb_type(bits: &SdbBits) -> u8 {
    bits.uint(SDB_TYPE_START, SDB_TYPE_BITS) as u8
}

pub fn decode_sdb(
    rs: &[f32; SDB_CODED_BITS],
    var: &[f32; SDB_CODED_BITS],
) -> Result<DecodedBlock<SDB_INFO_BITS>, CodingError> {
    rate12_block::decode(rs, var, SDB_CRC)
}

pub fn decode_sdb_slot(
    slot: &Slot,
    nvar: &SlotNoiseVar,
) -> Result<DecodedBlock<SDB_INFO_BITS>, CodingError> {
    decode_sdb(
        &real_symbols(slot, &SITU_CELLS),
        &real_symbol_vars(nvar, &SITU_CELLS),
    )
}

/// The SDB with its scrambling removed (or applied: the operation is its own inverse).
pub fn descramble_sdb(bits: &SdbBits, sn: SlotNumber, cc: ColorCode) -> SdbBits {
    let mut out = *bits;
    scramble_sdb(&mut out, sn, cc);
    out
}

pub fn sdb_codeword(scrambled: &SdbBits) -> Bits<SDB_CODED_BITS> {
    rate12_block::codeword(scrambled, SDB_CRC)
}

pub fn encode_sdb(scrambled: &SdbBits) -> [i8; SDB_CODED_BITS] {
    rate12_block::encode(scrambled, SDB_CRC)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_round_trip() {
        let sn = SlotNumber::new(3666).unwrap();
        let cc = ColorCode::new(12).unwrap();
        let fields = SdbBits::from_uint(0b1_0010_0101_0011_0100_1010_0000_0000_0000_0000);
        let scrambled = descramble_sdb(&fields, sn, cc);
        let rs = encode_sdb(&scrambled).map(f32::from);
        let decoded = decode_sdb(&rs, &[0.3; SDB_CODED_BITS]).unwrap();
        assert_eq!(decoded.bits, scrambled);
        assert_eq!(descramble_sdb(&decoded.bits, sn, cc), fields);
    }

    #[test]
    fn corrupted_crc_is_reported() {
        let bits = SdbBits::from_uint(0x15_5555_5555);
        let mut codeword = sdb_codeword(&bits);
        codeword.flip(SDB_INFO_BITS + 2);
        let rs = crate::trellis::encode(&codeword).map(f32::from);
        assert!(matches!(
            decode_sdb(&rs, &[0.3; SDB_CODED_BITS]),
            Err(CodingError::CrcMismatch {
                width: CrcWidth::Crc16,
                ..
            })
        ));
    }

    #[test]
    fn non_finite_input_is_rejected() {
        let mut var = [1.0; SDB_CODED_BITS];
        var[9] = f32::NAN;
        assert_eq!(
            decode_sdb(&[0.0; SDB_CODED_BITS], &var),
            Err(CodingError::NonFiniteInput { index: 9 })
        );
    }

    #[test]
    fn type_nibble_reads_bits_1_to_4() {
        let bits = SdbBits::from_uint(0b1_0011 << 32);
        assert_eq!(sdb_type(&bits), SDB_TYPE_TCCH);
    }
}
