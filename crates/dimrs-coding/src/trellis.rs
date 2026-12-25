//! Rate-1/2 trellis code and its soft-decision Viterbi decoder (STD-32 §4.2.6.5 (1)).
//!
//! One input bit produces one real symbol (RS) on the ±1/±3 grid, so one 16QAM cell (two RS)
//! spans two input bits. The code has 8 states, starts in state 0, and next state s' = (2s + b)
//! mod 8. The encoder input is information bits, CRC bits, then zero flush bits that return it to
//! state 0.
//!
//! Decoder:
//!
//! 1. Path metric 0 in state 0, +∞ elsewhere.
//! 2. Per RS t, branch metric (r_t − out(s, b))² / max(var_t, 10⁻⁶), squared Euclidean distance
//!    weighted by the RS noise variance.
//! 3. State s' has the two predecessors s'/2 and s'/2 + 4, both with input bit b = s' mod 2. The
//!    lower predecessor wins a tie, which matches a loop over s = 0..7, b = 0, 1
//!    with a strict less-than.
//! 4. Trace back from state 0 at the end.
//!
//! The decoder keeps one survivor byte per RS (one bit per state) on the stack, so it does not
//! allocate. Cost: 16 add-compare operations per RS.
//!
//! The rate-3/4 TCM of §4.2.6.5 (2) is in [`tcm`].

pub mod tcm;

use crate::Bits;

pub const STATES: usize = 8;

/// Floor on the per-RS noise variance, so a zero variance gives a large finite weight.
pub const VAR_FLOOR: f32 = 1e-6;

/// Output RS level for (state, input bit) (STD-32 Table 4.2.6.5-2).
pub const RATE12_OUTPUT: [[i8; 2]; STATES] = [
    [1, -3],
    [3, -1],
    [-3, 1],
    [-1, 3],
    [-3, 1],
    [-1, 3],
    [1, -3],
    [3, -1],
];

pub const fn next_state(state: usize, bit: u8) -> usize {
    (2 * state + bit as usize) % STATES
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViterbiOutput<const N: usize> {
    pub bits: Bits<N>,
    pub metric: f32,
}

pub fn encode<const N: usize>(bits: &Bits<N>) -> [i8; N] {
    let mut state = 0;
    std::array::from_fn(|t| {
        let b = bits[t];
        let out = RATE12_OUTPUT[state][b as usize];
        state = next_state(state, b);
        out
    })
}

pub fn viterbi<const N: usize>(rs: &[f32; N], var: &[f32; N]) -> ViterbiOutput<N> {
    let mut metric = [f32::INFINITY; STATES];
    metric[0] = 0.0;
    // Bit s' of survivors[t] is set when state s' at t + 1 came from the upper predecessor.
    let mut survivors = [0u8; N];
    for t in 0..N {
        let weight = 1.0 / var[t].max(VAR_FLOOR);
        let r = rs[t];
        let branch = |state: usize, bit: usize| {
            let d = r - f32::from(RATE12_OUTPUT[state][bit]);
            weight * d * d
        };
        let mut next = [f32::INFINITY; STATES];
        for (to, slot) in next.iter_mut().enumerate() {
            let lower = to >> 1;
            let upper = lower + STATES / 2;
            let bit = to & 1;
            let via_lower = metric[lower] + branch(lower, bit);
            let via_upper = metric[upper] + branch(upper, bit);
            if via_upper < via_lower {
                *slot = via_upper;
                survivors[t] |= 1 << to;
            } else {
                *slot = via_lower;
            }
        }
        metric = next;
    }
    let mut bits = Bits::zeros();
    let mut state = 0;
    for t in (0..N).rev() {
        bits.set(t, state & 1 == 1);
        let upper = (survivors[t] >> state) & 1 == 1;
        state = (state >> 1) + if upper { STATES / 2 } else { 0 };
    }
    ViterbiOutput {
        bits,
        metric: metric[0],
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListCandidate<const N: usize> {
    pub bits: Bits<N>,
    pub metric: f32,
}

/// The `lanes` lowest-metric paths that end in state 0, best metric first.
///
/// With an r-bit CRC a list of L has a false-accept probability of about L / 2^r, so CRC-19
/// tolerates a list of a few hundred.
pub fn list_viterbi<const N: usize>(
    rs: &[f32; N],
    var: &[f32; N],
    lanes: usize,
) -> Vec<ListCandidate<N>> {
    let lanes = lanes.clamp(1, usize::from(u16::MAX));
    let mut metric = vec![f32::INFINITY; STATES * lanes];
    metric[0] = 0.0;
    // (previous state, its rank, the input bit) per step, state and rank.
    let mut back = vec![(0u8, 0u16, 0u8); N * STATES * lanes];
    let mut next = vec![f32::INFINITY; STATES * lanes];

    for t in 0..N {
        let weight = 1.0 / var[t].max(VAR_FLOOR);
        next.fill(f32::INFINITY);
        for to in 0..STATES {
            let bit = (to & 1) as u8;
            let lower = to >> 1;
            let upper = lower + STATES / 2;
            let branch = |from: usize| {
                let d = rs[t] - f32::from(RATE12_OUTPUT[from][bit as usize]);
                weight * d * d
            };
            let (lower_branch, upper_branch) = (branch(lower), branch(upper));
            // Each predecessor's ranks are already in metric order, so a stable merge that
            // prefers `lower` on ties keeps the best `lanes` in the order a stable sort gives.
            let (mut i, mut j) = (0, 0);
            for rank in 0..lanes {
                let a = (i < lanes)
                    .then(|| metric[lower * lanes + i] + lower_branch)
                    .filter(|m| m.is_finite());
                let b = (j < lanes)
                    .then(|| metric[upper * lanes + j] + upper_branch)
                    .filter(|m| m.is_finite());
                let (m, from, prev_rank) = match (a, b) {
                    (Some(a), Some(b)) if b.total_cmp(&a).is_lt() => {
                        j += 1;
                        (b, upper, j - 1)
                    }
                    (Some(a), _) => {
                        i += 1;
                        (a, lower, i - 1)
                    }
                    (None, Some(b)) => {
                        j += 1;
                        (b, upper, j - 1)
                    }
                    (None, None) => break,
                };
                next[to * lanes + rank] = m;
                back[(t * STATES + to) * lanes + rank] = (from as u8, prev_rank as u16, bit);
            }
        }
        std::mem::swap(&mut metric, &mut next);
    }

    let mut out = Vec::new();
    for (rank, &m) in metric.iter().enumerate().take(lanes) {
        if !m.is_finite() {
            break;
        }
        let mut bits = Bits::zeros();
        let (mut state, mut at) = (0usize, rank);
        for t in (0..N).rev() {
            let (from, prev_rank, bit) = back[(t * STATES + state) * lanes + at];
            bits.set(t, bit == 1);
            state = from as usize;
            at = prev_rank as usize;
        }
        out.push(ListCandidate { bits, metric: m });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pseudo_random_bits<const N: usize>(seed: u32, flush: usize) -> Bits<N> {
        let mut x = seed;
        Bits::from_fn(|i| {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            i < N - flush && (x >> 16) & 1 == 1
        })
    }

    #[test]
    fn noiseless_round_trip_has_zero_metric() {
        let bits: Bits<112> = pseudo_random_bits(7, 3);
        let rs = encode(&bits).map(f32::from);
        let out = viterbi(&rs, &[0.5; 112]);
        assert_eq!(out.bits, bits);
        assert_eq!(out.metric, 0.0);
    }

    #[test]
    fn corrects_isolated_symbol_errors() {
        let bits: Bits<332> = pseudo_random_bits(99, 12);
        let mut rs = encode(&bits).map(f32::from);
        for t in [10, 60, 150, 290] {
            rs[t] = -rs[t];
        }
        let out = viterbi(&rs, &[1.0; 332]);
        assert_eq!(out.bits, bits);
    }

    #[test]
    fn variance_weights_unreliable_symbols_down() {
        let bits: Bits<56> = pseudo_random_bits(3, 3);
        let mut rs = encode(&bits).map(f32::from);
        let mut var = [0.25f32; 56];
        for t in [5, 6, 7] {
            rs[t] = -rs[t];
            var[t] = 100.0;
        }
        assert_eq!(viterbi(&rs, &var).bits, bits);
    }

    #[test]
    fn encoder_ends_in_state_zero_after_three_flush_bits() {
        let bits: Bits<20> = pseudo_random_bits(5, 3);
        let mut state = 0;
        for t in 0..20 {
            state = next_state(state, bits[t]);
        }
        assert_eq!(state, 0);
    }
}

#[cfg(test)]
mod list_tests {
    use super::*;

    fn sorted_list_viterbi<const N: usize>(
        rs: &[f32; N],
        var: &[f32; N],
        lanes: usize,
    ) -> Vec<ListCandidate<N>> {
        let mut metric = vec![f32::INFINITY; STATES * lanes];
        metric[0] = 0.0;
        let mut back = vec![(0u8, 0u32, 0u8); N * STATES * lanes];
        let mut scratch: Vec<(f32, u8, u32, u8)> = Vec::new();
        let mut next = vec![f32::INFINITY; STATES * lanes];
        for t in 0..N {
            let weight = 1.0 / var[t].max(VAR_FLOOR);
            next.fill(f32::INFINITY);
            for to in 0..STATES {
                let bit = (to & 1) as u8;
                scratch.clear();
                for from in [to >> 1, (to >> 1) + STATES / 2] {
                    let d = rs[t] - f32::from(RATE12_OUTPUT[from][bit as usize]);
                    for rank in 0..lanes {
                        let m = metric[from * lanes + rank];
                        if !m.is_finite() {
                            break;
                        }
                        scratch.push((m + weight * d * d, from as u8, rank as u32, bit));
                    }
                }
                scratch.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (rank, &(m, from, prev, bit)) in scratch.iter().take(lanes).enumerate() {
                    next[to * lanes + rank] = m;
                    back[(t * STATES + to) * lanes + rank] = (from, prev, bit);
                }
            }
            std::mem::swap(&mut metric, &mut next);
        }
        let mut out = Vec::new();
        for (rank, &m) in metric.iter().enumerate().take(lanes) {
            if !m.is_finite() {
                break;
            }
            let mut bits = Bits::zeros();
            let (mut state, mut at) = (0usize, rank);
            for t in (0..N).rev() {
                let (from, prev, bit) = back[(t * STATES + state) * lanes + at];
                bits.set(t, bit == 1);
                state = from as usize;
                at = prev as usize;
            }
            out.push(ListCandidate { bits, metric: m });
        }
        out
    }

    #[test]
    fn merged_list_matches_a_sorted_reference_exactly() {
        let mut x = 0x2545_f491u32;
        let mut noise = || {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (x >> 8) as f32 / (1u32 << 24) as f32 * 8.0 - 4.0
        };
        for lanes in [1, 3, 64, 512] {
            for _ in 0..4 {
                let rs: [f32; 64] = std::array::from_fn(|_| noise());
                let var: [f32; 64] = std::array::from_fn(|_| 0.5 + noise().abs());
                assert_eq!(
                    list_viterbi(&rs, &var, lanes),
                    sorted_list_viterbi(&rs, &var, lanes),
                    "lanes {lanes}"
                );
            }
        }
    }

    #[test]
    fn the_list_matches_the_single_survivor_at_block_size() {
        const N: usize = 332;
        let mut seed = 5u64;
        let mut sm = move || {
            seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = seed;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let bits = Bits::<N>::from_fn(|i| i < N - 12 && sm() & 1 == 1);
        let coded = encode(&bits);
        let mut rs: [f32; N] = std::array::from_fn(|i| f32::from(coded[i]));
        for _ in 0..4 {
            let at = (sm() % N as u64) as usize;
            rs[at] = -rs[at];
        }
        let var = [1.0f32; N];
        let one = viterbi(&rs, &var);
        for lanes in [1usize, 8, 64, 512] {
            let list = list_viterbi(&rs, &var, lanes);
            assert!(!list.is_empty(), "lanes {lanes} produced no candidate");
            assert_eq!(
                list[0].bits, one.bits,
                "lanes {lanes}: first candidate differs from the single survivor"
            );
            assert!(
                (list[0].metric - one.metric).abs() < 1e-2,
                "lanes {lanes}: metric {} vs {}",
                list[0].metric,
                one.metric
            );
        }
    }

    fn splitmix(state: &mut u64) -> u64 {
        *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[test]
    fn the_list_begins_with_the_single_survivor_and_grows_by_metric() {
        const N: usize = 64;
        let mut seed = 7u64;
        let bits = Bits::<N>::from_fn(|i| i < N - 3 && splitmix(&mut seed) & 1 == 1);
        let coded = encode(&bits);
        let rs: [f32; N] = std::array::from_fn(|i| f32::from(coded[i]) + 0.4);
        let var = [1.0f32; N];

        let one = viterbi(&rs, &var);
        let list = list_viterbi(&rs, &var, 8);
        assert_eq!(list.len(), 8);
        assert_eq!(list[0].bits, one.bits);
        assert!((list[0].metric - one.metric).abs() < 1e-3);
        for pair in list.windows(2) {
            assert!(
                pair[0].metric <= pair[1].metric + 1e-6,
                "list must be sorted by metric"
            );
        }
        // Every candidate is a distinct path, so the list adds choices rather than copies.
        for i in 1..list.len() {
            assert_ne!(list[i].bits, list[0].bits);
        }
    }

    #[test]
    fn a_deeper_list_holds_the_truth_the_single_survivor_misses() {
        const N: usize = 110;
        let seed = 99u64;
        let mut found_later = 0;
        let mut trials = 0;
        for trial in 0..40 {
            let mut s = seed.wrapping_add(trial);
            let bits = Bits::<N>::from_fn(|i| i < N - 3 && splitmix(&mut s) & 1 == 1);
            let coded = encode(&bits);
            // Enough noise that the best path is often wrong.
            let rs: [f32; N] = std::array::from_fn(|i| {
                let n = (splitmix(&mut s) % 2000) as f32 / 1000.0 - 1.0;
                f32::from(coded[i]) + 2.1 * n
            });
            let var = [1.0f32; N];
            if viterbi(&rs, &var).bits == bits {
                continue;
            }
            trials += 1;
            if list_viterbi(&rs, &var, 64).iter().any(|c| c.bits == bits) {
                found_later += 1;
            }
        }
        assert!(
            trials > 0,
            "the noise should defeat the single survivor sometimes"
        );
        assert!(
            found_later > 0,
            "a 64-deep list recovered none of the {trials} blocks the single path lost"
        );
    }
}
