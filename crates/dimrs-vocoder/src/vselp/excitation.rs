pub(crate) const PITCH_FILTER_TAPS: usize = 10;

pub(crate) fn scale_component(vector: &[f64], gain: f64, residual: f64, out: &mut [f64]) -> f64 {
    const ENERGY_FLOOR: f64 = 1e-30;
    let norm = vector.iter().map(|value| value * value).sum::<f64>().sqrt();
    if norm <= ENERGY_FLOOR {
        out.fill(0.0);
        return 0.0;
    }
    let applied =
        gain * residual * crate::vselp::spectrum::GAIN_SCALE * crate::vselp::spectrum::ENERGY_NORM
            / norm;
    for (slot, &value) in out.iter_mut().zip(vector) {
        *slot = applied * value;
    }
    gain * residual * crate::vselp::spectrum::GAIN_SCALE / norm
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Codebook<'a> {
    vectors: &'a [f64],
    length: usize,
}

impl<'a> Codebook<'a> {
    pub(crate) fn new(vectors: &'a [f64], length: usize) -> Self {
        debug_assert!(vectors.len().is_multiple_of(length));
        Self { vectors, length }
    }

    pub(crate) fn count(&self) -> usize {
        self.vectors.len() / self.length
    }

    pub(crate) fn vector(&self, index: usize) -> &'a [f64] {
        &self.vectors[index * self.length..(index + 1) * self.length]
    }

    pub(crate) fn vector_sum(&self, code: u16, out: &mut [f64]) {
        out.fill(0.0);
        for index in 0..self.count() {
            let sign = if code >> index & 1 == 1 { 1.0 } else { -1.0 };
            for (value, &basis) in out.iter_mut().zip(self.vector(index)) {
                *value += sign * basis;
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PitchFilter<'a> {
    coefficients: &'a [f64],
    oversample: usize,
}

impl<'a> PitchFilter<'a> {
    pub(crate) fn new(coefficients: &'a [f64], oversample: usize) -> Self {
        debug_assert_eq!(coefficients.len(), PITCH_FILTER_TAPS * oversample);
        Self {
            coefficients,
            oversample,
        }
    }

    pub(crate) fn tap_value(&self, tap: usize, phase: usize) -> f64 {
        self.coefficients[tap * self.oversample + phase]
    }

    pub(crate) fn split(&self, lag: u32) -> (usize, usize) {
        (
            (lag / self.oversample as u32) as usize,
            (lag % self.oversample as u32) as usize,
        )
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PitchHistory {
    samples: Vec<f64>,
    history: usize,
    subframe: usize,
}

impl PitchHistory {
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

    pub(crate) fn adaptive(&mut self, lag: u32, filter: &PitchFilter) -> &[f64] {
        let base = self.history;
        let mut filled = 0;
        let mut running = lag;
        while filled < self.subframe {
            let (whole, phase) = filter.split(running);
            let limit = whole.min(self.subframe);
            let count = limit
                .saturating_sub(filled)
                .max(1)
                .min(self.subframe - filled);
            for offset in filled..filled + count {
                let at = base + offset;
                self.samples[at] = if phase == 0 {
                    self.samples[at - whole]
                } else {
                    (0..PITCH_FILTER_TAPS)
                        .map(|tap| {
                            let source = at - whole - PITCH_FILTER_TAPS / 2 + tap;
                            self.samples[source] * filter.tap_value(tap, phase)
                        })
                        .sum()
                };
            }
            filled += count;
            running += lag;
        }
        &self.samples[base..base + self.subframe]
    }

    pub(crate) fn push(&mut self, excitation: &[f64]) {
        self.samples.copy_within(self.subframe.., 0);
        let start = self.history - self.subframe;
        self.samples[start..self.history].copy_from_slice(excitation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_sum_applies_one_sign_per_basis_vector() {
        let vectors = [1.0, 2.0, 10.0, 20.0, 100.0, 200.0];
        let book = Codebook::new(&vectors, 2);
        assert_eq!(book.count(), 3);
        let mut out = [0.0; 2];
        book.vector_sum(0b111, &mut out);
        assert_eq!(out, [111.0, 222.0]);
        book.vector_sum(0b000, &mut out);
        assert_eq!(out, [-111.0, -222.0]);
        book.vector_sum(0b101, &mut out);
        assert_eq!(out, [91.0, 182.0]);
    }

    #[test]
    fn integer_lag_repeats_the_history_without_interpolation() {
        let oversample = 8;
        let mut coefficients = vec![0.0; PITCH_FILTER_TAPS * oversample];
        coefficients[5 * oversample] = 1.0;
        let filter = PitchFilter::new(&coefficients, oversample);
        let mut history = PitchHistory::new(32, 8);
        history.push(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        let vector = history.adaptive(8 * oversample as u32, &filter).to_vec();
        assert_eq!(vector, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    }

    #[test]
    fn lag_shorter_than_the_subframe_extends_periodically() {
        let oversample = 8;
        let mut coefficients = vec![0.0; PITCH_FILTER_TAPS * oversample];
        coefficients[5 * oversample] = 1.0;
        let filter = PitchFilter::new(&coefficients, oversample);
        let mut history = PitchHistory::new(32, 8);
        history.push(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 4.0]);
        let vector = history.adaptive(2 * oversample as u32, &filter).to_vec();
        assert_eq!(vector, [9.0, 4.0, 9.0, 4.0, 9.0, 4.0, 9.0, 4.0]);
    }
}
