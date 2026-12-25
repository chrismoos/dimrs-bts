use dimrs_coding::speech::{Excitation, PrioritizedSpeechFrame, SpeechParameters};

use crate::{
    ENERGY_INDEX_PER_DECADE, ENERGY_REFERENCE_INDEX, ENERGY_REFERENCE_RMS, FRAME_SAMPLES,
    HIGH_PASS_FEEDBACK, LAG_DELTA_CENTER, LPC_ORDER, SAMPLE_RATE, SUBFRAME_SAMPLES, SUBFRAMES,
    prediction, tables,
};

const BANDWIDTH_EXPANSION: f64 = 0.994;
const VOICED_NOISE: f64 = 0.15;
const RMS_FLOOR: f64 = 1e-12;
const MAX_PCM: f64 = 0.95;
const RANDOM_MULTIPLIER: u32 = 1664525;
const RANDOM_INCREMENT: u32 = 1013904223;

pub struct Decoder {
    history: [f64; LPC_ORDER],
    previous_reflection: [f64; LPC_ORDER],
    phase: f64,
    random: u32,
    previous_input: f64,
    previous_output: f64,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self {
            history: [0.0; LPC_ORDER],
            previous_reflection: [0.0; LPC_ORDER],
            phase: 0.0,
            random: 1,
            previous_input: 0.0,
            previous_output: 0.0,
        }
    }

    /// Returns approximate mono PCM at 8000 Hz using synthetic excitation.
    pub fn decode(&mut self, frame: &PrioritizedSpeechFrame) -> [f32; FRAME_SAMPLES] {
        let parameters = SpeechParameters::from_bits(&frame.parameter_bits());
        let reflection = tables::reflection(parameters.lpc);
        if parameters.r0 == 0 {
            self.history.fill(0.0);
            self.previous_reflection = reflection;
            self.previous_input = 0.0;
            self.previous_output = 0.0;
            return [0.0; FRAME_SAMPLES];
        }
        let lags = match parameters.excitation {
            Excitation::Unvoiced { .. } => None,
            Excitation::Voiced { subframes, .. } => {
                let delta = subframes.map(|subframe| i16::from(subframe.lag));
                let center = i16::from(LAG_DELTA_CENTER);
                let middle = SUBFRAMES / 2;
                let mut indexes = [0i16; SUBFRAMES];
                indexes[middle] = delta[middle];
                for index in (0..middle).rev() {
                    indexes[index] = indexes[index + 1] + delta[index] - center;
                }
                for index in middle + 1..SUBFRAMES {
                    indexes[index] = indexes[index - 1] + delta[index] - center;
                }
                Some(indexes.map(|index| tables::lag(index.clamp(0, i16::from(u8::MAX)) as u8)))
            }
        };
        let residual = reflection
            .iter()
            .map(|value| 1.0 - value * value)
            .product::<f64>()
            .sqrt();
        let mut output = [0.0f64; FRAME_SAMPLES];
        for subframe in 0..SUBFRAMES {
            let fraction = if parameters.soft_interpolation {
                (subframe + 1) as f64 / SUBFRAMES as f64
            } else {
                1.0
            };
            let interpolated = std::array::from_fn(|index| {
                self.previous_reflection[index] * (1.0 - fraction) + reflection[index] * fraction
            });
            let mut coefficients = prediction(&interpolated);
            for (order, coefficient) in coefficients.iter_mut().enumerate() {
                *coefficient *= BANDWIDTH_EXPANSION.powi(order as i32);
            }
            for sample in 0..SUBFRAME_SAMPLES {
                self.random = self
                    .random
                    .wrapping_mul(RANDOM_MULTIPLIER)
                    .wrapping_add(RANDOM_INCREMENT);
                let noise = f64::from(self.random) / f64::from(u32::MAX) * 2.0 - 1.0;
                let source = match lags {
                    None => noise,
                    Some(lags) => {
                        self.phase += lags[subframe].recip();
                        let mut pulse = 0.0;
                        if self.phase >= 1.0 {
                            self.phase -= 1.0;
                            pulse = lags[subframe].sqrt();
                        }
                        pulse + VOICED_NOISE * noise
                    }
                };
                let value = residual * source
                    - coefficients[1..]
                        .iter()
                        .zip(self.history)
                        .map(|(coefficient, state)| coefficient * state)
                        .sum::<f64>();
                self.history.copy_within(..LPC_ORDER - 1, 1);
                self.history[0] = value;
                output[subframe * SUBFRAME_SAMPLES + sample] = value;
            }
        }
        self.previous_reflection = reflection;
        let rms = (output.iter().map(|sample| sample * sample).sum::<f64>() / FRAME_SAMPLES as f64)
            .sqrt()
            .max(RMS_FLOOR);
        let target = ENERGY_REFERENCE_RMS
            * 10f64.powf(
                (f64::from(parameters.r0) - ENERGY_REFERENCE_INDEX) / ENERGY_INDEX_PER_DECADE,
            );
        let scale = target / rms;
        let peak = output
            .iter()
            .map(|sample| (sample * scale).abs())
            .fold(0.0f64, f64::max);
        let scale = scale * (MAX_PCM / peak.max(RMS_FLOOR)).min(1.0);
        output.map(|sample| {
            let input = sample * scale;
            let filtered = input - self.previous_input + HIGH_PASS_FEEDBACK * self.previous_output;
            self.previous_input = input;
            self.previous_output = filtered;
            filtered.clamp(-MAX_PCM, MAX_PCM) as f32
        })
    }
}

const _: () = assert!(FRAME_SAMPLES == SUBFRAME_SAMPLES * SUBFRAMES);
const _: () = assert!(SAMPLE_RATE == 8000);
