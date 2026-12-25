//! One rate-1/2 coded block (STD-32 §4.2.6.8): K information bits, an r-bit CRC over them, then
//! zero flush bits, N trellis input bits in total and N RS out.

use crate::crc::{CrcWidth, crc, received_crc};
use crate::trellis::{self, viterbi};
use crate::{Bits, CodingError};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecodedBlock<const K: usize> {
    pub bits: Bits<K>,
    pub metric: f32,
}

pub(crate) fn check_finite(rs: &[f32], var: &[f32]) -> Result<(), CodingError> {
    match rs.iter().chain(var).position(|v| !v.is_finite()) {
        Some(p) => Err(CodingError::NonFiniteInput {
            index: p % rs.len(),
        }),
        None => Ok(()),
    }
}

pub(crate) fn decode<const N: usize, const K: usize>(
    rs: &[f32; N],
    var: &[f32; N],
    width: CrcWidth,
) -> Result<DecodedBlock<K>, CodingError> {
    const { assert!(K < N) };
    check_finite(rs, var)?;
    let out = viterbi(rs, var);
    let info: Bits<K> = out.bits.prefix();
    let computed = crc(info.as_slice(), width);
    let received = received_crc(out.bits.as_slice(), K, width);
    if computed != received {
        return Err(CodingError::CrcMismatch {
            width,
            computed,
            received,
        });
    }
    Ok(DecodedBlock {
        bits: info,
        metric: out.metric,
    })
}

/// Viterbi over N RS, then the CRC check on each of the `lanes` best paths.
///
/// A burst that locks cleanly and still fails the CRC is usually a near miss: the right codeword
/// is on the list, just not first.
pub(crate) fn decode_list<const N: usize, const K: usize>(
    rs: &[f32; N],
    var: &[f32; N],
    width: CrcWidth,
    lanes: usize,
) -> Result<DecodedBlock<K>, CodingError> {
    const { assert!(K < N) };
    check_finite(rs, var)?;
    let mut last = None;
    for candidate in trellis::list_viterbi(rs, var, lanes) {
        let info: Bits<K> = candidate.bits.prefix();
        let computed = crc(info.as_slice(), width);
        let received = received_crc(candidate.bits.as_slice(), K, width);
        if computed == received {
            return Ok(DecodedBlock {
                bits: info,
                metric: candidate.metric,
            });
        }
        last = Some((computed, received));
    }
    let (computed, received) = last.unwrap_or((0, 0));
    Err(CodingError::CrcMismatch {
        width,
        computed,
        received,
    })
}

pub(crate) fn codeword<const K: usize, const N: usize>(info: &Bits<K>, width: CrcWidth) -> Bits<N> {
    const { assert!(K < N) };
    assert!(
        K + width.bits() <= N,
        "{width} after {K} bits overflows {N}"
    );
    let crc_value = crc(info.as_slice(), width);
    let crc_bits = width.bits();
    Bits::from_fn(|i| match i {
        i if i < K => info[i] == 1,
        i if i < K + crc_bits => (crc_value >> (K + crc_bits - 1 - i)) & 1 == 1,
        _ => false,
    })
}

pub(crate) fn encode<const K: usize, const N: usize>(info: &Bits<K>, width: CrcWidth) -> [i8; N] {
    trellis::encode(&codeword::<K, N>(info, width))
}
