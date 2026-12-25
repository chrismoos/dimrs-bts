use super::lpc::{Direct, ORDER};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct FilterState([f64; ORDER]);

impl FilterState {
    pub(crate) fn reset(&mut self) {
        self.0.fill(0.0);
    }

    fn push(&mut self, value: f64) {
        self.0.copy_within(..ORDER - 1, 1);
        self.0[0] = value;
    }

    fn weighted(&self, direct: &Direct) -> f64 {
        direct
            .iter()
            .zip(self.0)
            .map(|(coefficient, state)| coefficient * state)
            .sum()
    }
}

pub(crate) fn analysis(
    input: &[f64],
    direct: &Direct,
    state: &mut FilterState,
    output: &mut [f64],
) {
    for (index, &sample) in input.iter().enumerate() {
        output[index] = sample + state.weighted(direct);
        state.push(sample);
    }
}

pub(crate) fn synthesis(
    input: &[f64],
    direct: &Direct,
    state: &mut FilterState,
    output: &mut [f64],
) {
    for (index, &sample) in input.iter().enumerate() {
        let value = sample - state.weighted(direct);
        output[index] = value;
        state.push(value);
    }
}

pub(crate) fn synthesis_zero_state(input: &[f64], direct: &Direct, output: &mut [f64]) {
    let mut state = FilterState::default();
    synthesis(input, direct, &mut state, output);
}

pub(crate) fn synthesis_zero_input(direct: &Direct, state: FilterState, output: &mut [f64]) {
    let mut state = state;
    let silence = vec![0.0; output.len()];
    synthesis(&silence, direct, &mut state, output);
}

#[derive(Clone, Copy)]
pub(crate) struct Biquad {
    inputs: [f64; 2],
    outputs: [f64; 2],
    taps: [f64; BIQUAD_TAPS],
}

pub(crate) const BIQUAD_TAPS: usize = 5;

impl Biquad {
    pub(crate) fn new(taps: &[f64]) -> Self {
        Self {
            inputs: [0.0; 2],
            outputs: [0.0; 2],
            taps: std::array::from_fn(|index| 2.0 * taps[index]),
        }
    }

    pub(crate) fn step(&mut self, input: f64) -> f64 {
        let output = self.taps[0] * self.inputs[1]
            + self.taps[1] * self.inputs[0]
            + self.taps[2] * input
            + self.taps[3] * self.outputs[1]
            + self.taps[4] * self.outputs[0];
        self.inputs[1] = self.inputs[0];
        self.inputs[0] = input;
        self.outputs[1] = self.outputs[0];
        self.outputs[0] = output;
        output
    }
}

pub(crate) fn impulse_response(direct: &Direct, length: usize) -> Vec<f64> {
    let mut input = vec![0.0; length];
    input[0] = 1.0;
    let mut output = vec![0.0; length];
    synthesis_zero_state(&input, direct, &mut output);
    output
}

#[cfg(test)]
mod tests {
    use super::super::lpc::{Reflection, reflection_to_direct};
    use super::*;

    const SAMPLE: Reflection = [-0.7, 0.4, -0.25, 0.2, -0.15, 0.1, -0.07, 0.04, -0.02, 0.01];

    #[test]
    fn analysis_inverts_synthesis_sample_for_sample() {
        let direct = reflection_to_direct(&SAMPLE);
        let excitation: Vec<f64> = (0..64)
            .map(|index| ((index * 37) % 23) as f64 - 11.0)
            .collect();
        let mut speech = vec![0.0; excitation.len()];
        let mut forward = FilterState::default();
        synthesis(&excitation, &direct, &mut forward, &mut speech);
        let mut residual = vec![0.0; excitation.len()];
        let mut inverse = FilterState::default();
        analysis(&speech, &direct, &mut inverse, &mut residual);
        for (actual, expected) in residual.iter().zip(&excitation) {
            assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
        }
    }

    #[test]
    fn zero_state_plus_zero_input_equals_the_full_response() {
        let direct = reflection_to_direct(&SAMPLE);
        let mut state = FilterState::default();
        let mut warm = vec![0.0; 32];
        synthesis(&[1.0; 32], &direct, &mut state, &mut warm);
        let input: Vec<f64> = (0..32).map(|index| (index as f64 * 0.3).sin()).collect();
        let mut combined = vec![0.0; input.len()];
        let mut advancing = state;
        synthesis(&input, &direct, &mut advancing, &mut combined);
        let mut zero_state = vec![0.0; input.len()];
        synthesis_zero_state(&input, &direct, &mut zero_state);
        let mut zero_input = vec![0.0; input.len()];
        synthesis_zero_input(&direct, state, &mut zero_input);
        for index in 0..input.len() {
            let sum = zero_state[index] + zero_input[index];
            assert!((combined[index] - sum).abs() < 1e-9);
        }
    }

    const HIGHPASS: [f64; 2 * BIQUAD_TAPS] = [
        10979.0 / 32768.0,
        -21954.0 / 32768.0,
        10979.0 / 32768.0,
        -14071.0 / 32768.0,
        30347.0 / 32768.0,
        10979.0 / 32768.0,
        -21936.0 / 32768.0,
        10979.0 / 32768.0,
        -15385.0 / 32768.0,
        31632.0 / 32768.0,
    ];

    #[test]
    fn the_input_high_pass_blocks_dc_and_passes_speech_band_energy() {
        let mut sections: [Biquad; 2] = std::array::from_fn(|section| {
            Biquad::new(&HIGHPASS[section * BIQUAD_TAPS..(section + 1) * BIQUAD_TAPS])
        });
        let run = |sections: &mut [Biquad; 2], frequency: f64| {
            let mut energy = 0.0;
            for index in 0..4000 {
                let mut value = if frequency == 0.0 {
                    1.0
                } else {
                    (std::f64::consts::TAU * frequency * index as f64 / 8000.0).sin()
                };
                for section in sections.iter_mut() {
                    value = section.step(value);
                }
                if index > 2000 {
                    energy += value * value;
                }
            }
            energy / 2000.0
        };
        let dc = run(&mut sections, 0.0);
        sections = std::array::from_fn(|section| {
            Biquad::new(&HIGHPASS[section * BIQUAD_TAPS..(section + 1) * BIQUAD_TAPS])
        });
        let speech = run(&mut sections, 800.0);
        assert!(
            speech > 1000.0 * dc,
            "dc {dc} is not rejected against speech band {speech}"
        );
        assert!(speech > 0.05, "speech band is attenuated to {speech}");
    }

    #[test]
    fn impulse_response_starts_at_unity() {
        let direct = reflection_to_direct(&SAMPLE);
        let response = impulse_response(&direct, 8);
        assert_eq!(response[0], 1.0);
        assert!((response[1] + direct[0]).abs() < 1e-12);
    }
}
