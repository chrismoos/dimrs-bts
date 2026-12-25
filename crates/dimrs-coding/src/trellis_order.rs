//! Recover which cells of a burst hold a rate-1/2 trellis block, and in what order.
//!
//! A wrong symbol map is indistinguishable from a silent channel at the CRC, because both give a
//! Viterbi output that fails its check. This recovers the map from the signal.
//!
//! ## The parity check
//!
//! Write each output symbol of the [`crate::trellis`] code as a sign bit `sig` (the symbol is
//! negative) and a magnitude bit `mag` (its magnitude is 3), and let `c = mag ^ sig`. Then for
//! input bits `b`:
//!
//! ```text
//! c_t   = b_{t-1}
//! sig_t = b_t ^ b_{t-2} ^ b_{t-3}
//! ```
//!
//! so substituting the first into the second gives a check over four **consecutive** symbols:
//!
//! ```text
//! c_{t+1} = sig_t ^ c_{t-1} ^ c_{t-2}
//! ```
//!
//! Give every candidate cell the K-bit words `C` and `S` of its `c` and `sig` bits across K
//! independent codewords, and an ordering is a path in a graph with ordered triples of
//! cells as nodes: the cell after `(i, j, k)` is any `l` with `C_l = S_k ^ C_j ^ C_i`. A wrong `l`
//! survives with probability `2^-K`, so for K of 8 or more almost every triple is a dead end
//! and the real ordering is the only long path.
//!
//! ## Why the answer is cyclic, and what fixes the phase
//!
//! A block that starts in state 0 and ends in three flush zeros splices its own end to its
//! start, because `sig_0 = c_1` and `c_{N-1} = c_{N-2} = 0` make the junction's checks hold
//! identically. So the checks determine the ordering only up to a cyclic rotation.
//!
//! Those same zeros fix the rotation. Exactly three cells have `c = 0` in every codeword: positions
//! `N-2`, `N-1` and `0`. The cycle puts them side by side, so cutting at the last of them recovers
//! the true phase.
//!
//! One ambiguity survives even then. `sig_0` and `sig_{N-1}` appear in no check at all, and
//! both those cells have `c = 0`, so the parity check cannot tell the block's first symbol
//! from its last. Re-encoding does, because it compares the symbol values the check throws
//! away, so the recovery tries both and keeps the one that reproduces every codeword.
//!
//! ## What it needs
//!
//! Several hard-decided codewords read off the same cells, such as repeated transmissions of
//! different payloads on one channel. Averaging each payload's bursts first makes the hard
//! decisions reliable enough.

use std::collections::HashMap;

use crate::trellis;

/// Most codewords the recovery accepts, so a signature fits in one `u32`.
pub const MAX_WORDS: usize = 32;

/// Branches explored past a tie before a seed is abandoned.
const BRANCH_BUDGET: u32 = 256;

/// Cells with `c = 0` in every codeword, marking a state-0 start and a 3-zero flush.
const ANCHOR_RUN: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveredOrder {
    /// Candidate cell indices in coded order, first symbol first.
    pub order: Vec<usize>,
    /// Candidates the block does not use, such as steal-code and color-code cells.
    pub excluded: Vec<usize>,
    /// Whether the three-zero anchor fixed the rotation. When false, `order` is some rotation
    /// of the block and its phase is unknown.
    pub phase_known: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderError {
    /// Fewer than two codewords, or rows of differing length.
    BadInput,
    /// More than [`MAX_WORDS`] codewords.
    TooManyWords,
    /// No ordering reached `want_len`.
    NotFound { longest: usize },
}

impl std::fmt::Display for OrderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadInput => write!(f, "need at least two codewords of equal length"),
            Self::TooManyWords => write!(f, "at most {MAX_WORDS} codewords"),
            Self::NotFound { longest } => {
                write!(f, "no ordering found, longest chain {longest}")
            }
        }
    }
}

impl std::error::Error for OrderError {}

/// `words[k][j]` is the hard-decided 4-PAM level of cell `j` in codeword `k`, one of ±1 or ±3.
fn signatures(words: &[Vec<i8>]) -> (Vec<u32>, Vec<u32>) {
    let cells = words[0].len();
    let mut c = vec![0u32; cells];
    let mut s = vec![0u32; cells];
    for (k, word) in words.iter().enumerate() {
        let bit = 1u32 << (words.len() - 1 - k);
        for (j, &level) in word.iter().enumerate() {
            let sig = u32::from(level < 0);
            let mag = u32::from(level.abs() == 3);
            if sig != 0 {
                s[j] |= bit;
            }
            if (mag ^ sig) != 0 {
                c[j] |= bit;
            }
        }
    }
    (c, s)
}

/// Masks of up to `tolerance` set bits among `words`, so a cell can be found despite that many
/// disagreeing codewords.
fn tolerance_masks(words: usize, tolerance: usize) -> Vec<u32> {
    let mut masks = vec![0u32];
    let mut level = vec![0u32];
    for _ in 0..tolerance {
        let mut next = Vec::new();
        for &m in &level {
            for bit in 0..words {
                let candidate = m | (1 << bit);
                if candidate != m && !masks.contains(&candidate) {
                    masks.push(candidate);
                    next.push(candidate);
                }
            }
        }
        level = next;
    }
    masks
}

fn candidates_by_c(c: &[u32], masks: &[u32]) -> HashMap<u32, Vec<usize>> {
    let mut table: HashMap<u32, Vec<usize>> = HashMap::new();
    for (j, &value) in c.iter().enumerate() {
        for &mask in masks {
            table.entry(value ^ mask).or_default().push(j);
        }
    }
    table
}

fn extend(
    c: &[u32],
    s: &[u32],
    table: &HashMap<u32, Vec<usize>>,
    chain: &mut Vec<usize>,
    used: &mut Vec<bool>,
    budget: &mut u32,
    want_len: usize,
) -> Vec<usize> {
    loop {
        if chain.len() >= want_len {
            return chain.clone();
        }
        let n = chain.len();
        let want = s[chain[n - 1]] ^ c[chain[n - 2]] ^ c[chain[n - 3]];
        let next: Vec<usize> = table
            .get(&want)
            .map(|v| v.iter().copied().filter(|&j| !used[j]).collect())
            .unwrap_or_default();
        match next.len() {
            0 => return chain.clone(),
            1 => {
                chain.push(next[0]);
                used[next[0]] = true;
            }
            _ => {
                let mut best = chain.clone();
                for candidate in next {
                    if *budget == 0 {
                        break;
                    }
                    *budget -= 1;
                    chain.push(candidate);
                    used[candidate] = true;
                    let got = extend(c, s, table, chain, used, budget, want_len);
                    if got.len() > best.len() {
                        best = got;
                    }
                    used[candidate] = false;
                    chain.pop();
                }
                return best;
            }
        }
    }
}

/// Rotations of a cyclic chain that could be the block's true phase.
///
/// A candidate cut is any position where the cell and the two before it all have `c = 0`, the
/// signature of positions `N-2`, `N-1` and `0`. Other cells can have `c = 0` in every
/// codeword by chance, so there may be several candidates and the caller settles them by
/// re-encoding. Each cut is offered twice, because `sig_0` and `sig_{N-1}` appear in no check
/// and so the parity check cannot order the block's first and last symbol.
fn phase_candidates(chain: &[usize], c: &[u32]) -> Vec<Vec<usize>> {
    let n = chain.len();
    let mut out = Vec::new();
    if n < ANCHOR_RUN {
        return out;
    }
    let zero_at = |i: usize| c[chain[i % n]] == 0;
    for cut in (0..n).filter(|&i| (0..ANCHOR_RUN).all(|back| zero_at((i + n - back) % n))) {
        let mut rotated = chain[cut..].to_vec();
        rotated.extend_from_slice(&chain[..cut]);
        let mut swapped = rotated.clone();
        swapped.swap(0, n - 1);
        out.push(rotated);
        out.push(swapped);
    }
    out
}

/// `tolerance` is how many of the codewords may disagree about a cell, for hard decisions that
/// sit near a boundary. Zero is the selective choice and should be tried first.
pub fn recover_order(
    words: &[Vec<i8>],
    want_len: usize,
    tolerance: usize,
) -> Result<RecoveredOrder, OrderError> {
    if words.len() < 2 || words.iter().any(|w| w.len() != words[0].len()) {
        return Err(OrderError::BadInput);
    }
    if words.len() > MAX_WORDS {
        return Err(OrderError::TooManyWords);
    }
    let cells = words[0].len();
    if want_len < ANCHOR_RUN + 2 || want_len > cells {
        return Err(OrderError::BadInput);
    }
    let (c, s) = signatures(words);
    let masks = tolerance_masks(words.len(), tolerance);
    let table = candidates_by_c(&c, &masks);

    // Almost every triple is a dead end, and proving an ordering does not exist means
    // visiting all of them, so the prune is an array index rather than a hash lookup.
    let mut present = vec![false; 1usize << words.len()];
    for &value in table.keys() {
        present[value as usize] = true;
    }

    let mut longest = 0;
    let mut best: Option<Vec<usize>> = None;
    for i in 0..cells {
        for j in 0..cells {
            if j == i {
                continue;
            }
            let prefix = c[j] ^ c[i];
            for k in 0..cells {
                if k == i || k == j {
                    continue;
                }
                let want = s[k] ^ prefix;
                if !present[want as usize] {
                    continue;
                }
                let followers = &table[&want];
                if !followers.iter().any(|&l| l != i && l != j && l != k) {
                    continue;
                }
                let mut chain = vec![i, j, k];
                let mut used = vec![false; cells];
                used[i] = true;
                used[j] = true;
                used[k] = true;
                let mut budget = BRANCH_BUDGET;
                let got = extend(&c, &s, &table, &mut chain, &mut used, &mut budget, want_len);
                if got.len() > longest {
                    longest = got.len();
                }
                if got.len() >= want_len {
                    best = Some(got);
                    break;
                }
            }
            if best.is_some() {
                break;
            }
        }
        if best.is_some() {
            break;
        }
    }
    let Some(chain) = best else {
        return Err(OrderError::NotFound { longest });
    };
    // The checks pin the ordering only up to a rotation, so pick the rotation that actually
    // reproduces the codewords. Nothing else distinguishes them. A word holding a misread
    // symbol cannot re-encode at all, so this allows as many failures as `tolerance`.
    let needed = words.len() - tolerance.min(words.len());
    let reproduces =
        |o: &[usize]| words.iter().filter(|w| is_codeword_in_order(w, o)).count() >= needed;
    let anchored = phase_candidates(&chain, &c)
        .into_iter()
        .find(|candidate| reproduces(candidate));
    let phase_known = anchored.is_some();
    let order = anchored.unwrap_or(chain);
    let mut excluded: Vec<usize> = (0..cells).filter(|j| !order.contains(j)).collect();
    excluded.sort_unstable();
    Ok(RecoveredOrder {
        order,
        excluded,
        phase_known,
    })
}

/// Whether reading `word` in `order` gives a block the trellis could have produced from state
/// 0, checked by decoding with `c_t = b_{t-1}` and re-encoding.
pub fn is_codeword_in_order(word: &[i8], order: &[usize]) -> bool {
    let n = order.len();
    let c: Vec<u8> = order
        .iter()
        .map(|&j| u8::from(word[j].abs() == 3) ^ u8::from(word[j] < 0))
        .collect();
    let mut state = 0usize;
    for t in 0..n {
        let bit = if t + 1 < n { c[t + 1] } else { 0 };
        let out = trellis::RATE12_OUTPUT[state][bit as usize];
        if out != word[order[t]] {
            return false;
        }
        state = trellis::next_state(state, bit);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_levels(bits: &[u8]) -> Vec<i8> {
        let mut state = 0usize;
        let mut out = Vec::with_capacity(bits.len());
        for &b in bits {
            out.push(trellis::RATE12_OUTPUT[state][b as usize]);
            state = trellis::next_state(state, b);
        }
        out
    }

    /// SplitMix64, so bits of different words are independent. An LCG's bit 16 is not:
    /// seeds a fixed distance apart give correlated streams, which shows up as extra cells
    /// with a zero information bit in every word.
    fn mix(mut z: u64) -> u64 {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = z;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    fn payload(seed: u64, n: usize) -> Vec<u8> {
        (0..n)
            .map(|i| {
                if i + 3 >= n {
                    0
                } else {
                    (mix(seed ^ ((i as u64) << 32)) & 1) as u8
                }
            })
            .collect()
    }

    fn scrambled(k: usize, n: usize, junk: usize, seed: u64) -> (Vec<Vec<i8>>, Vec<usize>) {
        let mut counter = seed;
        let mut next = move || {
            counter = counter.wrapping_add(1);
            mix(counter) as usize
        };
        let cells = n + junk;
        let mut slot: Vec<usize> = (0..cells).collect();
        for i in (1..cells).rev() {
            slot.swap(i, next() % (i + 1));
        }
        let mut words = Vec::new();
        for w in 0..k {
            let coded = encode_levels(&payload(mix(seed ^ (w as u64 + 1)), n));
            let mut row = vec![0i8; cells];
            for (t, &level) in coded.iter().enumerate() {
                row[slot[t]] = level;
            }
            for t in n..cells {
                row[slot[t]] = [-3i8, -1, 1, 3][next() % 4];
            }
            words.push(row);
        }
        (words, slot[..n].to_vec())
    }

    #[test]
    fn the_parity_check_holds_on_a_codeword_and_not_on_random_symbols() {
        let coded = encode_levels(&payload(1, 400));
        let order: Vec<usize> = (0..coded.len()).collect();
        assert!(is_codeword_in_order(&coded, &order));

        let mut broken = coded.clone();
        broken[137] = -broken[137];
        assert!(!is_codeword_in_order(&broken, &order));
    }

    #[test]
    fn the_ordering_of_a_scrambled_block_is_recovered_exactly() {
        let (words, truth) = scrambled(12, 120, 12, 7);
        let got = recover_order(&words, truth.len(), 0).expect("recovers an ordering");
        assert!(
            got.phase_known,
            "the three-zero anchor should fix the phase"
        );
        assert_eq!(got.order, truth);
        for word in &words {
            assert!(is_codeword_in_order(word, &got.order));
        }
    }

    #[test]
    fn the_cells_left_out_are_exactly_the_ones_outside_the_block() {
        let (words, truth) = scrambled(12, 120, 12, 11);
        let got = recover_order(&words, truth.len(), 0).expect("recovers an ordering");
        let mut expected: Vec<usize> = (0..words[0].len()).filter(|j| !truth.contains(j)).collect();
        expected.sort_unstable();
        assert_eq!(got.excluded, expected);
    }

    #[test]
    fn random_symbols_yield_no_ordering() {
        let mut x = 99u32;
        let words: Vec<Vec<i8>> = (0..12)
            .map(|_| {
                (0..132)
                    .map(|_| {
                        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                        [-3i8, -1, 1, 3][((x >> 16) % 4) as usize]
                    })
                    .collect()
            })
            .collect();
        match recover_order(&words, 120, 0) {
            Err(OrderError::NotFound { longest }) => {
                assert!(longest < 20, "random symbols grew a chain of {longest}");
            }
            other => panic!("expected no ordering, got {other:?}"),
        }
    }

    #[test]
    fn two_codewords_are_too_few_to_pin_an_ordering_and_sixteen_are_plenty() {
        // A short signature lets wrong candidates through, so the recovery either fails or
        // returns an ordering that is not the true one. Either way it must not claim success
        // with a wrong answer silently, which `is_codeword_in_order` is the guard against.
        let (few, truth) = scrambled(2, 120, 12, 13);
        if let Ok(got) = recover_order(&few, truth.len(), 0) {
            let honest = few.iter().all(|w| is_codeword_in_order(w, &got.order));
            assert!(
                !honest || got.order == truth,
                "an ordering that re-encodes must be the true one"
            );
        }

        let (many, truth) = scrambled(16, 120, 12, 13);
        let got = recover_order(&many, truth.len(), 0).expect("recovers with 16 codewords");
        assert_eq!(got.order, truth);
    }

    #[test]
    fn a_tolerance_recovers_the_ordering_despite_a_wrong_hard_decision() {
        let (mut words, truth) = scrambled(16, 120, 12, 17);
        // One cell misread in one codeword, which an exact match cannot step over.
        words[5][truth[61]] = -words[5][truth[61]];
        assert!(recover_order(&words, truth.len(), 0).is_err());
        let got = recover_order(&words, truth.len(), 1).expect("recovers with a tolerance of 1");
        assert_eq!(got.order, truth);
    }

    #[test]
    fn bad_input_is_refused() {
        assert_eq!(
            recover_order(&[vec![1i8; 10]], 8, 0),
            Err(OrderError::BadInput)
        );
        assert_eq!(
            recover_order(&[vec![1i8; 10], vec![1i8; 9]], 8, 0),
            Err(OrderError::BadInput)
        );
        let words = vec![vec![1i8; 10], vec![1i8; 10]];
        assert_eq!(recover_order(&words, 11, 0), Err(OrderError::BadInput));
    }
}
