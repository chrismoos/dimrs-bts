//! One 6:1 speech burst holds two terminated trellis blocks and 90 uncoded PAM symbols.

use crate::Bits;
use crate::trellis::{RATE12_OUTPUT, STATES, VAR_FLOOR, next_state};

pub const UNIT_REAL_SYMBOLS: usize = 332;
pub const SHORT_BLOCK_BITS: usize = 24;
pub const LONG_BLOCK_BITS: usize = 174;
pub const UNCODED_BITS: usize = 180;
const FLUSH_BITS: usize = 3;
const HALF_RATE_STEPS: usize = 162;
const AXES: usize = 2;
const SHORT_STEPS: usize = SHORT_BLOCK_BITS + FLUSH_BITS;
const LONG_STEPS: usize = LONG_BLOCK_BITS + FLUSH_BITS;
const GRAY_LEVELS: [i8; 4] = [3, 1, -3, -1];

// Each complex branch uses one of four points with sign(I) XOR inner(I) XOR sign(Q) = 1.
const RATE14_OUTPUT: [[[i8; AXES]; 2]; STATES] = [
    [[-1, -3], [1, 3]],
    [[1, 3], [-1, -3]],
    [[-3, 1], [3, -1]],
    [[3, -1], [-3, 1]],
    [[1, 3], [-1, -3]],
    [[-1, -3], [1, 3]],
    [[3, -1], [-3, 1]],
    [[-3, 1], [3, -1]],
];
const SHORT_COMPLEX: [usize; 25] = [
    0, 93, 25, 131, 57, 3, 96, 28, 134, 60, 6, 99, 31, 137, 63, 9, 102, 34, 140, 66, 12, 112, 37,
    149, 159,
];
const LONG_HALF_COMPLEX: [usize; HALF_RATE_STEPS / AXES] = [
    76, 15, 115, 40, 152, 79, 18, 118, 43, 155, 82, 21, 121, 46, 158, 85, 24, 130, 56, 2, 95, 27,
    133, 59, 5, 98, 30, 136, 62, 8, 101, 33, 139, 65, 11, 104, 36, 148, 75, 14, 114, 39, 151, 78,
    17, 117, 42, 154, 81, 20, 120, 45, 157, 84, 23, 123, 55, 1, 94, 26, 132, 58, 4, 97, 29, 135,
    61, 7, 100, 32, 138, 64, 10, 103, 35, 141, 74, 13, 113, 38, 150,
];
const LONG_COMPLEX: [usize; 13] = [77, 16, 116, 41, 153, 80, 19, 119, 44, 156, 83, 22, 122];
const UNCODED_REAL: [usize; UNCODED_BITS / AXES] = [
    134, 135, 172, 173, 210, 211, 248, 249, 284, 285, 320, 321, 98, 99, 136, 137, 174, 175, 212,
    213, 250, 251, 286, 287, 322, 323, 100, 101, 138, 139, 176, 177, 214, 215, 252, 253, 288, 289,
    324, 325, 102, 103, 140, 141, 178, 179, 216, 217, 254, 255, 290, 291, 326, 327, 104, 105, 142,
    143, 180, 181, 218, 219, 256, 257, 292, 293, 328, 329, 106, 107, 144, 145, 182, 183, 220, 221,
    258, 259, 294, 295, 330, 331, 108, 109, 146, 147, 184, 185, 222, 223,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DispatchSections {
    pub short_block: Bits<SHORT_BLOCK_BITS>,
    pub long_block: Bits<LONG_BLOCK_BITS>,
    /// Sign and inner-level bits for each deinterleaved uncoded PAM symbol.
    pub uncoded: Bits<UNCODED_BITS>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecodedDispatchSections {
    pub sections: DispatchSections,
    pub metric: f32,
}

#[derive(Clone, Copy)]
enum Step {
    Real(usize),
    Complex(usize),
}

const SHORT_TAIL: [usize; 2] = [96, 97];
const LONG_TAIL: [usize; 2] = [94, 95];

fn short_step(step: usize) -> Step {
    if step < SHORT_COMPLEX.len() {
        Step::Complex(SHORT_COMPLEX[step])
    } else {
        Step::Real(SHORT_TAIL[step - SHORT_COMPLEX.len()])
    }
}

fn long_step(step: usize) -> Step {
    if step < HALF_RATE_STEPS {
        Step::Real(AXES * LONG_HALF_COMPLEX[step / AXES] + step % AXES)
    } else if step < HALF_RATE_STEPS + LONG_COMPLEX.len() {
        Step::Complex(LONG_COMPLEX[step - HALF_RATE_STEPS])
    } else {
        Step::Real(LONG_TAIL[step - HALF_RATE_STEPS - LONG_COMPLEX.len()])
    }
}

fn encode_block<const N: usize>(
    bits: &Bits<N>,
    step_at: fn(usize) -> Step,
    output: &mut [i8; UNIT_REAL_SYMBOLS],
) {
    let mut state = 0;
    for step in 0..N + FLUSH_BITS {
        let bit = if step < N { bits[step] } else { 0 };
        match step_at(step) {
            Step::Real(at) => output[at] = RATE12_OUTPUT[state][usize::from(bit)],
            Step::Complex(at) => output[AXES * at..AXES * at + AXES]
                .copy_from_slice(&RATE14_OUTPUT[state][usize::from(bit)]),
        }
        state = next_state(state, bit);
    }
}

pub fn encode(sections: &DispatchSections) -> [i8; UNIT_REAL_SYMBOLS] {
    let mut output = [0; UNIT_REAL_SYMBOLS];
    encode_block(&sections.short_block, short_step, &mut output);
    encode_block(&sections.long_block, long_step, &mut output);
    for (pair, &at) in UNCODED_REAL.iter().enumerate() {
        output[at] = GRAY_LEVELS[sections.uncoded.uint(AXES * pair, AXES) as usize];
    }
    output
}

fn branch_metric(
    rs: &[f32; UNIT_REAL_SYMBOLS],
    variance: &[f32; UNIT_REAL_SYMBOLS],
    step: Step,
    state: usize,
    bit: usize,
) -> f32 {
    match step {
        Step::Real(at) => {
            (rs[at] - f32::from(RATE12_OUTPUT[state][bit])).powi(2) / variance[at].max(VAR_FLOOR)
        }
        Step::Complex(at) => RATE14_OUTPUT[state][bit]
            .iter()
            .enumerate()
            .map(|(axis, &level)| {
                let index = AXES * at + axis;
                (rs[index] - f32::from(level)).powi(2) / variance[index].max(VAR_FLOOR)
            })
            .sum(),
    }
}

struct DecodedBlock<const N: usize> {
    bits: Bits<N>,
    metric: f32,
}

fn decode_block<const N: usize, const STEPS: usize>(
    rs: &[f32; UNIT_REAL_SYMBOLS],
    variance: &[f32; UNIT_REAL_SYMBOLS],
    step_at: fn(usize) -> Step,
) -> DecodedBlock<N> {
    let mut metrics = [f32::INFINITY; STATES];
    metrics[0] = 0.0;
    let mut survivors = [0u8; STEPS];
    for (step, survivor) in survivors.iter_mut().enumerate() {
        let position = step_at(step);
        let mut next = [f32::INFINITY; STATES];
        for (target, metric) in next.iter_mut().enumerate() {
            let lower = target >> 1;
            let upper = lower + STATES / 2;
            let bit = target & 1;
            let via_lower = metrics[lower] + branch_metric(rs, variance, position, lower, bit);
            let via_upper = metrics[upper] + branch_metric(rs, variance, position, upper, bit);
            if via_upper < via_lower {
                *metric = via_upper;
                *survivor |= 1 << target;
            } else {
                *metric = via_lower;
            }
        }
        metrics = next;
    }
    let mut bits = Bits::zeros();
    let mut state = 0;
    for step in (0..STEPS).rev() {
        if step < N {
            bits.set(step, state & 1 != 0);
        }
        let upper = (survivors[step] >> state) & 1;
        state = (state >> 1) + usize::from(upper) * (STATES / 2);
    }
    DecodedBlock {
        bits,
        metric: metrics[0],
    }
}

/// Returns the best terminated paths without validating vocoder parameters.
pub fn decode(
    rs: &[f32; UNIT_REAL_SYMBOLS],
    variance: &[f32; UNIT_REAL_SYMBOLS],
) -> DecodedDispatchSections {
    let short = decode_block::<SHORT_BLOCK_BITS, SHORT_STEPS>(rs, variance, short_step);
    let long = decode_block::<LONG_BLOCK_BITS, LONG_STEPS>(rs, variance, long_step);
    let mut uncoded = Bits::zeros();
    let mut metric = short.metric + long.metric;
    for (pair, &at) in UNCODED_REAL.iter().enumerate() {
        let mut best = 0;
        let mut distance = f32::INFINITY;
        for (index, &level) in GRAY_LEVELS.iter().enumerate() {
            let candidate = (rs[at] - f32::from(level)).powi(2);
            if candidate < distance {
                best = index;
                distance = candidate;
            }
        }
        uncoded.set(AXES * pair, best >> 1 != 0);
        uncoded.set(AXES * pair + 1, best & 1 != 0);
        metric += distance / variance[at].max(VAR_FLOOR);
    }
    DecodedDispatchSections {
        sections: DispatchSections {
            short_block: short.bits,
            long_block: long.bits,
            uncoded,
        },
        metric,
    }
}

pub const FRAME_BITS: usize = 126;
pub const FRAME_BYTES: usize = 16;
pub const FRAMES_PER_UNIT: usize = 3;
const CLASS_A_BITS: usize = 12;
const CLASS_B_BITS: usize = 54;
const CLASS_C_BITS: usize = 60;
const COMMON_WIDTHS: [usize; 13] = [2, 5, 5, 4, 4, 4, 4, 3, 3, 3, 2, 2, 1];
const UNVOICED_WIDTHS: [usize; 12] = [8, 8, 5, 8, 8, 5, 8, 8, 5, 8, 8, 5];
const VOICED_WIDTHS: [usize; 12] = [9, 10, 5, 5, 10, 5, 5, 10, 5, 5, 10, 5];
const UNVOICED_POSITIONS: [usize; FRAME_BITS] = [
    0, 1, 2, 3, 5, 75, 62, 4, 8, 11, 26, 69, 6, 10, 27, 70, 7, 12, 68, 71, 9, 25, 66, 14, 13, 65,
    72, 15, 67, 64, 16, 63, 73, 17, 74, 18, 19, 20, 21, 22, 23, 24, 28, 32, 36, 40, 78, 82, 86, 90,
    94, 98, 102, 106, 110, 114, 118, 122, 42, 46, 50, 54, 58, 29, 33, 37, 41, 79, 83, 87, 91, 95,
    99, 103, 107, 111, 115, 119, 123, 43, 47, 51, 55, 59, 30, 34, 38, 76, 80, 84, 88, 92, 96, 100,
    104, 108, 112, 116, 120, 124, 44, 48, 52, 56, 60, 31, 35, 39, 77, 81, 85, 89, 93, 97, 101, 105,
    109, 113, 117, 121, 125, 45, 49, 53, 57, 61,
];
const VOICED_POSITIONS: [usize; FRAME_BITS] = [
    0, 1, 2, 3, 5, 75, 54, 4, 8, 11, 44, 61, 6, 10, 45, 62, 7, 12, 60, 63, 9, 43, 58, 76, 13, 57,
    64, 77, 59, 56, 78, 55, 65, 79, 66, 80, 81, 82, 83, 84, 85, 42, 14, 15, 16, 17, 18, 19, 20, 21,
    22, 91, 92, 93, 94, 95, 96, 97, 98, 99, 100, 71, 67, 38, 46, 50, 23, 26, 29, 32, 35, 101, 102,
    103, 104, 105, 106, 107, 108, 109, 110, 72, 68, 39, 47, 51, 24, 27, 30, 33, 36, 111, 112, 113,
    114, 115, 116, 117, 118, 119, 120, 73, 69, 40, 48, 52, 25, 28, 31, 34, 37, 121, 122, 123, 124,
    125, 90, 89, 88, 87, 86, 74, 70, 41, 49, 53,
];

fn reverse_fields(bits: &Bits<FRAME_BITS>, voiced: bool) -> Bits<FRAME_BITS> {
    let widths = if voiced {
        &VOICED_WIDTHS
    } else {
        &UNVOICED_WIDTHS
    };
    let mut output = Bits::zeros();
    let mut offset = 0;
    for &width in COMMON_WIDTHS.iter().chain(widths) {
        for bit in 0..width {
            output.set(offset + bit, bits[offset + width - 1 - bit] != 0);
        }
        offset += width;
    }
    output
}

impl DispatchSections {
    /// Native frames use least-significant-bit-first fields in 16 packed bytes.
    pub fn frames(&self) -> [[u8; FRAME_BYTES]; FRAMES_PER_UNIT] {
        std::array::from_fn(|frame| {
            let priority: Bits<FRAME_BITS> = Bits::from_fn(|bit| {
                if bit < CLASS_A_BITS {
                    match frame {
                        0 => self.short_block[bit] != 0,
                        1 => self.short_block[SHORT_BLOCK_BITS - 1 - bit] != 0,
                        _ => self.long_block[LONG_BLOCK_BITS - 1 - bit] != 0,
                    }
                } else if bit < CLASS_A_BITS + CLASS_B_BITS {
                    self.long_block[(bit - CLASS_A_BITS) * FRAMES_PER_UNIT + frame] != 0
                } else {
                    self.uncoded[frame * CLASS_C_BITS + bit - CLASS_A_BITS - CLASS_B_BITS] != 0
                }
            });
            let voiced =
                priority[UNVOICED_POSITIONS[0]] != 0 || priority[UNVOICED_POSITIONS[1]] != 0;
            let positions = if voiced {
                &VOICED_POSITIONS
            } else {
                &UNVOICED_POSITIONS
            };
            let parameters = Bits::from_fn(|bit| priority[positions[bit]] != 0);
            let native = reverse_fields(&parameters, voiced);
            let mut packed = [0; FRAME_BYTES];
            for bit in 0..FRAME_BITS {
                packed[bit / u8::BITS as usize] |= native[bit] << (bit % u8::BITS as usize);
            }
            packed
        })
    }

    pub fn from_frames(frames: &[[u8; FRAME_BYTES]; FRAMES_PER_UNIT]) -> Self {
        let mut sections = Self {
            short_block: Bits::zeros(),
            long_block: Bits::zeros(),
            uncoded: Bits::zeros(),
        };
        for (frame, packed) in frames.iter().enumerate() {
            let native = Bits::from_fn(|bit| {
                packed[bit / u8::BITS as usize] & (1 << (bit % u8::BITS as usize)) != 0
            });
            let voiced = native[0] != 0 || native[1] != 0;
            let parameters = reverse_fields(&native, voiced);
            let positions = if voiced {
                &VOICED_POSITIONS
            } else {
                &UNVOICED_POSITIONS
            };
            let mut priority: Bits<FRAME_BITS> = Bits::zeros();
            for bit in 0..FRAME_BITS {
                priority.set(positions[bit], parameters[bit] != 0);
            }
            for bit in 0..CLASS_A_BITS {
                match frame {
                    0 => sections.short_block.set(bit, priority[bit] != 0),
                    1 => sections
                        .short_block
                        .set(SHORT_BLOCK_BITS - 1 - bit, priority[bit] != 0),
                    _ => sections
                        .long_block
                        .set(LONG_BLOCK_BITS - 1 - bit, priority[bit] != 0),
                }
            }
            for bit in 0..CLASS_B_BITS {
                sections.long_block.set(
                    bit * FRAMES_PER_UNIT + frame,
                    priority[CLASS_A_BITS + bit] != 0,
                );
            }
            for bit in 0..CLASS_C_BITS {
                sections.uncoded.set(
                    frame * CLASS_C_BITS + bit,
                    priority[CLASS_A_BITS + CLASS_B_BITS + bit] != 0,
                );
            }
        }
        sections
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arbitrary_sections_survive_a_low_confidence_protected_symbol_error() {
        const PATTERN_COUNT: usize = 16;
        const LOW_CONFIDENCE_VARIANCE: f32 = 1000.0;
        for (pattern, &position) in SHORT_COMPLEX.iter().take(PATTERN_COUNT).enumerate() {
            let sections = DispatchSections {
                short_block: Bits::from_array(std::array::from_fn(|i| {
                    ((i * (pattern + 1) + pattern) % 7 % 2) as u8
                }))
                .unwrap(),
                long_block: Bits::from_array(std::array::from_fn(|i| {
                    ((i * (pattern + 3) + pattern) % 11 % 2) as u8
                }))
                .unwrap(),
                uncoded: Bits::from_array(std::array::from_fn(|i| ((i + pattern) % 2) as u8))
                    .unwrap(),
            };
            let encoded = encode(&sections);
            let mut rs = encoded.map(f32::from);
            let mut variance = [1.0; UNIT_REAL_SYMBOLS];
            let damaged = AXES * position;
            rs[damaged] = -rs[damaged];
            variance[damaged] = LOW_CONFIDENCE_VARIANCE;
            assert_eq!(decode(&rs, &variance).sections, sections);
        }
    }

    #[test]
    fn native_frames_preserve_all_voicing_modes_through_channel_coding() {
        for mode in 0..4u8 {
            let frames = std::array::from_fn(|frame| {
                let mut packed = std::array::from_fn(|byte| {
                    (byte as u8).wrapping_mul(37).wrapping_add(frame as u8 * 19)
                });
                packed[0] = (packed[0] & !3) | ((mode + frame as u8) % 4);
                packed[FRAME_BYTES - 1] &= 0x3f;
                packed
            });
            let sections = DispatchSections::from_frames(&frames);
            let symbols = encode(&sections).map(f32::from);
            assert_eq!(
                decode(&symbols, &[1.0; UNIT_REAL_SYMBOLS])
                    .sections
                    .frames(),
                frames
            );
        }
    }

    #[test]
    fn maps_cover_every_real_symbol_once() {
        let mut counts = [0u8; UNIT_REAL_SYMBOLS];
        for step in (0..SHORT_STEPS)
            .map(short_step)
            .chain((0..LONG_STEPS).map(long_step))
        {
            match step {
                Step::Real(at) => counts[at] += 1,
                Step::Complex(at) => {
                    counts[AXES * at] += 1;
                    counts[AXES * at + 1] += 1;
                }
            }
        }
        for at in UNCODED_REAL {
            counts[at] += 1;
        }
        assert_eq!(counts, [1; UNIT_REAL_SYMBOLS]);
    }
}
