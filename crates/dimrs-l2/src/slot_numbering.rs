//! Slot numbering from BCCH SDBs (STD-32 §4.2.5.2).
//!
//! A BCCH SDB (C = 1, type $1) includes the slot number in bits 22–36, scrambled with the color
//! code stream s2 only, so it reads before SN is known. Every CRC-valid BCCH SDB at slot index
//! `i` votes for `SN₀ = (SN − i) mod 30240`, and the most common value wins (ties to the first
//! seen).

use dimrs_coding::scrambler::Lcg;
use dimrs_coding::sdb::{SDB_TYPE_BCCH, SdbBits, sdb_type};
use dimrs_coding::{ColorCode, SlotNumber};

use crate::vote::most_common;

pub const SDB_C_BIT: usize = 0;

pub const SN_FIELD_START: usize = 22;

pub const SN_FIELD_BITS: usize = 15;

pub fn has_pcch_bit(sdb: &SdbBits) -> bool {
    sdb[SDB_C_BIT] == 1
}

/// The SN field of a raw (still scrambled) BCCH SDB, or `None` for any other SDB. The field is
/// 15 bits wide, so a corrupted value can exceed the SN range.
pub fn bcch_sn_field(raw: &SdbBits, cc: ColorCode) -> Option<u16> {
    if !has_pcch_bit(raw) || sdb_type(raw) != SDB_TYPE_BCCH {
        return None;
    }
    let s2: SdbBits = Lcg::bits(cc.scrambler_seed());
    let field = raw.uint(SN_FIELD_START, SN_FIELD_BITS) ^ s2.uint(SN_FIELD_START, SN_FIELD_BITS);
    Some(field as u16)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotNumbering {
    pub sn0: SlotNumber,
    pub votes: usize,
}

impl SlotNumbering {
    /// Vote over CRC-valid raw SDBs given with their slot index. `None` when no BCCH SDB is
    /// among them.
    pub fn from_sdbs<'a>(
        sdbs: impl IntoIterator<Item = (usize, &'a SdbBits)>,
        cc: ColorCode,
    ) -> Option<Self> {
        let count = u64::from(SlotNumber::COUNT);
        let candidates = sdbs.into_iter().filter_map(|(i, raw)| {
            let sn = u64::from(bcch_sn_field(raw, cc)?);
            Some(((sn + count - i as u64 % count) % count) as u32)
        });
        let (sn0, votes) = most_common(candidates)?;
        Some(Self {
            sn0: SlotNumber::new(sn0).expect("reduced modulo SlotNumber::COUNT"),
            votes,
        })
    }

    pub fn sn(&self, slot_index: usize) -> SlotNumber {
        let count = usize::from(SlotNumber::COUNT);
        self.sn0.wrapping_add((slot_index % count) as u16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::sdb::descramble_sdb;

    fn bcch_sdb(sn: SlotNumber, cc: ColorCode) -> SdbBits {
        let mut plain = SdbBits::zeros();
        plain.set(SDB_C_BIT, true);
        plain.set(4, true);
        plain.set(21, true);
        for b in 0..SN_FIELD_BITS {
            plain.set(
                SN_FIELD_START + b,
                (sn.get() >> (SN_FIELD_BITS - 1 - b)) & 1 == 1,
            );
        }
        descramble_sdb(&plain, sn, cc)
    }

    #[test]
    fn bcch_sdbs_vote_for_the_first_slot_number() {
        let cc = ColorCode::new(4).unwrap();
        let sn0 = SlotNumber::new(30_238).unwrap();
        let sdbs: Vec<(usize, SdbBits)> = [0usize, 5, 24]
            .iter()
            .map(|&i| (i, bcch_sdb(sn0.wrapping_add(i as u16), cc)))
            .collect();
        let numbering = SlotNumbering::from_sdbs(sdbs.iter().map(|(i, b)| (*i, b)), cc).unwrap();
        assert_eq!(numbering.sn0, sn0);
        assert_eq!(numbering.votes, 3);
        assert_eq!(numbering.sn(3).get(), 1);
    }

    #[test]
    fn non_bcch_sdbs_do_not_vote() {
        let cc = ColorCode::new(4).unwrap();
        let other = SdbBits::from_uint(0b0_1010 << 32);
        assert_eq!(bcch_sn_field(&other, cc), None);
        assert_eq!(SlotNumbering::from_sdbs([(0, &other)], cc), None);
    }
}
