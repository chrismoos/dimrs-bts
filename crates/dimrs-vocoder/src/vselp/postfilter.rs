use super::excitation::{PITCH_FILTER_TAPS, PitchFilter};
use super::filter::{FilterState, analysis, synthesis};
use super::lpc::Direct;

const PITCH_DEPTH: f64 = 0.3;
const POST_EMPHASIS: f64 = 0.45;
const AGC_RATE: f64 = 0.012_5;
const ENERGY_FLOOR: f64 = 1e-30;
const MAX_SPECTRAL_GAIN: f64 = 4.0;
const MAX_PITCH_GAIN: f64 = 2.0;

fn energy(samples: &[f64]) -> f64 {
    samples.iter().map(|value| value * value).sum()
}

fn matching_gain(target: f64, actual: f64, limit: f64) -> f64 {
    if actual <= ENERGY_FLOOR {
        0.0
    } else {
        (target / actual).sqrt().min(limit)
    }
}

pub(crate) struct PitchPreFilter {
    samples: Vec<f64>,
    history: usize,
    subframe: usize,
}

impl PitchPreFilter {
    pub(crate) fn new(history: usize, subframe: usize) -> Self {
        Self {
            samples: vec![0.0; history + subframe],
            history,
            subframe,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.samples.fill(0.0);
    }

    pub(crate) fn apply(
        &mut self,
        excitation: &[f64],
        lag: Option<u32>,
        depth: f64,
        filter: &PitchFilter,
        output: &mut [f64],
    ) {
        let Some(lag) = lag else {
            self.samples.copy_within(self.subframe..self.history, 0);
            let start = self.history - self.subframe;
            self.samples[start..self.history].copy_from_slice(excitation);
            output.copy_from_slice(excitation);
            return;
        };
        let target = energy(excitation);
        let scale = depth * PITCH_DEPTH;
        let (whole, phase) = filter.split(lag);
        let taps: Vec<f64> = (0..PITCH_FILTER_TAPS)
            .map(|tap| filter.tap_value(tap, phase) * scale)
            .collect();
        for (index, &sample) in excitation.iter().enumerate() {
            let at = self.history + index;
            let mut value = sample;
            for (tap, &coefficient) in taps.iter().enumerate() {
                let source = at - whole - PITCH_FILTER_TAPS / 2 + tap;
                value += self.samples[source] * coefficient;
            }
            self.samples[at] = value;
        }
        let filtered = &self.samples[self.history..self.history + self.subframe];
        let gain = matching_gain(target, energy(filtered), MAX_PITCH_GAIN);
        for (slot, &value) in output.iter_mut().zip(filtered) {
            *slot = value * gain;
        }
        self.samples.copy_within(self.subframe.., 0);
    }
}

pub(crate) struct SpectralPostFilter {
    numerator: FilterState,
    denominator: FilterState,
    emphasis: f64,
    gain: f64,
}

impl Default for SpectralPostFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectralPostFilter {
    pub(crate) fn new() -> Self {
        Self {
            numerator: FilterState::default(),
            denominator: FilterState::default(),
            emphasis: 0.0,
            gain: 0.0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.numerator.reset();
        self.denominator.reset();
        self.emphasis = 0.0;
        self.gain = 0.0;
    }

    pub(crate) fn apply(
        &mut self,
        input: &[f64],
        numerator: &Direct,
        denominator: &Direct,
        output: &mut [f64],
    ) {
        let target = energy(input);
        analysis(input, numerator, &mut self.numerator, output);
        let shaped = output.to_vec();
        synthesis(&shaped, denominator, &mut self.denominator, output);
        for value in output.iter_mut() {
            let emphasized = *value - POST_EMPHASIS * self.emphasis;
            self.emphasis = *value;
            *value = emphasized;
        }
        let matched = matching_gain(target, energy(output), MAX_SPECTRAL_GAIN);
        for value in output.iter_mut() {
            self.gain += AGC_RATE * (matched - self.gain);
            *value *= self.gain;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::lpc::{ORDER, Reflection, reflection_to_direct};
    use super::*;

    const FLAT: Reflection = [0.0; ORDER];

    #[test]
    fn a_flat_post_filter_preserves_energy_once_the_gain_settles() {
        let direct = reflection_to_direct(&FLAT);
        let mut post = SpectralPostFilter::new();
        let input: Vec<f64> = (0..400).map(|index| (index as f64 * 0.7).sin()).collect();
        let mut output = vec![0.0; 40];
        let mut last = 0.0;
        for block in input.chunks(40) {
            post.apply(block, &direct, &direct, &mut output);
            last = energy(&output) / energy(block);
        }
        assert!(last > 0.5 && last < 1.5, "energy ratio {last}");
    }

    #[test]
    fn unvoiced_pitch_pre_filter_passes_excitation_through_unchanged() {
        let coefficients = vec![0.0; PITCH_FILTER_TAPS * 8];
        let filter = PitchFilter::new(&coefficients, 8);
        let mut pre = PitchPreFilter::new(160, 8);
        let excitation = [1.0, -2.0, 3.0, -4.0, 5.0, -6.0, 7.0, -8.0];
        let mut output = [0.0; 8];
        pre.apply(&excitation, None, 0.0, &filter, &mut output);
        assert_eq!(output, excitation);
    }
}
