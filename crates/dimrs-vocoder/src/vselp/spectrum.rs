use super::lpc::{
    Direct, ORDER, Reflection, direct_to_reflection, reflection_to_direct, residual_scale,
    smooth_spectrum,
};

pub(crate) const ENERGY_NORM: f64 = 8.0;
pub(crate) const GAIN_SCALE: f64 = 0.5;

pub(crate) struct Shaping<'a> {
    pub(crate) widen: &'a [f64],
    pub(crate) smoothing: &'a [f64; ORDER + 1],
    pub(crate) previous_weight: &'a [f64],
    pub(crate) new_weight: &'a [f64],
}

#[derive(Clone, Copy)]
pub(crate) struct Spectrum {
    reflection: Reflection,
    direct: Direct,
    post_numerator: Direct,
    post_denominator: Direct,
    r0: f64,
}

pub(crate) struct ScalarQuantizer {
    entries: Vec<f64>,
}

impl ScalarQuantizer {
    pub(crate) fn new(entries: Vec<f64>) -> Self {
        Self { entries }
    }

    pub(crate) fn levels(&self) -> usize {
        self.entries.len() / 2 + 1
    }

    pub(crate) fn level(&self, index: usize) -> f64 {
        self.entries[index * 2]
    }

    pub(crate) fn quantize(&self, value: f64) -> usize {
        (0..self.levels() - 1)
            .find(|&index| value < self.entries[index * 2 + 1])
            .unwrap_or(self.levels() - 1)
    }
}

impl Spectrum {
    pub(crate) fn silence() -> Self {
        Self {
            reflection: [0.0; ORDER],
            direct: [0.0; ORDER],
            post_numerator: [0.0; ORDER],
            post_denominator: [0.0; ORDER],
            r0: 0.0,
        }
    }

    pub(crate) fn new(reflection: Reflection, r0: f64, shaping: &Shaping) -> Self {
        let direct = reflection_to_direct(&reflection);
        let post_denominator: Direct =
            std::array::from_fn(|index| direct[index] * shaping.widen[index]);
        Self {
            reflection,
            direct,
            post_numerator: smooth_spectrum(&post_denominator, shaping.smoothing),
            post_denominator,
            r0,
        }
    }

    #[cfg(test)]
    fn direct(&self) -> &Direct {
        &self.direct
    }
}

#[derive(Clone, Copy)]
pub(crate) struct SubframeSpectrum {
    pub(crate) direct: Direct,
    pub(crate) post_numerator: Direct,
    pub(crate) post_denominator: Direct,
    pub(crate) residual: f64,
}

pub(crate) fn residual_level(reflection: &Reflection, r0: f64) -> f64 {
    r0 * ENERGY_NORM * residual_scale(reflection)
}

fn blend(previous: &Direct, new: &Direct, previous_weight: f64, new_weight: f64) -> Direct {
    std::array::from_fn(|index| previous[index] * previous_weight + new[index] * new_weight)
}

fn endpoint(source: &Spectrum, r0: f64) -> SubframeSpectrum {
    SubframeSpectrum {
        direct: source.direct,
        post_numerator: source.post_numerator,
        post_denominator: source.post_denominator,
        residual: residual_level(&source.reflection, r0),
    }
}

pub(crate) fn interpolate<const SUBFRAMES: usize>(
    previous: &Spectrum,
    new: &Spectrum,
    soft: bool,
    shaping: &Shaping,
) -> [SubframeSpectrum; SUBFRAMES] {
    std::array::from_fn(|subframe| {
        if !soft {
            let source = if subframe == 0 { previous } else { new };
            return endpoint(source, source.r0);
        }
        if subframe == SUBFRAMES - 1 {
            return endpoint(new, new.r0);
        }
        let fallback = if subframe == 0 { previous } else { new };
        let r0 = if subframe == 0 { previous.r0 } else { new.r0 };
        let previous_weight = shaping.previous_weight[subframe];
        let new_weight = shaping.new_weight[subframe];
        let direct = blend(&previous.direct, &new.direct, previous_weight, new_weight);
        match direct_to_reflection(&direct) {
            Some(reflection) => SubframeSpectrum {
                direct,
                post_numerator: blend(
                    &previous.post_numerator,
                    &new.post_numerator,
                    previous_weight,
                    new_weight,
                ),
                post_denominator: blend(
                    &previous.post_denominator,
                    &new.post_denominator,
                    previous_weight,
                    new_weight,
                ),
                residual: residual_level(&reflection, r0),
            },
            None => endpoint(fallback, r0),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDEN: [f64; ORDER] = [0.8, 0.64, 0.512, 0.41, 0.33, 0.26, 0.21, 0.17, 0.13, 0.11];
    const SMOOTHING: [f64; ORDER + 1] = [1.0; ORDER + 1];
    const PREVIOUS: [f64; 4] = [0.75, 0.5, 0.25, 0.0];
    const NEW: [f64; 4] = [0.25, 0.5, 0.75, 1.0];

    fn shaping() -> Shaping<'static> {
        Shaping {
            widen: &WIDEN,
            smoothing: &SMOOTHING,
            previous_weight: &PREVIOUS,
            new_weight: &NEW,
        }
    }

    fn spectrum(scale: f64, r0: f64) -> Spectrum {
        let reflection = std::array::from_fn(|index| scale * 0.6 / (index as f64 + 1.0));
        Spectrum::new(reflection, r0, &shaping())
    }

    #[test]
    fn without_interpolation_only_the_first_subframe_keeps_the_previous_spectrum() {
        let previous = spectrum(-1.0, 0.2);
        let new = spectrum(1.0, 0.5);
        let spectra: [SubframeSpectrum; 4] = interpolate(&previous, &new, false, &shaping());
        assert_eq!(spectra[0].direct, *previous.direct());
        for spectrum in &spectra[1..] {
            assert_eq!(spectrum.direct, *new.direct());
        }
    }

    #[test]
    fn interpolation_ramps_from_the_previous_spectrum_to_the_new_one() {
        let previous = spectrum(-1.0, 0.3);
        let new = spectrum(1.0, 0.3);
        let spectra: [SubframeSpectrum; 4] = interpolate(&previous, &new, true, &shaping());
        assert_eq!(spectra[3].direct, *new.direct());
        let distance = |subframe: usize| {
            spectra[subframe]
                .direct
                .iter()
                .zip(new.direct())
                .map(|(a, b)| (a - b).abs())
                .sum::<f64>()
        };
        assert!(distance(0) > distance(1));
        assert!(distance(1) > distance(2));
        assert!(distance(2) > distance(3));
    }

    #[test]
    fn the_residual_level_scales_with_the_energy_index_and_the_prediction_gain() {
        let flat = residual_level(&[0.0; ORDER], 1.0);
        let peaked = residual_level(&std::array::from_fn(|_| 0.8), 1.0);
        assert!((flat - ENERGY_NORM).abs() < 1e-12);
        assert!(peaked < flat);
        assert!((residual_level(&[0.0; ORDER], 2.0) - 2.0 * flat).abs() < 1e-12);
    }
}
