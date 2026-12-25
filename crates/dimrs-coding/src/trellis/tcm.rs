//! Rate-3/4 8-state trellis-coded modulation (STD-32 §4.2.6.5 (2), Tables 4.2.6.5-5/-6/-7).
//!
//! The input, with at least 9 zero flush bits and a length divisible by 3, is grouped into
//! tri-bits t = (t0, t1, t2), u = 4·t0 + 2·t1 + t2. Next state = 4·(s mod 2) + 2·t1 + t2, so t0 is
//! uncoded and each state pair has two parallel transitions. Each tri-bit emits one symbol index,
//! which maps to the RS pair (RSx, RSy), X first.
//!
//! The decoder is the same soft Viterbi as the rate-1/2 code with the branch metric summed over
//! the RS pair, iterating s = 0..7 and u = 0..7 with a strict less-than, start and end state 0.

use crate::CodingError;

use super::{STATES, VAR_FLOOR};

pub const TRIBITS: usize = 8;
pub const BITS_PER_STEP: usize = 3;
/// Minimum zero flush bits at the end of the input.
pub const MIN_FLUSH_BITS: usize = 9;

/// Output symbol index for (state, tri-bit) (Table 4.2.6.5-6).
pub const TCM_OUTPUT_INDEX: [[u8; TRIBITS]; STATES] = [
    [0, 2, 4, 6, 8, 10, 12, 14],
    [1, 3, 5, 7, 9, 11, 13, 15],
    [2, 0, 6, 4, 10, 8, 14, 12],
    [3, 1, 7, 5, 11, 9, 15, 13],
    [4, 6, 0, 2, 12, 14, 8, 10],
    [5, 7, 1, 3, 13, 15, 9, 11],
    [6, 4, 2, 0, 14, 12, 10, 8],
    [7, 5, 3, 1, 15, 13, 11, 9],
];

/// (RSx, RSy) for each symbol index (Table 4.2.6.5-7).
pub const TCM_SYMBOL: [[i8; 2]; 16] = [
    [1, -1],
    [-1, -1],
    [3, -3],
    [-3, -3],
    [-3, -1],
    [3, -1],
    [-1, -3],
    [1, -3],
    [-3, 3],
    [3, 3],
    [-1, 1],
    [1, 1],
    [1, 3],
    [-1, 3],
    [3, 1],
    [-3, 1],
];

/// Next state for (state, tri-bit) (Table 4.2.6.5-5).
pub const fn next_state(state: usize, tribit: u8) -> usize {
    4 * (state % 2) + (tribit as usize & 0b11)
}

/// Groups bits (one per byte) into `STEPS` tri-bits, first bit as the MSB of each.
pub fn tribits_from_bits<const STEPS: usize>(bits: &[u8]) -> Result<[u8; STEPS], CodingError> {
    if bits.len() != BITS_PER_STEP * STEPS {
        return Err(CodingError::BitLength {
            len: bits.len(),
            expected: BITS_PER_STEP * STEPS,
        });
    }
    if let Some((index, &value)) = bits.iter().enumerate().find(|(_, b)| **b > 1) {
        return Err(CodingError::BitValue { index, value });
    }
    Ok(std::array::from_fn(|t| {
        4 * bits[3 * t] + 2 * bits[3 * t + 1] + bits[3 * t + 2]
    }))
}

/// Writes tri-bits back as bits, MSB first. `out` must hold 3 bits per tri-bit.
pub fn bits_from_tribits(tribits: &[u8], out: &mut [u8]) -> Result<(), CodingError> {
    if out.len() != BITS_PER_STEP * tribits.len() {
        return Err(CodingError::BitLength {
            len: out.len(),
            expected: BITS_PER_STEP * tribits.len(),
        });
    }
    let (chunks, _) = out.as_chunks_mut::<BITS_PER_STEP>();
    for (u, chunk) in tribits.iter().zip(chunks) {
        *chunk = [(u >> 2) & 1, (u >> 1) & 1, u & 1];
    }
    Ok(())
}

pub fn encode<const STEPS: usize>(tribits: &[u8; STEPS]) -> [[i8; 2]; STEPS] {
    let mut state = 0;
    std::array::from_fn(|t| {
        let u = tribits[t] & 0b111;
        let out = TCM_SYMBOL[TCM_OUTPUT_INDEX[state][u as usize] as usize];
        state = next_state(state, u);
        out
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TcmOutput<const STEPS: usize> {
    pub tribits: [u8; STEPS],
    pub metric: f32,
}

pub fn viterbi<const STEPS: usize>(
    rs: &[[f32; 2]; STEPS],
    var: &[[f32; 2]; STEPS],
) -> TcmOutput<STEPS> {
    let mut metric = [f32::INFINITY; STATES];
    metric[0] = 0.0;
    // Per step and next state: (previous state << 3) | tri-bit.
    let mut survivors = [[0u8; STATES]; STEPS];
    for t in 0..STEPS {
        let wx = 1.0 / var[t][0].max(VAR_FLOOR);
        let wy = 1.0 / var[t][1].max(VAR_FLOOR);
        let distance: [f32; 16] = std::array::from_fn(|i| {
            let dx = rs[t][0] - f32::from(TCM_SYMBOL[i][0]);
            let dy = rs[t][1] - f32::from(TCM_SYMBOL[i][1]);
            wx * dx * dx + wy * dy * dy
        });
        let mut next = [f32::INFINITY; STATES];
        for (state, &m) in metric.iter().enumerate() {
            for u in 0..TRIBITS as u8 {
                let candidate = m + distance[TCM_OUTPUT_INDEX[state][u as usize] as usize];
                let to = next_state(state, u);
                if candidate < next[to] {
                    next[to] = candidate;
                    survivors[t][to] = ((state as u8) << 3) | u;
                }
            }
        }
        metric = next;
    }
    let mut tribits = [0u8; STEPS];
    let mut state = 0;
    for t in (0..STEPS).rev() {
        let s = survivors[t][state];
        tribits[t] = s & 0b111;
        state = (s >> 3) as usize;
    }
    TcmOutput {
        tribits,
        metric: metric[0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noiseless_round_trip_recovers_uncoded_bits() {
        let mut tribits: [u8; 40] = std::array::from_fn(|t| ((t * 5 + 3) % 8) as u8);
        tribits[37..].fill(0);
        let rs = encode(&tribits).map(|p| p.map(f32::from));
        let out = viterbi(&rs, &[[0.5; 2]; 40]);
        assert_eq!(out.tribits, tribits);
        assert_eq!(out.metric, 0.0);
    }

    #[test]
    fn tribit_packing_round_trips() {
        let bits = [1, 0, 1, 0, 1, 1, 0, 0, 0];
        let t: [u8; 3] = tribits_from_bits(&bits).unwrap();
        assert_eq!(t, [5, 3, 0]);
        let mut back = [0u8; 9];
        bits_from_tribits(&t, &mut back).unwrap();
        assert_eq!(back, bits);
    }

    #[test]
    fn tribit_packing_rejects_bad_lengths() {
        assert_eq!(
            tribits_from_bits::<2>(&[0; 5]),
            Err(CodingError::BitLength {
                len: 5,
                expected: 6
            })
        );
    }
}
