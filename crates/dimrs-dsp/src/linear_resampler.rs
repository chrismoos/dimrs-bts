//! Fractional resampling by linear interpolation at positions `0, r, 2r, …` of the input.
//!
//! [`LinearResampler`] is the streaming form. [`resample_linear`] evaluates a whole record with
//! NumPy semantics: positions `np.arange(0, n − 2, r)`, i.e. `ceil((n − 2) / r)` outputs, each
//! `x[i] + (x[i + 1] − x[i])·frac`.

use num_complex::Complex32;

#[derive(Clone, Debug)]
pub struct LinearResampler {
    step: f64,
    /// Input position of output 0 of the current step.
    origin: f64,
    outputs: u64,
    /// Absolute index of `last`, or `None` before the first input.
    last_index: Option<u64>,
    last: Complex32,
}

impl LinearResampler {
    pub fn new(step: f64) -> Self {
        assert!(step > 0.0, "resampling step must be positive");
        Self {
            step,
            origin: 0.0,
            outputs: 0,
            last_index: None,
            last: Complex32::new(0.0, 0.0),
        }
    }

    pub fn step(&self) -> f64 {
        self.step
    }

    /// Change the step from the next output on, keeping the next output position.
    pub fn set_step(&mut self, step: f64) {
        assert!(step > 0.0, "resampling step must be positive");
        self.origin = self.next_position();
        self.outputs = 0;
        self.step = step;
    }

    fn next_position(&self) -> f64 {
        self.origin + self.outputs as f64 * self.step
    }

    pub fn process_into(&mut self, input: &[Complex32], out: &mut Vec<Complex32>) {
        let Some(&newest_sample) = input.last() else {
            return;
        };
        let base = self.last_index.map_or(0, |i| i + 1);
        let newest = base + input.len() as u64 - 1;
        loop {
            let t = self.next_position();
            let i0 = t.floor() as u64;
            if i0 + 1 > newest {
                break;
            }
            let at = |idx: u64| {
                if idx < base {
                    self.last
                } else {
                    input[(idx - base) as usize]
                }
            };
            let (a, b) = (at(i0), at(i0 + 1));
            let frac = (t - i0 as f64) as f32;
            out.push(a + (b - a) * frac);
            self.outputs += 1;
        }
        self.last = newest_sample;
        self.last_index = Some(newest);
    }
}

/// Linear interpolation of a whole record at `0, r, 2r, …` up to (excluding) `n − 2`,
/// NumPy `np.interp(np.arange(0, n − 2, r), np.arange(n), x)` semantics.
pub fn resample_linear(input: &[Complex32], step: f64, out: &mut Vec<Complex32>) {
    out.clear();
    if input.len() < 3 {
        return;
    }
    let span = (input.len() - 2) as f64;
    let count = (span / step).ceil() as usize;
    out.reserve(count);
    for k in 0..count {
        let t = k as f64 * step;
        let i0 = t as usize;
        let frac = (t - i0 as f64) as f32;
        let a = input[i0];
        let b = input[i0 + 1];
        out.push(a + (b - a) * frac);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize) -> Vec<Complex32> {
        (0..n)
            .map(|i| Complex32::new(i as f32, (i as f32 * 0.3).sin()))
            .collect()
    }

    #[test]
    fn resample_linear_has_numpy_length_and_values() {
        let x = ramp(100);
        let mut y = Vec::new();
        resample_linear(&x, 1.00004, &mut y);
        // len(np.arange(0, 98, 1.00004)) == 98
        assert_eq!(y.len(), 98);
        assert!((y[50].re - 50.0 * 1.00004).abs() < 1e-4);
        resample_linear(&x, 0.75, &mut y);
        assert_eq!(y.len(), 131);
    }

    #[test]
    fn streaming_linear_resampler_matches_batch_prefix_across_splits() {
        let x = ramp(1000);
        let step = 0.999_953_2;
        let mut want = Vec::new();
        resample_linear(&x, step, &mut want);
        for split in [1usize, 3, 64, 1000] {
            let mut rs = LinearResampler::new(step);
            let mut got = Vec::new();
            for chunk in x.chunks(split) {
                rs.process_into(chunk, &mut got);
            }
            assert!(got.len() >= want.len());
            for (g, w) in got.iter().zip(&want) {
                assert!((g - w).norm() < 1e-4, "split {split}: {g} vs {w}");
            }
        }
    }
}
