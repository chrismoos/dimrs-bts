use crate::vselp::excitation::{Codebook, PitchFilter, PitchHistory};
use crate::vselp::filter::{
    BIQUAD_TAPS, Biquad, FilterState, analysis, impulse_response, synthesis, synthesis_zero_input,
};
use crate::vselp::lpc::{
    Direct, ORDER, Reflection, autocorrelation, autocorrelation_to_reflection, reflection_to_direct,
};

use super::frame::{Excitation, Parameters, UnvoicedSubframe, VoicedMode, VoicedSubframe};
use super::tables::{HIGHPASS_SECTIONS, LAG_OVERSAMPLE, TABLES};
use super::{FRAME_SAMPLES, GAIN_LEVELS, LAG_LEVELS, PITCH_HISTORY, SUBFRAME_SAMPLES, SUBFRAMES};
use crate::vselp::spectrum::{ENERGY_NORM, GAIN_SCALE, Spectrum, SubframeSpectrum, interpolate};

const LAG_DELTA_CENTER: i32 = 16;
const LAG_DELTA_LEVELS: i32 = 32;
const LAG_SHORTLIST: usize = 16;
const VOICED_THRESHOLD: f64 = 0.3;
const ANALYSIS_WINDOW: usize = FRAME_SAMPLES + SUBFRAME_SAMPLES;
const WEIGHT_FACTOR: f64 = 0.8;
const ENERGY_FLOOR: f64 = 1e-30;
const CORRELATION_FLOOR: f64 = 1e-12;
const MAX_GAIN_BIAS: f64 = std::f64::consts::SQRT_2;
const ENERGY_FRACTION_FLOOR: f64 = 1.0;
const MIN_PITCH_SAMPLES: usize = 20;
const MAX_PITCH_SAMPLES: usize = 146;
const UNVOICED_PASSES: usize = 3;
const HAMMING_OFFSET: f64 = 0.54;
const HAMMING_SCALE: f64 = 0.46;

fn energy(samples: &[f64]) -> f64 {
    samples.iter().map(|value| value * value).sum()
}

fn dot(left: &[f64], right: &[f64]) -> f64 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

fn bandwidth_expanded(direct: &Direct, factor: f64) -> Direct {
    let mut scaled = *direct;
    let mut power = factor;
    for coefficient in scaled.iter_mut() {
        *coefficient *= power;
        power *= factor;
    }
    scaled
}

fn unvoiced_book(book: usize) -> &'static [f64] {
    let stride = TABLES.unvoiced_codebook.len() / 2;
    &TABLES.unvoiced_codebook[book * stride..(book + 1) * stride]
}

struct Quantized {
    r0: u8,
    reflection_index: [u8; ORDER],
    direct: Direct,
}

impl Quantized {
    fn spectrum(&self) -> Spectrum {
        TABLES.spectrum(self.r0, &self.reflection_index)
    }
}

struct SearchInput {
    frame: Vec<f64>,
    spectra: [SubframeSpectrum; SUBFRAMES],
    responses: Vec<Vec<f64>>,
    residual_energy: Vec<f64>,
}

impl SearchInput {
    fn speech(&self, subframe: usize) -> &[f64] {
        &self.frame[subframe * SUBFRAME_SAMPLES..(subframe + 1) * SUBFRAME_SAMPLES]
    }
}

#[derive(Clone)]
struct SearchState {
    pitch: PitchHistory,
    synthesis: FilterState,
}

struct Contribution {
    shape: Vec<f64>,
    filtered: Vec<f64>,
    scale: f64,
    raw: f64,
}

impl Contribution {
    fn inner(&self, other: &Self) -> f64 {
        dot(&self.shape, &other.shape)
    }
}

impl Contribution {
    fn new(shape: Vec<f64>, response: &[f64], residual: f64) -> Self {
        let norm = energy(&shape).sqrt();
        let scale = if norm <= ENERGY_FLOOR {
            0.0
        } else {
            residual * GAIN_SCALE * ENERGY_NORM / norm
        };
        Self {
            filtered: convolve(&shape, response),
            raw: energy(&shape),
            shape,
            scale,
        }
    }
}

pub struct Encoder {
    window: [f64; ANALYSIS_WINDOW],
    highpass: [Biquad; HIGHPASS_SECTIONS],
    state: SearchState,
    previous: Spectrum,
    speech_analysis: FilterState,
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    pub fn new() -> Self {
        Self {
            window: [0.0; ANALYSIS_WINDOW],
            highpass: std::array::from_fn(|section| {
                let start = section * BIQUAD_TAPS;
                Biquad::new(&TABLES.highpass[start..start + BIQUAD_TAPS])
            }),
            state: SearchState {
                pitch: PitchHistory::new(PITCH_HISTORY, SUBFRAME_SAMPLES),
                synthesis: FilterState::default(),
            },
            previous: Spectrum::silence(),
            speech_analysis: FilterState::default(),
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn encode(&mut self, pcm: &[f32; FRAME_SAMPLES]) -> Parameters {
        let filtered = *self.advance(pcm);
        let quantized = self.quantize_spectrum(&filtered);
        let frame = filtered[ANALYSIS_WINDOW - FRAME_SAMPLES..].to_vec();
        let (open_lag, voicing) = open_loop_pitch(&filtered, &quantized.direct);
        let new = quantized.spectrum();
        let soft_interpolation = self.prefers_interpolation(&frame, &new);
        let spectra =
            interpolate::<SUBFRAMES>(&self.previous, &new, soft_interpolation, &TABLES.shaping());
        let residual_energy = spectra
            .iter()
            .enumerate()
            .map(|(subframe, spectrum)| {
                let speech = &frame[subframe * SUBFRAME_SAMPLES..(subframe + 1) * SUBFRAME_SAMPLES];
                let mut residual = vec![0.0; SUBFRAME_SAMPLES];
                let mut state = self.speech_analysis;
                analysis(speech, &spectrum.direct, &mut state, &mut residual);
                energy(&residual)
            })
            .collect();
        let input = SearchInput {
            responses: spectra
                .iter()
                .map(|spectrum| {
                    impulse_response(
                        &bandwidth_expanded(&spectrum.direct, WEIGHT_FACTOR),
                        SUBFRAME_SAMPLES,
                    )
                })
                .collect(),
            residual_energy,
            frame,
            spectra,
        };
        let base = self.state.clone();
        let modes: &[Option<VoicedMode>] = if voicing < VOICED_THRESHOLD {
            &[None, Some(VoicedMode::Weak)]
        } else {
            &[
                None,
                Some(VoicedMode::Weak),
                Some(VoicedMode::Medium),
                Some(VoicedMode::Strong),
            ]
        };
        let (_, excitation, state) = modes
            .iter()
            .copied()
            .map(|mode| match mode {
                None => self.search_unvoiced(&input, base.clone()),
                Some(mode) => self.search_voiced(&input, base.clone(), mode, open_lag),
            })
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .expect("at least two voicings are searched");
        self.state = state;
        self.previous = new;
        let mut tail = vec![0.0; FRAME_SAMPLES];
        analysis(
            &input.frame,
            &input.spectra[SUBFRAMES - 1].direct,
            &mut self.speech_analysis,
            &mut tail,
        );
        Parameters {
            r0: quantized.r0,
            reflection: quantized.reflection_index,
            soft_interpolation,
            excitation,
        }
    }

    fn advance(&mut self, pcm: &[f32; FRAME_SAMPLES]) -> &[f64; ANALYSIS_WINDOW] {
        self.window.copy_within(FRAME_SAMPLES.., 0);
        let start = ANALYSIS_WINDOW - FRAME_SAMPLES;
        for (index, &sample) in pcm.iter().enumerate() {
            let mut value = f64::from(sample).clamp(-1.0, 1.0);
            for section in &mut self.highpass {
                value = section.step(value);
            }
            self.window[start + index] = value;
        }
        &self.window
    }

    fn quantize_spectrum(&self, filtered: &[f64]) -> Quantized {
        let window: Vec<f64> = filtered
            .iter()
            .enumerate()
            .map(|(index, sample)| {
                let phase = std::f64::consts::TAU * index as f64 / (ANALYSIS_WINDOW - 1) as f64;
                sample * (HAMMING_OFFSET - HAMMING_SCALE * phase.cos())
            })
            .collect();
        let mut correlation = autocorrelation(&window);
        for (index, value) in correlation.iter_mut().enumerate().skip(1) {
            *value *= TABLES.lag_window[index - 1];
        }
        let reflection = autocorrelation_to_reflection(&correlation);
        let mut reflection_index = [0u8; ORDER];
        let mut quantized: Reflection = [0.0; ORDER];
        for index in 0..ORDER {
            let quantizer = &TABLES.reflection[index];
            let chosen = quantizer.quantize(reflection[index]);
            reflection_index[index] = chosen as u8;
            quantized[index] = quantizer.level(chosen);
        }
        let frame = &filtered[ANALYSIS_WINDOW - FRAME_SAMPLES..];
        let level = (energy(frame) / FRAME_SAMPLES as f64).sqrt();
        Quantized {
            r0: TABLES.r0.quantize(level) as u8,
            reflection_index,
            direct: reflection_to_direct(&quantized),
        }
    }

    fn prefers_interpolation(&self, frame: &[f64], new: &Spectrum) -> bool {
        let cost = |soft: bool| {
            interpolate::<SUBFRAMES>(&self.previous, new, soft, &TABLES.shaping())
                .iter()
                .enumerate()
                .map(|(subframe, spectrum)| {
                    let speech =
                        &frame[subframe * SUBFRAME_SAMPLES..(subframe + 1) * SUBFRAME_SAMPLES];
                    let mut residual = vec![0.0; SUBFRAME_SAMPLES];
                    let mut state = FilterState::default();
                    analysis(speech, &spectrum.direct, &mut state, &mut residual);
                    energy(&residual)
                })
                .sum::<f64>()
        };
        cost(true) < cost(false)
    }

    fn target(&self, speech: &[f64], spectrum: &SubframeSpectrum, state: &SearchState) -> Vec<f64> {
        let mut ringing = vec![0.0; speech.len()];
        synthesis_zero_input(&spectrum.direct, state.synthesis, &mut ringing);
        let difference: Vec<f64> = speech
            .iter()
            .zip(&ringing)
            .map(|(sample, tail)| sample - tail)
            .collect();
        let mut residual = vec![0.0; speech.len()];
        let mut forward = FilterState::default();
        analysis(&difference, &spectrum.direct, &mut forward, &mut residual);
        let mut weighted = vec![0.0; speech.len()];
        let mut shaping = FilterState::default();
        synthesis(
            &residual,
            &bandwidth_expanded(&spectrum.direct, WEIGHT_FACTOR),
            &mut shaping,
            &mut weighted,
        );
        weighted
    }

    fn choose_lag(
        &self,
        candidates: &[usize],
        target: &[f64],
        response: &[f64],
        state: &SearchState,
        filter: &PitchFilter,
    ) -> usize {
        let backward = correlate_backward(target, response);
        let mut shortlist: Vec<(f64, usize)> = candidates
            .iter()
            .map(|&index| {
                let mut probe = state.pitch.clone();
                let adaptive = probe.adaptive(TABLES.lag[index], filter);
                let cross = dot(&backward, adaptive).max(0.0);
                (cross * cross / energy(adaptive).max(ENERGY_FLOOR), index)
            })
            .collect();
        shortlist.sort_by(|left, right| right.0.total_cmp(&left.0));
        shortlist
            .iter()
            .take(LAG_SHORTLIST)
            .map(|&(_, index)| {
                let mut probe = state.pitch.clone();
                let adaptive = probe.adaptive(TABLES.lag[index], filter).to_vec();
                let shaped = convolve(&adaptive, response);
                let cross = dot(target, &shaped).max(0.0);
                (cross * cross / energy(&shaped).max(ENERGY_FLOOR), index)
            })
            .max_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, index)| index)
            .unwrap_or(candidates[0])
    }

    fn commit(&self, excitation: &[f64], spectrum: &SubframeSpectrum, state: &mut SearchState) {
        state.pitch.push(excitation);
        let mut synthesized = vec![0.0; excitation.len()];
        synthesis(
            excitation,
            &spectrum.direct,
            &mut state.synthesis,
            &mut synthesized,
        );
    }

    fn search_unvoiced(
        &self,
        input: &SearchInput,
        mut state: SearchState,
    ) -> (f64, Excitation, SearchState) {
        let books: Vec<Codebook> = (0..2)
            .map(|book| Codebook::new(unvoiced_book(book), SUBFRAME_SAMPLES))
            .collect();
        let mut subframes = [UnvoicedSubframe {
            codes: [0; 2],
            gain: 0,
        }; SUBFRAMES];
        let mut total = 0.0;
        for (subframe, slot) in subframes.iter_mut().enumerate() {
            let spectrum = &input.spectra[subframe];
            let response = &input.responses[subframe];
            let target = self.target(input.speech(subframe), spectrum, &state);
            let filtered: Vec<Vec<Vec<f64>>> = books
                .iter()
                .map(|book| {
                    (0..book.count())
                        .map(|index| convolve(book.vector(index), response))
                        .collect()
                })
                .collect();
            let mut codes = [0u16; 2];
            for _ in 0..UNVOICED_PASSES {
                for book in 0..2 {
                    let other = 1 - book;
                    let mut taken = vec![0.0; SUBFRAME_SAMPLES];
                    accumulate(&filtered[other], codes[other], &mut taken);
                    let remaining: Vec<f64> = target
                        .iter()
                        .zip(&taken)
                        .map(|(value, used)| value - used)
                        .collect();
                    codes[book] = best_code(&filtered[book], &remaining);
                }
            }
            let contributions: Vec<Contribution> = (0..2)
                .map(|book| {
                    let mut shape = vec![0.0; SUBFRAME_SAMPLES];
                    books[book].vector_sum(codes[book], &mut shape);
                    Contribution::new(shape, response, spectrum.residual)
                })
                .collect();
            let (gain, error) = best_gain(
                0,
                &target,
                &contributions[0],
                &contributions[1],
                input.residual_energy[subframe],
            );
            let (first, second) = TABLES.gains(0, usize::from(gain));
            let excitation = mix(&contributions[0], first, &contributions[1], second);
            *slot = UnvoicedSubframe { codes, gain };
            total += error;
            self.commit(&excitation, spectrum, &mut state);
        }
        (total, Excitation::Unvoiced { subframes }, state)
    }

    fn search_voiced(
        &self,
        input: &SearchInput,
        mut state: SearchState,
        mode: VoicedMode,
        open_lag: usize,
    ) -> (f64, Excitation, SearchState) {
        let pitch_filter = PitchFilter::new(&TABLES.pitch_interp, LAG_OVERSAMPLE);
        let book = Codebook::new(&TABLES.voiced_codebook, SUBFRAME_SAMPLES);
        let mut lag_index = nearest_lag_index(open_lag);
        let mut frame_lag = 0u16;
        let mut lag_delta = [0u8; SUBFRAMES - 1];
        let mut subframes = [VoicedSubframe { code: 0, gain: 0 }; SUBFRAMES];
        let mut total = 0.0;
        for subframe in 0..SUBFRAMES {
            let spectrum = &input.spectra[subframe];
            let response = &input.responses[subframe];
            let target = self.target(input.speech(subframe), spectrum, &state);
            let candidates: Vec<usize> = if subframe == 0 {
                (0..LAG_LEVELS).collect()
            } else {
                (0..LAG_DELTA_LEVELS)
                    .map(|delta| {
                        (lag_index as i32 + delta - LAG_DELTA_CENTER)
                            .clamp(0, LAG_LEVELS as i32 - 1) as usize
                    })
                    .collect()
            };
            let chosen = self.choose_lag(&candidates, &target, response, &state, &pitch_filter);
            let adaptive = state
                .pitch
                .adaptive(TABLES.lag[chosen], &pitch_filter)
                .to_vec();
            let pitch = Contribution::new(adaptive, response, spectrum.residual);
            let open_gain = (dot(&target, &pitch.filtered)
                / energy(&pitch.filtered).max(ENERGY_FLOOR))
            .max(0.0);
            let remaining: Vec<f64> = target
                .iter()
                .zip(&pitch.filtered)
                .map(|(value, used)| value - open_gain * used)
                .collect();
            let filtered: Vec<Vec<f64>> = (0..book.count())
                .map(|index| convolve(book.vector(index), response))
                .collect();
            let code = best_code(&filtered, &remaining);
            let mut shape = vec![0.0; SUBFRAME_SAMPLES];
            book.vector_sum(code, &mut shape);
            let coded = Contribution::new(shape, response, spectrum.residual);
            let (gain, error) = best_gain(
                mode.index(),
                &target,
                &pitch,
                &coded,
                input.residual_energy[subframe],
            );
            let (pitch_gain, code_gain) = TABLES.gains(mode.index(), usize::from(gain));
            let excitation = mix(&pitch, pitch_gain, &coded, code_gain);
            if subframe == 0 {
                frame_lag = chosen as u16;
            } else {
                lag_delta[subframe - 1] =
                    (chosen as i32 - lag_index as i32 + LAG_DELTA_CENTER) as u8;
            }
            lag_index = chosen;
            subframes[subframe] = VoicedSubframe { code, gain };
            total += error;
            self.commit(&excitation, spectrum, &mut state);
        }
        (
            total,
            Excitation::Voiced {
                mode,
                lag: frame_lag,
                lag_delta,
                subframes,
            },
            state,
        )
    }
}

fn mix(first: &Contribution, first_gain: f64, second: &Contribution, second_gain: f64) -> Vec<f64> {
    let a = first_gain * first.scale;
    let b = second_gain * second.scale;
    (0..first.shape.len())
        .map(|index| a * first.shape[index] + b * second.shape[index])
        .collect()
}

fn open_loop_pitch(filtered: &[f64], direct: &Direct) -> (usize, f64) {
    let mut residual = vec![0.0; filtered.len()];
    let mut state = FilterState::default();
    analysis(filtered, direct, &mut state, &mut residual);
    let tail = &residual[filtered.len() - FRAME_SAMPLES..];
    let tail_energy = energy(tail);
    let mut best = (MIN_PITCH_SAMPLES, 0.0);
    for lag in MIN_PITCH_SAMPLES..=MAX_PITCH_SAMPLES.min(filtered.len() - FRAME_SAMPLES) {
        let shifted = &residual[filtered.len() - FRAME_SAMPLES - lag..][..FRAME_SAMPLES];
        let cross = dot(tail, shifted);
        let score = cross
            / (tail_energy * energy(shifted))
                .sqrt()
                .max(CORRELATION_FLOOR);
        if score > best.1 {
            best = (lag, score);
        }
    }
    best
}

fn nearest_lag_index(samples: usize) -> usize {
    let target = (samples * LAG_OVERSAMPLE) as u32;
    (0..LAG_LEVELS)
        .min_by_key(|&index| TABLES.lag[index].abs_diff(target))
        .expect("the lag table is not empty")
}

fn convolve(input: &[f64], response: &[f64]) -> Vec<f64> {
    (0..input.len())
        .map(|index| {
            (0..=index)
                .map(|tap| input[index - tap] * response[tap])
                .sum()
        })
        .collect()
}

fn correlate_backward(target: &[f64], response: &[f64]) -> Vec<f64> {
    (0..target.len())
        .map(|index| {
            (index..target.len())
                .map(|at| target[at] * response[at - index])
                .sum()
        })
        .collect()
}

fn accumulate(filtered: &[Vec<f64>], code: u16, out: &mut [f64]) {
    out.fill(0.0);
    for (index, vector) in filtered.iter().enumerate() {
        let sign = if code >> index & 1 == 1 { 1.0 } else { -1.0 };
        for (slot, &value) in out.iter_mut().zip(vector) {
            *slot += sign * value;
        }
    }
}

fn best_code(filtered: &[Vec<f64>], target: &[f64]) -> u16 {
    let count = filtered.len();
    let cross: Vec<f64> = filtered.iter().map(|vector| dot(target, vector)).collect();
    let gram: Vec<Vec<f64>> = (0..count)
        .map(|row| {
            (0..count)
                .map(|column| dot(&filtered[row], &filtered[column]))
                .collect()
        })
        .collect();
    let mut best = (0u16, f64::NEG_INFINITY);
    for code in 0..1u32 << count {
        let sign = |index: usize| if code >> index & 1 == 1 { 1.0 } else { -1.0 };
        let numerator: f64 = cross
            .iter()
            .enumerate()
            .map(|(index, value)| sign(index) * value)
            .sum();
        if numerator <= 0.0 {
            continue;
        }
        let denominator: f64 = gram
            .iter()
            .enumerate()
            .map(|(row, columns)| {
                sign(row)
                    * columns
                        .iter()
                        .enumerate()
                        .map(|(column, value)| sign(column) * value)
                        .sum::<f64>()
            })
            .sum();
        let score = numerator * numerator / denominator.max(ENERGY_FLOOR);
        if score > best.1 {
            best = (code as u16, score);
        }
    }
    best.0
}

fn gain_bias(target: f64, cross: (f64, f64), inner: f64, squares: (f64, f64)) -> f64 {
    let determinant = squares.0 * squares.1 - inner * inner;
    let numerator = target * determinant;
    let denominator = cross.0 * cross.0 * squares.1 - 2.0 * cross.0 * cross.1 * inner
        + cross.1 * cross.1 * squares.0;
    if numerator <= 0.0 || denominator <= 0.0 {
        return 1.0;
    }
    (numerator / denominator).sqrt().clamp(1.0, MAX_GAIN_BIAS)
}

fn best_gain(
    mode: usize,
    target: &[f64],
    first: &Contribution,
    second: &Contribution,
    residual_energy: f64,
) -> (u8, f64) {
    let cross = (dot(target, &first.filtered), dot(target, &second.filtered));
    let squares = (energy(&first.filtered), energy(&second.filtered));
    let inner = dot(&first.filtered, &second.filtered);
    let signal = energy(target);
    let bias = gain_bias(signal, cross, inner, squares);
    let floor = residual_energy * ENERGY_FRACTION_FLOOR;
    let mut best = (0u8, f64::INFINITY, f64::INFINITY);
    let mut loud = (0u8, f64::INFINITY, f64::INFINITY);
    for index in 0..GAIN_LEVELS {
        let (one, two) = TABLES.gains(mode, index);
        let a = one * first.scale;
        let b = two * second.scale;
        let quadratic = a * a * squares.0 + b * b * squares.1 + 2.0 * a * b * inner;
        let linear = a * cross.0 + b * cross.1;
        let biased = quadratic - 2.0 * bias * linear;
        let error = quadratic - 2.0 * linear;
        if biased < best.1 {
            best = (index as u8, biased, error);
        }
        let carried = a * a * first.raw + b * b * second.raw + 2.0 * a * b * first.inner(second);
        if carried >= floor && biased < loud.1 {
            loud = (index as u8, biased, error);
        }
    }
    let chosen = if loud.1.is_finite() { loud } else { best };
    (chosen.0, chosen.2 + signal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::Decoder;

    fn tone(frequency: f64, frame: usize) -> [f32; FRAME_SAMPLES] {
        std::array::from_fn(|index| {
            let at = (frame * FRAME_SAMPLES + index) as f64;
            (0.3 * (std::f64::consts::TAU * frequency * at / 8000.0).sin()) as f32
        })
    }

    fn level(samples: &[f64]) -> f64 {
        (energy(samples) / samples.len() as f64).sqrt()
    }

    #[test]
    fn silence_encodes_to_the_lowest_energy_index() {
        let mut encoder = Encoder::new();
        for _ in 0..4 {
            let parameters = encoder.encode(&[0.0; FRAME_SAMPLES]);
            assert_eq!(parameters.r0, 0);
            assert!(parameters.to_frame().is_ok());
        }
    }

    #[test]
    fn every_encoded_frame_packs_into_the_wire_format() {
        let mut encoder = Encoder::new();
        for frame in 0..12 {
            let parameters = encoder.encode(&tone(180.0, frame));
            let packed = parameters.to_frame().unwrap();
            assert_eq!(Parameters::from_frame(&packed), parameters);
        }
    }

    #[test]
    fn a_periodic_tone_encodes_as_voiced_near_its_period() {
        let mut encoder = Encoder::new();
        let mut last = None;
        for frame in 0..10 {
            last = Some(encoder.encode(&tone(125.0, frame)));
        }
        let Excitation::Voiced { lag, .. } = last.unwrap().excitation else {
            panic!("a 125 Hz tone must encode as voiced");
        };
        let samples = f64::from(TABLES.lag[usize::from(lag)]) / LAG_OVERSAMPLE as f64;
        assert!(
            (samples - 64.0).abs() < 2.0 || (samples - 32.0).abs() < 2.0,
            "lag {samples} samples"
        );
    }

    #[test]
    fn a_round_trip_over_speech_holds_most_of_the_input_level() {
        let wav = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sample-sound.wav"
        ));
        let pcm: Vec<f32> = wav[WAV_HEADER_BYTES..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| f32::from(i16::from_le_bytes(pair)) / 32768.0)
            .collect();
        let mut encoder = Encoder::new();
        let mut decoder = Decoder::new();
        let mut reference = Vec::new();
        let mut decoded = Vec::new();
        for input in pcm.as_chunks::<FRAME_SAMPLES>().0 {
            let parameters = encoder.encode(input);
            assert_eq!(
                Parameters::from_frame(&parameters.to_frame().unwrap()),
                parameters
            );
            let out = decoder.decode(&parameters);
            reference.extend(input.iter().map(|value| f64::from(*value)));
            decoded.extend(out.iter().map(|value| f64::from(*value)));
        }
        let ratio = level(&decoded) / level(&reference);
        assert!(
            (0.5..1.6).contains(&ratio),
            "decoded level is {ratio:.3} of the input"
        );
        let correlation = dot(&reference, &decoded)
            / (energy(&reference) * energy(&decoded))
                .sqrt()
                .max(CORRELATION_FLOOR);
        assert!(correlation > 0.25, "waveform correlation {correlation:.3}");
    }

    const WAV_HEADER_BYTES: usize = 44;
}
