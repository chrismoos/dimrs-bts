use std::sync::LazyLock;

use crate::vselp::lpc::ORDER;
use crate::vselp::spectrum::{ScalarQuantizer, Shaping, Spectrum};

use super::GAIN_LEVELS;

const Q15: f64 = 32768.0;
const Q31: f64 = 2_147_483_648.0;

const RC_QUANT: &[u8] = include_bytes!("../../data/dispatch-rc-quant.bin");
const R0_QUANT: &[u8] = include_bytes!("../../data/dispatch-r0-quant.bin");
const LAG: &[u8] = include_bytes!("../../data/dispatch-lag.bin");
const UNVOICED_CODEBOOK: &[u8] = include_bytes!("../../data/dispatch-uv-codebook.bin");
const VOICED_CODEBOOK: &[u8] = include_bytes!("../../data/dispatch-vcd-codebook.bin");
const GAIN: &[u8] = include_bytes!("../../data/dispatch-gsp0.bin");
const PITCH_INTERP: &[u8] = include_bytes!("../../data/dispatch-pitch-interp.bin");
const LAG_WINDOW: &[u8] = include_bytes!("../../data/dispatch-lag-window.bin");
const HIGHPASS: &[u8] = include_bytes!("../../data/dispatch-highpass.bin");
const SQRT_P0: &[u8] = include_bytes!("../../data/dispatch-sqrt-p0.bin");
const WIDEN: &[u8] = include_bytes!("../../data/postfilter-widen.bin");
const INTERP_WEIGHT: &[u8] = include_bytes!("../../data/dispatch-interp-weight.bin");
const SMOOTHING: &[u8] = include_bytes!("../../data/postfilter-smoothing.bin");

pub(super) const REFLECTION_BITS: [u32; ORDER] = [5, 4, 4, 4, 4, 3, 3, 3, 2, 2];
pub(super) const R0_BITS: u32 = 5;
pub(super) const UNVOICED_CODE_BITS: u32 = 8;
pub(super) const VOICED_CODE_BITS: u32 = 10;
pub(super) const GAIN_BITS: u32 = 5;
pub(super) const LAG_BITS: u32 = 9;
pub(super) const LAG_DELTA_BITS: u32 = 5;
pub(super) const MODE_BITS: u32 = 2;
pub(super) const LAG_OVERSAMPLE: usize = 8;

fn words(blob: &[u8]) -> Vec<i16> {
    blob.as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| i16::from_le_bytes(pair))
        .collect()
}

fn lag_window() -> Vec<f64> {
    LAG_WINDOW
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&word| f64::from(i32::from_le_bytes(word)) / Q31)
        .collect()
}

fn fractions(blob: &[u8]) -> Vec<f64> {
    words(blob)
        .into_iter()
        .map(|word| f64::from(word) / Q15)
        .collect()
}

pub(super) struct Tables {
    pub(super) reflection: [ScalarQuantizer; ORDER],
    pub(super) r0: ScalarQuantizer,
    pub(super) lag: Vec<u32>,
    pub(super) unvoiced_codebook: Vec<f64>,
    pub(super) voiced_codebook: Vec<f64>,
    pub(super) gain: Vec<f64>,
    pub(super) pitch_interp: Vec<f64>,
    pub(super) lag_window: Vec<f64>,
    pub(super) highpass: Vec<f64>,
    pub(super) sqrt_p0: Vec<f64>,
    pub(super) widen: [f64; ORDER],
    pub(super) previous_weight: [f64; 4],
    pub(super) new_weight: [f64; 4],
    pub(super) smoothing: [f64; ORDER + 1],
}

pub(super) static TABLES: LazyLock<Tables> = LazyLock::new(load);

fn load() -> Tables {
    let quantizers = fractions(RC_QUANT);
    let mut offset = 0;
    let reflection = REFLECTION_BITS.map(|bits| {
        let count = (1usize << bits) * 2 - 1;
        let table = ScalarQuantizer::new(quantizers[offset..offset + count].to_vec());
        offset += count;
        table
    });
    assert_eq!(offset, quantizers.len());
    let interpolation = fractions(INTERP_WEIGHT);
    Tables {
        reflection,
        r0: ScalarQuantizer::new(fractions(R0_QUANT)),
        lag: words(LAG).into_iter().map(|word| word as u32).collect(),
        unvoiced_codebook: fractions(UNVOICED_CODEBOOK),
        voiced_codebook: fractions(VOICED_CODEBOOK),
        gain: fractions(GAIN),
        pitch_interp: fractions(PITCH_INTERP),
        lag_window: lag_window(),
        highpass: fractions(HIGHPASS),
        sqrt_p0: fractions(SQRT_P0),
        widen: std::array::from_fn(|index| fractions(WIDEN)[index]),
        previous_weight: std::array::from_fn(|index| interpolation[index]),
        new_weight: std::array::from_fn(|index| interpolation[4 + index]),
        smoothing: std::array::from_fn(|index| fractions(SMOOTHING)[index]),
    }
}

impl Tables {
    pub(super) fn shaping(&self) -> Shaping<'_> {
        Shaping {
            widen: &self.widen,
            smoothing: &self.smoothing,
            previous_weight: &self.previous_weight,
            new_weight: &self.new_weight,
        }
    }

    pub(super) fn spectrum(&self, r0: u8, reflection: &[u8; ORDER]) -> Spectrum {
        let levels = std::array::from_fn(|index| {
            self.reflection[index].level(usize::from(reflection[index]))
        });
        Spectrum::new(levels, self.r0.level(usize::from(r0)), &self.shaping())
    }

    pub(super) fn gains(&self, mode: usize, index: usize) -> (f64, f64) {
        let base = (mode * GAIN_LEVELS + index) * GAIN_VECTOR;
        (self.gain[base], self.gain[base + 1])
    }

    pub(super) fn sqrt_p0(&self, mode: usize, index: usize) -> f64 {
        self.sqrt_p0[(mode - 1) * GAIN_LEVELS + index]
    }
}

const GAIN_VECTOR: usize = 5;

pub(super) const HIGHPASS_SECTIONS: usize = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::{LAG_LEVELS, SUBFRAME_SAMPLES, VOICING_MODES};

    #[test]
    fn table_sizes_match_the_declared_codec_geometry() {
        let tables = &*TABLES;
        assert_eq!(tables.lag.len(), LAG_LEVELS);
        assert_eq!(tables.r0.levels(), 1 << R0_BITS);
        for (quantizer, bits) in tables.reflection.iter().zip(REFLECTION_BITS) {
            assert_eq!(quantizer.levels(), 1 << bits);
        }
        assert_eq!(
            tables.unvoiced_codebook.len(),
            2 * UNVOICED_CODE_BITS as usize * SUBFRAME_SAMPLES
        );
        assert_eq!(
            tables.voiced_codebook.len(),
            VOICED_CODE_BITS as usize * SUBFRAME_SAMPLES
        );
        assert_eq!(tables.gain.len(), VOICING_MODES * GAIN_LEVELS * GAIN_VECTOR);
        assert_eq!(tables.sqrt_p0.len(), (VOICING_MODES - 1) * GAIN_LEVELS);
        assert_eq!(
            tables.pitch_interp.len(),
            crate::vselp::excitation::PITCH_FILTER_TAPS * LAG_OVERSAMPLE
        );
        assert_eq!(tables.lag_window.len(), ORDER);
        assert!(
            tables
                .lag_window
                .windows(2)
                .all(|pair| 0.9 < pair[1] && pair[1] < pair[0] && pair[0] < 1.0),
            "the lag window must taper from just under one, got {:?}",
            tables.lag_window
        );
        assert_eq!(
            tables.highpass.len(),
            HIGHPASS_SECTIONS * crate::vselp::filter::BIQUAD_TAPS
        );
    }

    #[test]
    fn reflection_levels_stay_inside_the_unit_circle_and_rise_with_index() {
        for quantizer in &TABLES.reflection {
            let mut previous = f64::NEG_INFINITY;
            for index in 0..quantizer.levels() {
                let level = quantizer.level(index);
                assert!(level.abs() < 1.0, "level {level} out of range");
                assert!(level > previous, "levels must rise");
                previous = level;
            }
        }
    }

    #[test]
    fn quantize_returns_the_index_whose_level_is_nearest_the_input() {
        let quantizer = &TABLES.reflection[0];
        for index in 0..quantizer.levels() {
            assert_eq!(quantizer.quantize(quantizer.level(index)), index);
        }
        assert_eq!(quantizer.quantize(-1.0), 0);
        assert_eq!(quantizer.quantize(1.0), quantizer.levels() - 1);
    }

    #[test]
    fn lag_table_spans_the_pitch_range_in_oversampled_units() {
        let lag = &TABLES.lag;
        assert!(lag.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(lag[0] as usize / LAG_OVERSAMPLE, 20);
        assert_eq!(lag[LAG_LEVELS - 1] as usize / LAG_OVERSAMPLE, 146);
    }

    #[test]
    fn excitation_basis_vectors_carry_nearly_equal_energy() {
        for book in [&TABLES.unvoiced_codebook, &TABLES.voiced_codebook] {
            let norms: Vec<f64> = book
                .as_chunks::<SUBFRAME_SAMPLES>()
                .0
                .iter()
                .map(|vector| vector.iter().map(|value| value * value).sum::<f64>().sqrt())
                .collect();
            let low = norms.iter().copied().fold(f64::INFINITY, f64::min);
            let high = norms.iter().copied().fold(0.0, f64::max);
            assert!(high / low < 1.4, "norms {low} to {high}");
        }
    }
}
