//! 8 kb/s speech channel coding from US5754734A Figures 4–9 and 14.

mod parameters;

pub use parameters::{
    Excitation, SUBFRAMES, SpeechParameters, UnvoicedSubframe, VoicedMode, VoicedSubframe,
};

use crate::trellis::{RATE12_OUTPUT, STATES, VAR_FLOOR, next_state};
use crate::{Bits, CodingError};

pub const FRAME_BITS: usize = 180;
pub const FRAMES_PER_UNIT: usize = 2;
pub const FRAME_REAL_SYMBOLS: usize = 166;
pub const UNIT_REAL_SYMBOLS: usize = FRAME_REAL_SYMBOLS * FRAMES_PER_UNIT;
const COMPLEX_AXES: usize = 2;
pub const CLASS_I_BITS: usize = 35;
const CLASS_II_BITS: usize = 11;
const CLASS_III_BITS: usize = 44;
const CLASS_IV_BITS: usize = 40;
const CLASS_V_BITS: usize = 50;
const PROTECTED_BITS: usize = CLASS_I_BITS + CLASS_II_BITS + CLASS_III_BITS;
const CLASS_IV_START: usize = PROTECTED_BITS;
const CLASS_V_START: usize = CLASS_IV_START + CLASS_IV_BITS;
const CRC_BITS: usize = 6;
const FRAME_CRC_BITS: usize = CRC_BITS / FRAMES_PER_UNIT;
const CRC_POLYNOMIAL: u8 = 0x21;
const CRC_MASK: u8 = (1 << CRC_BITS) - 1;
const FLUSH_BITS: usize = 3;
const STEPS: usize = PROTECTED_BITS + FRAME_CRC_BITS + FLUSH_BITS;
const RATE13_END: usize = CLASS_III_BITS + CLASS_V_BITS;
const CODED_REAL_SYMBOLS: usize = CLASS_III_BITS + COMPLEX_AXES * CLASS_V_BITS + FLUSH_BITS - 1;
const STATE_MASK: u8 = STATES as u8 - 1;
const UNCODED_DECISION_SHIFT: usize = 3;
const GRAY_LEVELS: [i8; 4] = [3, 1, -3, -1];

const _: () = assert!(CLASS_V_START + CLASS_V_BITS == FRAME_BITS);
const _: () = assert!(CODED_REAL_SYMBOLS + CLASS_IV_BITS / 2 == FRAME_REAL_SYMBOLS);
const _: () = assert!(STATES == 1 << UNCODED_DECISION_SHIFT);

// US5754734A Figure 8 maps the coded bit and one uncoded Class V bit to a complex symbol.
const RATE13_OUTPUT: [[[[i8; COMPLEX_AXES]; 2]; 2]; STATES] = [
    [[[-3, -3], [-3, -1]], [[1, 3], [1, 1]]],
    [[[-3, 3], [-3, 1]], [[1, -3], [1, -1]]],
    [[[-1, -3], [-1, -1]], [[3, 3], [3, 1]]],
    [[[-1, 3], [-1, 1]], [[3, -3], [3, -1]]],
    [[[1, 3], [1, 1]], [[-3, -3], [-3, -1]]],
    [[[1, -3], [1, -1]], [[-3, 3], [-3, 1]]],
    [[[3, 3], [3, 1]], [[-1, -3], [-1, -1]]],
    [[[3, -3], [3, -1]], [[-1, 3], [-1, 1]]],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrioritizedSpeechFrame(Bits<FRAME_BITS>);

impl PrioritizedSpeechFrame {
    /// Bits follow the voiced/unvoiced sensitivity order, not the vocoder parameter order.
    pub fn from_prioritized_bits(bits: Bits<FRAME_BITS>) -> Self {
        Self(bits)
    }

    /// Zero-gain 8 kb/s idle parameters, which handsets play as silence.
    pub fn idle() -> Self {
        const IDLE_BITS: &str = "000000101010011010000000011011000000000000001001011000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
        Self(IDLE_BITS.parse().expect("idle frame has 180 binary digits"))
    }

    pub fn bits(&self) -> &Bits<FRAME_BITS> {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeechUnit {
    /// CRC-6 protects only the first 35 prioritized bits of each frame.
    pub frames: [PrioritizedSpeechFrame; FRAMES_PER_UNIT],
    pub metric: f32,
}

fn crc6(frames: &[PrioritizedSpeechFrame; FRAMES_PER_UNIT]) -> u8 {
    let mut register = 0;
    for frame in frames {
        for bit in &frame.0.as_slice()[..CLASS_I_BITS] {
            let feedback = (register >> (CRC_BITS - 1)) ^ bit;
            register = (register << 1) & CRC_MASK;
            if feedback != 0 {
                register ^= CRC_POLYNOMIAL;
            }
        }
    }
    register
}

fn rate13(step: usize) -> bool {
    (CLASS_III_BITS..RATE13_END).contains(&step)
}

fn encode_frame(frame: &PrioritizedSpeechFrame, crc: u8) -> [i8; FRAME_REAL_SYMBOLS] {
    let mut symbols = [0; FRAME_REAL_SYMBOLS];
    let mut state = 0;
    let mut at = 0;
    for step in 0..STEPS {
        let bit = if step < PROTECTED_BITS {
            frame.0[PROTECTED_BITS - 1 - step]
        } else if step < PROTECTED_BITS + FRAME_CRC_BITS {
            (crc >> (PROTECTED_BITS + FRAME_CRC_BITS - 1 - step)) & 1
        } else {
            0
        };
        if rate13(step) {
            let uncoded = frame.0[CLASS_V_START + step - CLASS_III_BITS];
            symbols[at..at + COMPLEX_AXES]
                .copy_from_slice(&RATE13_OUTPUT[state][usize::from(bit)][usize::from(uncoded)]);
            at += COMPLEX_AXES;
        } else {
            symbols[at] = RATE12_OUTPUT[state][usize::from(bit)];
            at += 1;
        }
        state = next_state(state, bit);
    }
    for bit_pair in 0..CLASS_IV_BITS / COMPLEX_AXES {
        let index = frame
            .0
            .uint(CLASS_IV_START + COMPLEX_AXES * bit_pair, COMPLEX_AXES);
        symbols[CODED_REAL_SYMBOLS + bit_pair] = GRAY_LEVELS[index as usize];
    }
    symbols
}

/// Two 22.5 ms speech frames form one 45 ms unit, without slot-number scrambling.
pub fn encode(frames: &[PrioritizedSpeechFrame; FRAMES_PER_UNIT]) -> [i8; UNIT_REAL_SYMBOLS] {
    let crc = crc6(frames);
    let coded: [[i8; FRAME_REAL_SYMBOLS]; FRAMES_PER_UNIT] = std::array::from_fn(|frame| {
        let shift = FRAME_CRC_BITS * (FRAMES_PER_UNIT - 1 - frame);
        encode_frame(&frames[frame], (crc >> shift) & ((1 << FRAME_CRC_BITS) - 1))
    });
    let mut interleaved = [0; UNIT_REAL_SYMBOLS];
    for (input, output) in INTERLEAVE.into_iter().enumerate() {
        for axis in 0..COMPLEX_AXES {
            let source = COMPLEX_AXES * input + axis;
            interleaved[COMPLEX_AXES * output + axis] =
                coded[source / FRAME_REAL_SYMBOLS][source % FRAME_REAL_SYMBOLS];
        }
    }
    interleaved
}

struct DecodedFrame {
    frame: PrioritizedSpeechFrame,
    crc: u8,
    metric: f32,
}

fn decode_frame(rs: &[f32; FRAME_REAL_SYMBOLS], var: &[f32; FRAME_REAL_SYMBOLS]) -> DecodedFrame {
    let mut survivors = [[0u8; STATES]; STEPS];
    let mut metrics = [f32::INFINITY; STATES];
    metrics[0] = 0.0;
    let mut at = 0;
    for (step, survivor) in survivors.iter_mut().enumerate() {
        let mut next = [f32::INFINITY; STATES];
        for state in 0..STATES {
            for bit in 0..2 {
                let (distance, uncoded) = if rate13(step) {
                    let distances: [f32; 2] = std::array::from_fn(|uncoded| {
                        RATE13_OUTPUT[state][bit][uncoded]
                            .iter()
                            .enumerate()
                            .map(|(axis, &level)| {
                                (rs[at + axis] - f32::from(level)).powi(2)
                                    / var[at + axis].max(VAR_FLOOR)
                            })
                            .sum()
                    });
                    let uncoded = usize::from(distances[1] < distances[0]);
                    (distances[uncoded], uncoded as u8)
                } else {
                    (
                        (rs[at] - f32::from(RATE12_OUTPUT[state][bit])).powi(2)
                            / var[at].max(VAR_FLOOR),
                        0,
                    )
                };
                let target = next_state(state, bit as u8);
                let metric = metrics[state] + distance;
                if metric < next[target] {
                    next[target] = metric;
                    survivor[target] = state as u8 | (uncoded << UNCODED_DECISION_SHIFT);
                }
            }
        }
        metrics = next;
        at += if rate13(step) { COMPLEX_AXES } else { 1 };
    }
    let mut frame = Bits::zeros();
    let mut crc = 0;
    let mut state = 0;
    for step in (0..STEPS).rev() {
        let bit = state & 1;
        if step < PROTECTED_BITS {
            frame.set(PROTECTED_BITS - 1 - step, bit != 0);
        } else if step < PROTECTED_BITS + FRAME_CRC_BITS {
            crc |= (bit as u8) << (PROTECTED_BITS + FRAME_CRC_BITS - 1 - step);
        }
        let decision = survivors[step][state];
        if rate13(step) {
            frame.set(
                CLASS_V_START + step - CLASS_III_BITS,
                decision >> UNCODED_DECISION_SHIFT != 0,
            );
        }
        state = usize::from(decision & STATE_MASK);
    }
    let mut metric = metrics[0];
    for bit_pair in 0..CLASS_IV_BITS / COMPLEX_AXES {
        let at = CODED_REAL_SYMBOLS + bit_pair;
        let mut best = f32::INFINITY;
        let mut index = 0;
        for (candidate, &level) in GRAY_LEVELS.iter().enumerate() {
            let distance = (rs[at] - f32::from(level)).powi(2) / var[at].max(VAR_FLOOR);
            if distance < best {
                best = distance;
                index = candidate;
            }
        }
        frame.set_uint(
            CLASS_IV_START + COMPLEX_AXES * bit_pair,
            COMPLEX_AXES,
            index as u64,
        );
        metric += best;
    }
    DecodedFrame {
        frame: PrioritizedSpeechFrame(frame),
        crc,
        metric,
    }
}

/// No-steal speech symbols in transmission order, excluding the four steal flags.
pub fn decode(
    rs: &[f32; UNIT_REAL_SYMBOLS],
    var: &[f32; UNIT_REAL_SYMBOLS],
) -> Result<SpeechUnit, CodingError> {
    for index in 0..UNIT_REAL_SYMBOLS {
        if !rs[index].is_finite() || !var[index].is_finite() {
            return Err(CodingError::NonFiniteInput { index });
        }
    }
    let unpack = |values: &[f32; UNIT_REAL_SYMBOLS], frame: usize| {
        std::array::from_fn(|index| {
            let input = frame * FRAME_REAL_SYMBOLS + index;
            values[COMPLEX_AXES * INTERLEAVE[input / COMPLEX_AXES] + input % COMPLEX_AXES]
        })
    };
    let decoded: [DecodedFrame; FRAMES_PER_UNIT] =
        std::array::from_fn(|frame| decode_frame(&unpack(rs, frame), &unpack(var, frame)));
    let metric = decoded.iter().map(|frame| frame.metric).sum::<f32>();
    if !metric.is_finite() {
        return Err(CodingError::SpeechMetricNotFinite);
    }
    let received = decoded
        .iter()
        .fold(0, |crc, frame| (crc << FRAME_CRC_BITS) | frame.crc);
    let frames = decoded.map(|frame| frame.frame);
    let computed = crc6(&frames);
    if computed != received {
        return Err(CodingError::SpeechCrcMismatch { computed, received });
    }
    Ok(SpeechUnit { frames, metric })
}

// US5754734A Figure 14 maps each input complex symbol to its transmitted position.
const INTERLEAVE: [usize; UNIT_REAL_SYMBOLS / COMPLEX_AXES] = [
    0, 30, 59, 85, 112, 142, 7, 33, 60, 90, 119, 145, 8, 38, 67, 93, 120, 150, 15, 41, 68, 98, 127,
    153, 16, 46, 75, 101, 128, 158, 23, 49, 76, 106, 135, 161, 24, 54, 83, 109, 136, 3, 29, 56, 86,
    115, 141, 4, 34, 63, 89, 116, 146, 11, 37, 64, 94, 123, 149, 12, 42, 71, 97, 124, 154, 19, 45,
    72, 102, 131, 157, 20, 50, 79, 105, 132, 162, 27, 53, 80, 110, 139, 165, 1, 28, 58, 87, 113,
    140, 6, 35, 61, 88, 118, 147, 9, 36, 66, 95, 121, 148, 14, 43, 69, 96, 126, 155, 17, 44, 74,
    103, 129, 156, 22, 51, 77, 104, 134, 163, 25, 52, 82, 111, 137, 164, 2, 31, 57, 84, 114, 143,
    5, 32, 62, 91, 117, 144, 10, 39, 65, 92, 122, 151, 13, 40, 70, 99, 125, 152, 18, 47, 73, 100,
    130, 159, 21, 48, 78, 107, 133, 160, 26, 55, 81, 108, 138,
];

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> [PrioritizedSpeechFrame; FRAMES_PER_UNIT] {
        std::array::from_fn(|frame| {
            PrioritizedSpeechFrame::from_prioritized_bits(Bits::from_fn(|bit| {
                (bit * 7 + frame * 11) % 13 < 6
            }))
        })
    }

    #[test]
    fn varied_frame_pairs_round_trip_with_bounded_noise_and_variance_flooring() {
        let mut random = 1u32;
        for _ in 0..64 {
            let frames = std::array::from_fn(|_| {
                PrioritizedSpeechFrame::from_prioritized_bits(Bits::from_fn(|_| {
                    random = random.wrapping_mul(1664525).wrapping_add(1013904223);
                    random >> 31 != 0
                }))
            });
            let encoded = encode(&frames);
            let rs = encoded.map(f32::from);
            assert_eq!(
                decode(&rs, &[0.0; UNIT_REAL_SYMBOLS]).unwrap().frames,
                frames
            );
            let noisy = std::array::from_fn(|index| rs[index] + (index % 7) as f32 * 0.04 - 0.12);
            let decoded = decode(&noisy, &[0.04; UNIT_REAL_SYMBOLS]).unwrap();
            assert_eq!(decoded.frames, frames);
            assert!(decoded.metric > 0.0);
        }
    }

    #[test]
    fn inconsistent_crc_bits_are_rejected_without_searching_other_paths() {
        let frames = frames();
        let crc = crc6(&frames);
        let mut encoded = encode(&frames);
        let wrong_crc = encode_frame(&frames[0], (crc >> FRAME_CRC_BITS) ^ 1);
        for (source, symbol) in wrong_crc.into_iter().enumerate() {
            encoded[COMPLEX_AXES * INTERLEAVE[source / COMPLEX_AXES] + source % COMPLEX_AXES] =
                symbol;
        }
        assert!(matches!(
            decode(&encoded.map(f32::from), &[1.0; UNIT_REAL_SYMBOLS]),
            Err(CodingError::SpeechCrcMismatch { .. })
        ));
    }

    #[test]
    fn uncoded_speech_bits_are_not_protected_by_the_six_bit_crc() {
        let frames =
            [PrioritizedSpeechFrame::from_prioritized_bits(Bits::zeros()); FRAMES_PER_UNIT];
        let mut symbols = encode(&frames).map(f32::from);
        let at = COMPLEX_AXES * INTERLEAVE[CODED_REAL_SYMBOLS / COMPLEX_AXES];
        symbols[at] = 1.0;
        let decoded = decode(&symbols, &[1.0; UNIT_REAL_SYMBOLS]).unwrap();
        assert_ne!(decoded.frames[0], frames[0]);
        assert_eq!(
            &decoded.frames[0].bits().as_slice()[..CLASS_I_BITS],
            &frames[0].bits().as_slice()[..CLASS_I_BITS]
        );
        assert_eq!(decoded.frames[0].bits()[CLASS_IV_START + 1], 1);
    }

    #[test]
    fn nonfinite_samples_variances_and_overflowing_metrics_cannot_pass_as_speech() {
        let symbols = encode(&frames()).map(f32::from);
        let mut bad = symbols;
        bad[17] = f32::NAN;
        assert_eq!(
            decode(&bad, &[1.0; UNIT_REAL_SYMBOLS]),
            Err(CodingError::NonFiniteInput { index: 17 })
        );
        let mut variance = [1.0; UNIT_REAL_SYMBOLS];
        variance[31] = f32::INFINITY;
        assert_eq!(
            decode(&symbols, &variance),
            Err(CodingError::NonFiniteInput { index: 31 })
        );
        assert_eq!(
            decode(&[f32::MAX; UNIT_REAL_SYMBOLS], &[1.0; UNIT_REAL_SYMBOLS]),
            Err(CodingError::SpeechMetricNotFinite)
        );
    }
}
