//! LPC vectors hold scalar-quantizer byte indexes. Reflection and lag tables use little-endian i16.
//! Excitation templates store 180 parameter bits MSB first, followed by four padding bits.

use dimrs_coding::{Bits, speech::SpeechParameters};

use crate::LPC_ORDER;

const LPC_TABLE: &[u8] = include_bytes!("../data/lpc-vq.bin");
const REFLECTION_TABLE: &[u8] = include_bytes!("../data/reflection.bin");
const LAG_TABLE: &[u8] = include_bytes!("../data/lag.bin");
const TEMPLATES: &[u8] = include_bytes!("../data/excitation-templates.bin");
const PARAMETER_BYTES: usize = 23;
pub(super) const SEGMENT_WIDTHS: [usize; 3] = [3, 3, 4];
pub(super) const SEGMENT_COUNTS: [usize; 3] = [2048, 512, 256];
const SEGMENT_OFFSETS: [usize; 3] = [0, 6144, 7680];
const Q15_SCALE: f64 = 32768.0;
const LAG_FRACTION: f64 = 6.0;

fn word(data: &[u8], index: usize) -> i16 {
    i16::from_le_bytes([data[index * 2], data[index * 2 + 1]])
}

pub(super) fn segment(segment: usize, index: usize) -> Vec<f64> {
    let start = SEGMENT_OFFSETS[segment] + index * SEGMENT_WIDTHS[segment];
    LPC_TABLE[start..start + SEGMENT_WIDTHS[segment]]
        .iter()
        .map(|&index| f64::from(word(REFLECTION_TABLE, usize::from(index))) / Q15_SCALE)
        .collect()
}

pub(super) fn reflection(indexes: [u16; 3]) -> [f64; LPC_ORDER] {
    let mut coefficients = [0.0; LPC_ORDER];
    let mut at = 0;
    for (index, code) in indexes.into_iter().enumerate() {
        for value in segment(index, usize::from(code)) {
            coefficients[at] = value;
            at += 1;
        }
    }
    coefficients
}

pub(super) fn lag(index: u8) -> f64 {
    f64::from(word(LAG_TABLE, usize::from(index))) / LAG_FRACTION
}

pub(super) fn lag_index(samples: usize) -> u8 {
    (u8::MIN..=u8::MAX)
        .min_by(|&a, &b| {
            (lag(a) - samples as f64)
                .abs()
                .total_cmp(&(lag(b) - samples as f64).abs())
        })
        .expect("the lag table has 256 entries")
}

pub(super) fn templates() -> Vec<SpeechParameters> {
    TEMPLATES
        .as_chunks::<PARAMETER_BYTES>()
        .0
        .iter()
        .map(|bytes| {
            SpeechParameters::from_bits(&Bits::from_fn(|index| {
                bytes[index / 8] & (1 << (7 - index % 8)) != 0
            }))
        })
        .collect()
}
