//! PCCH placement (STD-32 §4.2.3.2).
//!
//! The control carrier's BCCH ($1) and CCCH ($2) SDBs, with C = 1, include the PCCH_Interleave and
//! BCCH_Interleave codes in bits 5–8 and 9–12. The schedule takes the most common pair over those
//! SDBs, and the most common `SN mod PCCH_Interleave` over the same slots as the offset (ties to
//! the first seen). PCCH slots are those with `SN mod PCCH_Interleave = offset`. Within them,
//! `PCCH_SN = (SN div PCCH_Interleave) mod BCCH_Interleave` is 0 for the BCCH and non-zero for
//! the CCCH.

use dimrs_coding::SlotNumber;
use dimrs_coding::sdb::{SdbBits, sdb_type};

use crate::L2Error;
use crate::slot_numbering::has_pcch_bit;
use crate::vote::most_common;

/// Interleave per 4-bit interleave code $0..$F (Table 4.2.2.3-1).
pub const INTERLEAVE_BY_CODE: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 16, 18, 20, 24];

/// SDB type $2, CCCH (STD-32 §4.2.5.3).
pub const SDB_TYPE_CCCH: u8 = 0b0010;

const PCCH_INTERLEAVE_CODE_START: usize = 5;
const BCCH_INTERLEAVE_CODE_START: usize = 9;
const INTERLEAVE_CODE_BITS: usize = 4;

pub fn interleave_code(interleave: u8) -> Result<u8, L2Error> {
    INTERLEAVE_BY_CODE
        .iter()
        .position(|&i| i == interleave)
        .map(|code| code as u8)
        .ok_or(L2Error::InterleaveNotCoded { interleave })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PcchChannel {
    Bcch,
    Ccch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcchSchedule {
    pub pcch_interleave: u8,
    pub bcch_interleave: u8,
    /// `SN mod pcch_interleave` of the PCCH slots.
    pub offset: u8,
}

pub fn sdb_interleaves(descrambled: &SdbBits) -> Option<(u8, u8)> {
    let t = sdb_type(descrambled);
    if !has_pcch_bit(descrambled) || !(t == dimrs_coding::sdb::SDB_TYPE_BCCH || t == SDB_TYPE_CCCH)
    {
        return None;
    }
    let code = |start| INTERLEAVE_BY_CODE[descrambled.uint(start, INTERLEAVE_CODE_BITS) as usize];
    Some((
        code(PCCH_INTERLEAVE_CODE_START),
        code(BCCH_INTERLEAVE_CODE_START),
    ))
}

impl PcchSchedule {
    /// Schedule from CRC-valid descrambled SDBs with the SN of their slot. `None` when none of
    /// them is a C = 1 BCCH or CCCH SDB.
    pub fn from_sdbs<'a>(
        sdbs: impl IntoIterator<Item = (SlotNumber, &'a SdbBits)>,
    ) -> Option<Self> {
        let control: Vec<(SlotNumber, (u8, u8))> = sdbs
            .into_iter()
            .filter_map(|(sn, sdb)| Some((sn, sdb_interleaves(sdb)?)))
            .collect();
        let ((pcch_interleave, bcch_interleave), _) =
            most_common(control.iter().map(|&(_, pair)| pair))?;
        let (offset, _) = most_common(
            control
                .iter()
                .map(|(sn, _)| (sn.get() % u16::from(pcch_interleave)) as u8),
        )?;
        Some(Self {
            pcch_interleave,
            bcch_interleave,
            offset,
        })
    }

    /// STD-32 expressions 4.2.3.2-3 and 4.2.3.2-4 number CCCH paging subchannels.
    pub fn paging_subchannel(&self, sn: SlotNumber, subchannels: u8) -> Option<u8> {
        if subchannels == 0 || self.channel(sn) != Some(PcchChannel::Ccch) {
            return None;
        }
        let pcch = u32::from(sn.get()) / u32::from(self.pcch_interleave);
        let subframe = pcch / u32::from(self.bcch_interleave);
        let index = pcch % u32::from(self.bcch_interleave);
        Some(
            ((subframe * (u32::from(self.bcch_interleave) - 1) + index - 1)
                % u32::from(subchannels)) as u8,
        )
    }

    pub fn channel(&self, sn: SlotNumber) -> Option<PcchChannel> {
        let sn = sn.get();
        let interleave = u16::from(self.pcch_interleave);
        if sn % interleave != u16::from(self.offset) {
            return None;
        }
        let pcch_sn = (sn / interleave) % u16::from(self.bcch_interleave);
        Some(if pcch_sn == 0 {
            PcchChannel::Bcch
        } else {
            PcchChannel::Ccch
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control_sdb(sdb_type: u8, pcch_code: u8, bcch_code: u8) -> SdbBits {
        let value = (1u128 << 36)
            | (u128::from(sdb_type) << 32)
            | (u128::from(pcch_code) << 28)
            | (u128::from(bcch_code) << 24);
        SdbBits::from_uint(value)
    }

    #[test]
    fn schedule_takes_the_common_interleaves_and_offset() {
        let sn = |v| SlotNumber::new(v).unwrap();
        let bcch = control_sdb(1, 5, 3);
        let ccch = control_sdb(SDB_TYPE_CCCH, 5, 3);
        let noise = control_sdb(1, 2, 3);
        let sdbs = [
            (sn(24), &bcch),
            (sn(30), &ccch),
            (sn(7), &noise),
            (sn(48), &bcch),
        ];
        let s = PcchSchedule::from_sdbs(sdbs).unwrap();
        assert_eq!(
            s,
            PcchSchedule {
                pcch_interleave: 6,
                bcch_interleave: 4,
                offset: 0
            }
        );
        assert_eq!(s.channel(sn(24)), Some(PcchChannel::Bcch));
        assert_eq!(s.channel(sn(30)), Some(PcchChannel::Ccch));
        assert_eq!(s.channel(sn(31)), None);
    }

    #[test]
    fn interleave_code_inverts_the_table() {
        for (code, &interleave) in INTERLEAVE_BY_CODE.iter().enumerate() {
            assert_eq!(interleave_code(interleave), Ok(code as u8));
        }
        assert_eq!(
            interleave_code(11),
            Err(L2Error::InterleaveNotCoded { interleave: 11 })
        );
    }

    #[test]
    fn sdbs_without_the_c_bit_give_no_schedule() {
        let pch = SdbBits::from_uint(0b0_1010 << 32);
        assert_eq!(
            PcchSchedule::from_sdbs([(SlotNumber::new(0).unwrap(), &pch)]),
            None
        );
    }
}
