//! Scrambler (STD-32 §4.2.6.3).
//!
//! The scrambling string is a linear congruential generator: x₀ = seed, then repeatedly
//! x ← x·21851 mod 65536, each new x appended as 16 bits MSB first. x₀ itself is not emitted, so
//! the first 16 bits are (seed·21851) mod 65536. Stream bit
//! j is XORed onto PDU bit j. Scrambling is an XOR, so the same call descrambles.
//!
//! | PDU | Bits scrambled |
//! |---|---|
//! | SDB types $1 (BCCH) and $3 (TCCH) | 5–20 with s1 ⊕ s2, 22–36 with s2 only. Bits 0–4 and 21 clear |
//! | Every other SDB type | 5–36 with s1 ⊕ s2 |
//! | PCCH, TCCH, DCCH PDUs | all n bits with stream(2·SN + 1) |
//!
//! with s1 = stream(2·SN + 1) and s2 = stream(2·CC + 1), both indexed by SDB bit position. Since
//! the SN field of a BCCH SDB uses s2 only, it reads without knowing SN.

use crate::sdb::{SDB_TYPE_BCCH, SDB_TYPE_TCCH, SdbBits, sdb_type};
use crate::{Bits, ColorCode, SlotNumber};

/// LCG multiplier (STD-32 §4.2.6.3).
pub const LCG_MULTIPLIER: u16 = 21851;

const LCG_WORD_BITS: u8 = 16;

/// SDB bits 5..=36 hold the scrambled payload. Bits 0–4 (C and type) are clear.
const SDB_PAYLOAD_START: usize = 5;
/// In BCCH and TCCH SDBs, bit 21 (constant 1) is clear and bits 22–36 (SN) use s2 only.
const SDB_SPLIT_CLEAR_BIT: usize = 21;

#[derive(Debug, Clone)]
pub struct Lcg {
    state: u16,
    bits_left: u8,
}

impl Lcg {
    pub const fn new(seed: u16) -> Self {
        Self {
            state: seed,
            bits_left: 0,
        }
    }

    pub fn bits<const N: usize>(seed: u16) -> Bits<N> {
        let mut lcg = Self::new(seed);
        Bits::from_fn(|_| lcg.next_bit() == 1)
    }

    pub fn next_bit(&mut self) -> u8 {
        if self.bits_left == 0 {
            self.state = self.state.wrapping_mul(LCG_MULTIPLIER);
            self.bits_left = LCG_WORD_BITS;
        }
        self.bits_left -= 1;
        ((self.state >> self.bits_left) & 1) as u8
    }
}

impl Iterator for Lcg {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        Some(self.next_bit())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SdbScrambling {
    Split,
    Full,
}

impl SdbScrambling {
    /// The type nibble (SDB bits 1–4) is never scrambled, so this works on either side.
    pub fn for_sdb(bits: &SdbBits) -> Self {
        match sdb_type(bits) {
            SDB_TYPE_BCCH | SDB_TYPE_TCCH => Self::Split,
            _ => Self::Full,
        }
    }
}

pub fn scramble_sdb(bits: &mut SdbBits, sn: SlotNumber, cc: ColorCode) {
    let s1: SdbBits = Lcg::bits(sn.scrambler_seed());
    let s2: SdbBits = Lcg::bits(cc.scrambler_seed());
    let split = SdbScrambling::for_sdb(bits) == SdbScrambling::Split;
    for j in SDB_PAYLOAD_START..SdbBits::LEN {
        let key = match (split, j) {
            (true, SDB_SPLIT_CLEAR_BIT) => 0,
            (true, j) if j > SDB_SPLIT_CLEAR_BIT => s2[j],
            _ => s1[j] ^ s2[j],
        };
        if key == 1 {
            bits.flip(j);
        }
    }
}

/// Scrambles or descrambles a PCCH, TCCH or DCCH PDU in place with stream(2·SN + 1), where SN is
/// the slot that holds the PDU.
pub fn scramble_pdu<const N: usize>(bits: &mut Bits<N>, sn: SlotNumber) {
    let mut lcg = Lcg::new(sn.scrambler_seed());
    for j in 0..N {
        if lcg.next_bit() == 1 {
            bits.flip(j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_is_not_emitted() {
        let first: Bits<16> = Lcg::bits(1);
        assert_eq!(first.uint(0, 16), u64::from(LCG_MULTIPLIER));
    }

    #[test]
    fn stream_for_seed_25_matches_the_expected_bits() {
        let s: Bits<64> = Lcg::bits(25);
        assert_eq!(
            s.to_string(),
            "0101010111100011111001101011000111000101111010110110000110001001"
        );
    }

    #[test]
    fn sdb_scrambling_is_an_involution_and_keeps_header_bits() {
        let sn = SlotNumber::new(2472).unwrap();
        let cc = ColorCode::new(12).unwrap();
        for ty in 0..16u128 {
            let original = SdbBits::from_uint((1 << 36) | (ty << 32) | 0x1234_5678);
            let mut b = original;
            scramble_sdb(&mut b, sn, cc);
            assert_eq!(b.uint(0, 5), original.uint(0, 5));
            assert_ne!(b, original);
            scramble_sdb(&mut b, sn, cc);
            assert_eq!(b, original);
        }
    }

    #[test]
    fn bcch_sdb_sn_field_does_not_depend_on_sn() {
        let cc = ColorCode::new(12).unwrap();
        let mut a = SdbBits::from_uint(u128::from(SDB_TYPE_BCCH) << 32);
        let mut b = a;
        scramble_sdb(&mut a, SlotNumber::new(10).unwrap(), cc);
        scramble_sdb(&mut b, SlotNumber::new(20000).unwrap(), cc);
        assert_eq!(a.uint(21, 16), b.uint(21, 16));
        assert_ne!(a.uint(5, 16), b.uint(5, 16));
    }
}
