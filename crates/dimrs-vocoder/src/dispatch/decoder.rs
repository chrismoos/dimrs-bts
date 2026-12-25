use crate::vselp::excitation::{Codebook, PitchFilter, PitchHistory, scale_component};
use crate::vselp::filter::{FilterState, synthesis};
use crate::vselp::postfilter::{PitchPreFilter, SpectralPostFilter};

use super::frame::{Excitation, Parameters};
use super::tables::{LAG_OVERSAMPLE, TABLES};
use super::{FRAME_SAMPLES, LAG_LEVELS, PITCH_HISTORY, SUBFRAME_SAMPLES, SUBFRAMES};
use crate::vselp::spectrum::{Spectrum, interpolate};

const LAG_DELTA_CENTER: i32 = 16;
const FULL_SCALE: f64 = 32768.0;

pub struct Decoder {
    pitch: PitchHistory,
    pre_filter: PitchPreFilter,
    post_filter: SpectralPostFilter,
    synthesis: FilterState,
    previous: Spectrum,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self {
            pitch: PitchHistory::new(PITCH_HISTORY, SUBFRAME_SAMPLES),
            pre_filter: PitchPreFilter::new(PITCH_HISTORY, SUBFRAME_SAMPLES),
            post_filter: SpectralPostFilter::new(),
            synthesis: FilterState::default(),
            previous: Spectrum::silence(),
        }
    }

    pub fn reset(&mut self) {
        self.pitch.reset();
        self.pre_filter.reset();
        self.post_filter.reset();
        self.synthesis.reset();
        self.previous = Spectrum::silence();
    }

    pub fn decode(&mut self, parameters: &Parameters) -> [f32; FRAME_SAMPLES] {
        let new = TABLES.spectrum(parameters.r0, &parameters.reflection);
        let spectra = interpolate::<SUBFRAMES>(
            &self.previous,
            &new,
            parameters.soft_interpolation,
            &TABLES.shaping(),
        );
        let pitch_filter = PitchFilter::new(&TABLES.pitch_interp, LAG_OVERSAMPLE);
        let mut speech = [0.0f64; FRAME_SAMPLES];
        let mut lag_index = 0i32;
        for (subframe, spectrum) in spectra.iter().enumerate() {
            let mut adaptive = [0.0; SUBFRAME_SAMPLES];
            let mut code = [0.0; SUBFRAME_SAMPLES];
            let mut second = [0.0; SUBFRAME_SAMPLES];
            let mut excitation = [0.0; SUBFRAME_SAMPLES];
            let mut lag = None;
            let mut depth = 0.0;
            let mut gain_index = 0;
            match &parameters.excitation {
                Excitation::Unvoiced { subframes } => {
                    let slot = subframes[subframe];
                    let (first_gain, second_gain) = TABLES.gains(0, usize::from(slot.gain));
                    for (book, target) in [(0, &mut code), (1, &mut second)] {
                        let vectors = Codebook::new(unvoiced_book(book), SUBFRAME_SAMPLES);
                        let mut summed = [0.0; SUBFRAME_SAMPLES];
                        vectors.vector_sum(slot.codes[book], &mut summed);
                        let gain = if book == 0 { first_gain } else { second_gain };
                        scale_component(&summed, gain, spectrum.residual, target);
                    }
                    for (slot, (first, next)) in excitation.iter_mut().zip(code.iter().zip(&second))
                    {
                        *slot = first + next;
                    }
                }
                Excitation::Voiced {
                    mode,
                    lag: frame_lag,
                    lag_delta,
                    subframes,
                } => {
                    lag_index = if subframe == 0 {
                        i32::from(*frame_lag)
                    } else {
                        (lag_index + i32::from(lag_delta[subframe - 1]) - LAG_DELTA_CENTER)
                            .clamp(0, LAG_LEVELS as i32 - 1)
                    };
                    let oversampled = TABLES.lag[lag_index as usize];
                    lag = Some(oversampled);
                    let slot = subframes[subframe];
                    gain_index = usize::from(slot.gain);
                    let (pitch_gain, code_gain) = TABLES.gains(mode.index(), gain_index);
                    let vector = self.pitch.adaptive(oversampled, &pitch_filter).to_vec();
                    let applied =
                        scale_component(&vector, pitch_gain, spectrum.residual, &mut adaptive);
                    let vectors = Codebook::new(&TABLES.voiced_codebook, SUBFRAME_SAMPLES);
                    let mut summed = [0.0; SUBFRAME_SAMPLES];
                    vectors.vector_sum(slot.code, &mut summed);
                    scale_component(&summed, code_gain, spectrum.residual, &mut code);
                    depth = TABLES.sqrt_p0(mode.index(), gain_index).min(applied);
                    for (slot, (pitch, stochastic)) in
                        excitation.iter_mut().zip(adaptive.iter().zip(&code))
                    {
                        *slot = pitch + stochastic;
                    }
                }
            }
            let _ = gain_index;
            self.pitch.push(&excitation);
            let mut shaped = [0.0; SUBFRAME_SAMPLES];
            self.pre_filter
                .apply(&excitation, lag, depth, &pitch_filter, &mut shaped);
            let mut synthesized = [0.0; SUBFRAME_SAMPLES];
            synthesis(
                &shaped,
                &spectrum.direct,
                &mut self.synthesis,
                &mut synthesized,
            );
            let output =
                &mut speech[subframe * SUBFRAME_SAMPLES..(subframe + 1) * SUBFRAME_SAMPLES];
            self.post_filter.apply(
                &synthesized,
                &spectrum.post_numerator,
                &spectrum.post_denominator,
                output,
            );
        }
        self.previous = new;
        speech.map(|sample| (sample.clamp(-1.0, 1.0)) as f32)
    }

    pub fn decode_pcm16(&mut self, parameters: &Parameters) -> [i16; FRAME_SAMPLES] {
        self.decode(parameters).map(|sample| {
            (f64::from(sample) * FULL_SCALE)
                .round()
                .clamp(-32768.0, 32767.0) as i16
        })
    }
}

fn unvoiced_book(book: usize) -> &'static [f64] {
    let stride = TABLES.unvoiced_codebook.len() / 2;
    &TABLES.unvoiced_codebook[book * stride..(book + 1) * stride]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::SUBFRAMES;
    use crate::dispatch::frame::{UnvoicedSubframe, VoicedMode, VoicedSubframe};

    #[test]
    fn silence_parameters_decode_to_a_quiet_frame() {
        let mut decoder = Decoder::new();
        for _ in 0..4 {
            let speech = decoder.decode(&Parameters::silence());
            let peak = speech
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            assert!(peak < 1e-3, "peak {peak}");
        }
    }

    #[test]
    fn voiced_frames_are_periodic_at_the_decoded_lag() {
        let mut decoder = Decoder::new();
        let lag_index = 200;
        let parameters = Parameters {
            r0: 24,
            reflection: [16, 8, 8, 8, 8, 4, 4, 4, 2, 2],
            soft_interpolation: false,
            excitation: Excitation::Voiced {
                mode: VoicedMode::Strong,
                lag: lag_index,
                lag_delta: [16; SUBFRAMES - 1],
                subframes: [VoicedSubframe {
                    code: 341,
                    gain: 28,
                }; SUBFRAMES],
            },
        };
        let mut last = [0.0; FRAME_SAMPLES];
        for _ in 0..8 {
            last = decoder.decode(&parameters);
        }
        let period = (TABLES.lag[usize::from(lag_index)] as usize) / LAG_OVERSAMPLE;
        let correlation = |shift: usize| {
            let count = FRAME_SAMPLES - shift;
            let cross: f64 = (0..count)
                .map(|index| f64::from(last[index]) * f64::from(last[index + shift]))
                .sum();
            let energy: f64 = last
                .iter()
                .map(|value| f64::from(*value) * f64::from(*value))
                .sum();
            cross / energy
        };
        assert!(
            correlation(period) > correlation(period / 2) + 0.1,
            "lag {period} not dominant"
        );
    }

    #[test]
    fn unvoiced_output_level_tracks_the_energy_index() {
        let mut quiet = Decoder::new();
        let mut loud = Decoder::new();
        let make = |r0| Parameters {
            r0,
            reflection: [16, 8, 8, 8, 8, 4, 4, 4, 2, 2],
            soft_interpolation: false,
            excitation: Excitation::Unvoiced {
                subframes: [UnvoicedSubframe {
                    codes: [173, 92],
                    gain: 24,
                }; SUBFRAMES],
            },
        };
        let rms = |decoder: &mut Decoder, r0| {
            let mut last = 0.0;
            for _ in 0..6 {
                let speech = decoder.decode(&make(r0));
                last = (speech
                    .iter()
                    .map(|s| f64::from(*s) * f64::from(*s))
                    .sum::<f64>()
                    / FRAME_SAMPLES as f64)
                    .sqrt();
            }
            last
        };
        let low = rms(&mut quiet, 12);
        let high = rms(&mut loud, 24);
        assert!(high > low * 4.0, "low {low} high {high}");
    }
}
