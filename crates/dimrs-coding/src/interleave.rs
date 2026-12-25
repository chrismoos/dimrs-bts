//! Block interleaves of PTUs into transmission units (STD-32 §4.2.4.2).
//!
//! Each function maps coded RS index i of a PTU to its RS index k in the transmission unit. The
//! transmitter writes coded RS i to k(i), the receiver reads it from there.
//!
//! | Channel | k(i) |
//! |---|---|
//! | SICH (SDB) | i, the SI-TU map is already in coded order |
//! | DL PCCH / TCCH, PTU p = 0..2 | 112·p + (i div 4) + 28·(i mod 4) |
//! | UL PCCH / TCCH (STU) | (i div 4) + 26·(i mod 4), i = 0..103 |
//! | DCCH, TCH data | 2 + (i div 4) + 83·(i mod 4), i = 0..331 |
//! | TCH voice | 2 + i |
//!
//! The SDB row deviates from STD-32. The §4.2.4 SICH formula k = (i div 4) + 14·(i mod 4) breaks
//! the CRC on air.

use crate::maps::{NTU_RS, SITU_RS};

pub const DL_PTU_RS: usize = 112;
pub const DL_PTUS_PER_NTU: usize = 3;
pub const UL_PTU_RS: usize = 104;
pub const DCCH_PTU_RS: usize = 332;

const DEPTH: usize = 4;
const DL_PTU_ROW: usize = DL_PTU_RS / DEPTH;
const UL_PTU_ROW: usize = UL_PTU_RS / DEPTH;
const DCCH_ROW: usize = DCCH_PTU_RS / DEPTH;
/// NTU RS 0, 1, 334, 335 hold the steal code in DCCH and TCH formats.
const DCCH_FIRST_RS: usize = 2;

pub const fn sdb_index(i: usize) -> usize {
    i
}

pub const fn dl_ptu_index(ptu: usize, i: usize) -> usize {
    DL_PTU_RS * ptu + i / DEPTH + DL_PTU_ROW * (i % DEPTH)
}

pub const fn ul_ptu_index(i: usize) -> usize {
    i / DEPTH + UL_PTU_ROW * (i % DEPTH)
}

pub const fn dcch_index(i: usize) -> usize {
    DCCH_FIRST_RS + i / DEPTH + DCCH_ROW * (i % DEPTH)
}

pub const fn tch_voice_index(i: usize) -> usize {
    DCCH_FIRST_RS + i
}

pub fn deinterleave_sdb<T: Copy>(situ: &[T; SITU_RS]) -> [T; SITU_RS] {
    std::array::from_fn(|i| situ[sdb_index(i)])
}

pub fn deinterleave_dl_ptus<T: Copy>(ntu: &[T; NTU_RS]) -> [[T; DL_PTU_RS]; DL_PTUS_PER_NTU] {
    std::array::from_fn(|p| std::array::from_fn(|i| ntu[dl_ptu_index(p, i)]))
}

pub fn interleave_dl_ptus<T: Copy + Default>(
    ptus: &[[T; DL_PTU_RS]; DL_PTUS_PER_NTU],
) -> [T; NTU_RS] {
    let mut ntu = [T::default(); NTU_RS];
    for (p, ptu) in ptus.iter().enumerate() {
        for (i, &v) in ptu.iter().enumerate() {
            ntu[dl_ptu_index(p, i)] = v;
        }
    }
    ntu
}

pub fn deinterleave_ul_ptu<T: Copy>(stu: &[T; UL_PTU_RS]) -> [T; UL_PTU_RS] {
    std::array::from_fn(|i| stu[ul_ptu_index(i)])
}

pub fn interleave_ul_ptu<T: Copy + Default>(ptu: &[T; UL_PTU_RS]) -> [T; UL_PTU_RS] {
    let mut stu = [T::default(); UL_PTU_RS];
    for (i, &v) in ptu.iter().enumerate() {
        stu[ul_ptu_index(i)] = v;
    }
    stu
}

pub fn deinterleave_dcch<T: Copy>(ntu: &[T; NTU_RS]) -> [T; DCCH_PTU_RS] {
    std::array::from_fn(|i| ntu[dcch_index(i)])
}

/// A DCCH or TCH data PTU written into an NTU. The steal-code RS keep `fill`.
pub fn interleave_dcch<T: Copy>(ptu: &[T; DCCH_PTU_RS], fill: T) -> [T; NTU_RS] {
    let mut ntu = [fill; NTU_RS];
    for (i, &v) in ptu.iter().enumerate() {
        ntu[dcch_index(i)] = v;
    }
    ntu
}

pub fn deinterleave_tch_voice<T: Copy>(ntu: &[T; NTU_RS]) -> [T; DCCH_PTU_RS] {
    std::array::from_fn(|i| ntu[tch_voice_index(i)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::STEAL_CODE_NTU_INDEX;

    fn is_permutation(indices: impl Iterator<Item = usize>, len: usize) -> bool {
        let mut seen = vec![false; len];
        for k in indices {
            if k >= len || seen[k] {
                return false;
            }
            seen[k] = true;
        }
        seen.iter().all(|&s| s)
    }

    #[test]
    fn dl_ptu_interleave_is_a_permutation_of_the_ntu() {
        let all =
            (0..DL_PTUS_PER_NTU).flat_map(|p| (0..DL_PTU_RS).map(move |i| dl_ptu_index(p, i)));
        assert!(is_permutation(all, NTU_RS));
    }

    #[test]
    fn ul_ptu_interleave_is_a_permutation_of_the_stu() {
        assert!(is_permutation((0..UL_PTU_RS).map(ul_ptu_index), UL_PTU_RS));
    }

    #[test]
    fn dcch_interleave_fills_all_but_the_steal_code() {
        let mut used: Vec<usize> = (0..DCCH_PTU_RS).map(dcch_index).collect();
        used.extend(STEAL_CODE_NTU_INDEX);
        assert!(is_permutation(used.into_iter(), NTU_RS));
    }

    #[test]
    fn ul_ptu_round_trip() {
        let ptu: [u16; UL_PTU_RS] = std::array::from_fn(|i| i as u16);
        assert_eq!(deinterleave_ul_ptu(&interleave_ul_ptu(&ptu)), ptu);
    }

    #[test]
    fn dl_ptu_round_trip() {
        let ptus: [[u16; DL_PTU_RS]; 3] =
            std::array::from_fn(|p| std::array::from_fn(|i| (p * 1000 + i) as u16));
        assert_eq!(deinterleave_dl_ptus(&interleave_dl_ptus(&ptus)), ptus);
    }

    #[test]
    fn dcch_round_trip_keeps_fill_in_steal_code() {
        let ptu: [i16; DCCH_PTU_RS] = std::array::from_fn(|i| i as i16);
        let ntu = interleave_dcch(&ptu, -3);
        assert_eq!(deinterleave_dcch(&ntu), ptu);
        assert_eq!(STEAL_CODE_NTU_INDEX.map(|k| ntu[k]), [-3; 4]);
    }

    #[test]
    fn first_indices_follow_the_spec_formulas() {
        assert_eq!(
            (0..5).map(|i| dl_ptu_index(1, i)).collect::<Vec<_>>(),
            [112, 140, 168, 196, 113]
        );
        assert_eq!(
            (0..5).map(dcch_index).collect::<Vec<_>>(),
            [2, 85, 168, 251, 3]
        );
        assert_eq!(
            (0..5).map(ul_ptu_index).collect::<Vec<_>>(),
            [0, 26, 52, 78, 1]
        );
    }
}
