use dimrs_coding::speech::{
    Excitation, PrioritizedSpeechFrame, SpeechParameters, UnvoicedSubframe,
};
use num_complex::Complex64;

use crate::{
    CodecError, ENERGY_INDEX_PER_DECADE, ENERGY_REFERENCE_INDEX, ENERGY_REFERENCE_RMS,
    FRAME_SAMPLES, HIGH_PASS_FEEDBACK, LAG_DELTA_CENTER, LPC_ORDER, NEUTRAL_LPC, SAMPLE_RATE,
    SUBFRAMES, prediction, tables,
};

const HISTORY_SAMPLES: usize = 480;
const LPC_WINDOW: usize = 300;
const MIN_PITCH_LAG: usize = 21;
const MAX_PITCH_LAG: usize = 142;
const SILENCE_RMS: f64 = 0.001;
const MAX_ENERGY_INDEX: f64 = 31.0;
const UNVOICED_THRESHOLD: f64 = 0.4;
const STRONG_VOICING_THRESHOLD: f64 = 0.75;
const PITCH_CONTINUITY_WEIGHT: f64 = 0.06;
const PITCH_SMOOTHER: f64 = 0.45;
const PREDICTION_ENERGY_FLOOR: f64 = 1e-12;
const MAX_REFLECTION: f64 = 0.995;
const CORRELATION_LOADING: f64 = 1.0001;
const QUANTIZER_CANDIDATES: usize = 6;
const SPECTRAL_BINS: usize = 64;
const SPECTRAL_MIN_HZ: f64 = 100.0;
const SPECTRAL_MAX_HZ: f64 = 3700.0;
const SPECTRAL_FLOOR: f64 = 1e-8;
const HAMMING_OFFSET: f64 = 0.54;
const HAMMING_SCALE: f64 = 0.46;
const IDLE_EXCITATION_INDEX: u8 = 42;

pub struct Encoder {
    history: [f64; HISTORY_SAMPLES],
    pitch_history: [f64; HISTORY_SAMPLES],
    previous_input: f64,
    previous_output: f64,
    pitch_filter: [f64; 2],
    previous_lag: Option<usize>,
    templates: Vec<SpeechParameters>,
    quantizers: [Vec<Vec<f64>>; 3],
    powers: [[Complex64; LPC_ORDER + 1]; SPECTRAL_BINS],
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    pub fn new() -> Self {
        Self {
            history: [0.0; HISTORY_SAMPLES],
            pitch_history: [0.0; HISTORY_SAMPLES],
            previous_input: 0.0,
            previous_output: 0.0,
            pitch_filter: [0.0; 2],
            previous_lag: None,
            templates: tables::templates(),
            quantizers: std::array::from_fn(|segment| {
                (0..tables::SEGMENT_COUNTS[segment])
                    .map(|index| tables::segment(segment, index))
                    .collect()
            }),
            powers: std::array::from_fn(|bin| {
                let hz = SPECTRAL_MIN_HZ
                    + (SPECTRAL_MAX_HZ - SPECTRAL_MIN_HZ) * bin as f64 / (SPECTRAL_BINS - 1) as f64;
                std::array::from_fn(|order| {
                    Complex64::from_polar(
                        1.0,
                        -std::f64::consts::TAU * hz * order as f64 / f64::from(SAMPLE_RATE),
                    )
                })
            }),
        }
    }

    /// PCM is mono, normalized to full scale, at 8000 samples per second.
    pub fn encode(
        &mut self,
        pcm: &[f32; FRAME_SAMPLES],
    ) -> Result<PrioritizedSpeechFrame, CodecError> {
        if let Some(index) = pcm.iter().position(|sample| !sample.is_finite()) {
            return Err(CodecError::NonFinitePcm { index });
        }
        self.history.copy_within(FRAME_SAMPLES.., 0);
        self.pitch_history.copy_within(FRAME_SAMPLES.., 0);
        let mut energy = 0.0;
        for (index, &sample) in pcm.iter().enumerate() {
            let input = f64::from(sample).clamp(-1.0, 1.0);
            let value = input - self.previous_input + HIGH_PASS_FEEDBACK * self.previous_output;
            self.previous_input = input;
            self.previous_output = value;
            energy += value * value;
            let at = HISTORY_SAMPLES - FRAME_SAMPLES + index;
            self.history[at] = value;
            self.pitch_filter[0] += PITCH_SMOOTHER * (value - self.pitch_filter[0]);
            self.pitch_filter[1] += PITCH_SMOOTHER * (self.pitch_filter[0] - self.pitch_filter[1]);
            self.pitch_history[at] = self.pitch_filter[1];
        }
        let rms = (energy / FRAME_SAMPLES as f64).sqrt();
        let r0 = if rms < SILENCE_RMS {
            0
        } else {
            (ENERGY_REFERENCE_INDEX
                + ENERGY_INDEX_PER_DECADE * (rms / ENERGY_REFERENCE_RMS).log10())
            .round()
            .clamp(0.0, MAX_ENERGY_INDEX) as u8
        };
        if r0 == 0 {
            self.previous_lag = None;
            return Ok(PrioritizedSpeechFrame::from_parameter_bits(
                &SpeechParameters {
                    r0,
                    lpc: NEUTRAL_LPC,
                    soft_interpolation: false,
                    excitation: Excitation::Unvoiced {
                        subframes: [UnvoicedSubframe {
                            code: [IDLE_EXCITATION_INDEX; 3],
                            gain: 0,
                        }; SUBFRAMES],
                        padding: 0,
                    },
                }
                .to_bits()?,
            ));
        }
        let reflection = analyze_lpc(&self.history[HISTORY_SAMPLES - LPC_WINDOW..]);
        let lpc = self.quantize(&reflection);
        let (lag, periodicity) = self.pitch();
        let mode = if periodicity > STRONG_VOICING_THRESHOLD {
            2
        } else if periodicity > UNVOICED_THRESHOLD {
            1
        } else {
            0
        };
        self.previous_lag = (mode != 0).then_some(lag);
        let mut parameters = *self
            .templates
            .iter()
            .filter(|template| match template.excitation {
                Excitation::Unvoiced { .. } => mode == 0,
                Excitation::Voiced { mode: voiced, .. } => voiced as u8 == mode,
            })
            .min_by_key(|template| template.r0.abs_diff(r0))
            .expect("templates include active modes zero, one and two");
        parameters.r0 = r0;
        parameters.lpc = lpc;
        parameters.soft_interpolation = true;
        if let Excitation::Voiced { subframes, .. } = &mut parameters.excitation {
            for subframe in subframes.iter_mut() {
                subframe.lag = LAG_DELTA_CENTER;
            }
            subframes[SUBFRAMES / 2].lag = tables::lag_index(lag);
        }
        Ok(PrioritizedSpeechFrame::from_parameter_bits(
            &parameters.to_bits()?,
        ))
    }

    fn pitch(&self) -> (usize, f64) {
        let mut best = (MIN_PITCH_LAG, 0.0);
        let mut best_score = f64::NEG_INFINITY;
        for lag in MIN_PITCH_LAG..=MAX_PITCH_LAG {
            let mut cross = 0.0;
            let mut energy = [0.0; 2];
            for at in lag..HISTORY_SAMPLES {
                let a = self.pitch_history[at];
                let b = self.pitch_history[at - lag];
                cross += a * b;
                energy[0] += a * a;
                energy[1] += b * b;
            }
            let correlation = cross / (energy[0] * energy[1]).sqrt().max(PREDICTION_ENERGY_FLOOR);
            let penalty = self.previous_lag.map_or(0.0, |previous| {
                PITCH_CONTINUITY_WEIGHT * (lag as f64 / previous as f64).ln().abs()
            });
            if correlation - penalty > best_score {
                best = (lag, correlation);
                best_score = correlation - penalty;
            }
        }
        best
    }

    fn quantize(&self, reflection: &[f64; LPC_ORDER]) -> [u16; 3] {
        let mut offset = 0;
        let candidates: [Vec<usize>; 3] = std::array::from_fn(|segment| {
            let width = tables::SEGMENT_WIDTHS[segment];
            let target = &reflection[offset..offset + width];
            offset += width;
            let mut distances: Vec<_> = self.quantizers[segment]
                .iter()
                .enumerate()
                .map(|(index, values)| {
                    let distance = values
                        .iter()
                        .zip(target)
                        .map(|(a, b)| (a.atanh() - b.atanh()).powi(2))
                        .sum::<f64>();
                    (index, distance)
                })
                .collect();
            distances.sort_unstable_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            distances[..QUANTIZER_CANDIDATES]
                .iter()
                .map(|&(index, _)| index)
                .collect()
        });
        let spectral = |coefficients: [f64; LPC_ORDER + 1]| {
            self.powers.map(|powers| {
                powers
                    .iter()
                    .zip(coefficients)
                    .map(|(power, coefficient)| power * coefficient)
                    .sum::<Complex64>()
                    .norm()
                    .max(SPECTRAL_FLOOR)
                    .ln()
            })
        };
        let target = spectral(prediction(reflection));
        let mut winner = NEUTRAL_LPC;
        let mut distance = f64::INFINITY;
        for &first in &candidates[0] {
            for &second in &candidates[1] {
                for &third in &candidates[2] {
                    let indexes = [first as u16, second as u16, third as u16];
                    let actual = spectral(prediction(&tables::reflection(indexes)));
                    let error = actual
                        .iter()
                        .zip(target)
                        .map(|(a, b)| (a - b).powi(2))
                        .sum::<f64>();
                    if error < distance {
                        distance = error;
                        winner = indexes;
                    }
                }
            }
        }
        winner
    }
}

fn analyze_lpc(window: &[f64]) -> [f64; LPC_ORDER] {
    let tapered: Vec<_> = window
        .iter()
        .enumerate()
        .map(|(index, sample)| {
            sample
                * (HAMMING_OFFSET
                    - HAMMING_SCALE
                        * (std::f64::consts::TAU * index as f64 / (window.len() - 1) as f64).cos())
        })
        .collect();
    let mut correlation: [f64; LPC_ORDER + 1] = std::array::from_fn(|lag| {
        tapered[lag..]
            .iter()
            .zip(&tapered)
            .map(|(a, b)| a * b)
            .sum()
    });
    correlation[0] *= CORRELATION_LOADING;
    let mut error = correlation[0].max(PREDICTION_ENERGY_FLOOR);
    let mut coefficients = [0.0; LPC_ORDER + 1];
    coefficients[0] = 1.0;
    let mut reflection = [0.0; LPC_ORDER];
    for order in 1..=LPC_ORDER {
        let cross: f64 = (1..order)
            .map(|at| coefficients[at] * correlation[order - at])
            .sum();
        let value = (-(correlation[order] + cross) / error).clamp(-MAX_REFLECTION, MAX_REFLECTION);
        reflection[order - 1] = value;
        let previous = coefficients;
        for at in 1..=order {
            coefficients[at] = previous[at] + value * previous[order - at];
        }
        error = (error * (1.0 - value * value)).max(PREDICTION_ENERGY_FLOOR);
    }
    reflection
}
