pub(crate) const ORDER: usize = 10;

const STABLE_LIMIT: f64 = 0.999_969; // 32767/32768

pub(crate) type Reflection = [f64; ORDER];
pub(crate) type Direct = [f64; ORDER];

pub(crate) fn reflection_to_direct(reflection: &Reflection) -> Direct {
    let mut direct = [0.0; ORDER];
    for stage in 0..ORDER {
        let previous = direct;
        direct[stage] = reflection[stage];
        for index in 0..stage {
            direct[index] = previous[index] + previous[stage - index - 1] * reflection[stage];
        }
    }
    direct
}

pub(crate) fn direct_to_reflection(direct: &Direct) -> Option<Reflection> {
    let mut working = *direct;
    let mut reflection = [0.0; ORDER];
    for stage in (0..ORDER).rev() {
        let value = working[stage];
        if value.abs() >= STABLE_LIMIT {
            return None;
        }
        reflection[stage] = value;
        let denominator = 1.0 - value * value;
        let previous = working;
        for index in 0..stage {
            working[index] = (previous[index] - value * previous[stage - index - 1]) / denominator;
        }
    }
    Some(reflection)
}

pub(crate) fn reflection_to_autocorrelation(reflection: &Reflection) -> [f64; ORDER + 1] {
    let mut autocorrelation = [0.0; ORDER + 1];
    autocorrelation[0] = 1.0;
    let mut direct = [0.0; ORDER];
    for stage in 0..ORDER {
        let previous = direct;
        direct[stage] = reflection[stage];
        for index in 0..stage {
            direct[index] = previous[index] + previous[stage - index - 1] * reflection[stage];
        }
        autocorrelation[stage + 1] = -(0..=stage)
            .map(|index| direct[index] * autocorrelation[stage - index])
            .sum::<f64>();
    }
    autocorrelation
}

pub(crate) fn autocorrelation_to_reflection(autocorrelation: &[f64; ORDER + 1]) -> Reflection {
    let mut reflection = [0.0; ORDER];
    let mut direct = [0.0; ORDER];
    let mut error = autocorrelation[0];
    for stage in 0..ORDER {
        if error <= 0.0 {
            break;
        }
        let cross: f64 = (0..stage)
            .map(|index| direct[index] * autocorrelation[stage - index])
            .sum();
        let value = -(autocorrelation[stage + 1] + cross) / error;
        if value.abs() >= STABLE_LIMIT {
            break;
        }
        reflection[stage] = value;
        let previous = direct;
        direct[stage] = value;
        for index in 0..stage {
            direct[index] = previous[index] + previous[stage - index - 1] * value;
        }
        error *= 1.0 - value * value;
    }
    reflection
}

pub(crate) fn smooth_spectrum(direct: &Direct, taper: &[f64; ORDER + 1]) -> Direct {
    let Some(reflection) = direct_to_reflection(direct) else {
        return *direct;
    };
    let mut autocorrelation = reflection_to_autocorrelation(&reflection);
    for (value, &weight) in autocorrelation.iter_mut().zip(taper.iter()) {
        *value *= weight;
    }
    reflection_to_direct(&autocorrelation_to_reflection(&autocorrelation))
}

pub(crate) fn residual_scale(reflection: &Reflection) -> f64 {
    reflection
        .iter()
        .map(|value| (1.0 - value * value).max(0.0))
        .product::<f64>()
        .sqrt()
}

pub(crate) fn autocorrelation(window: &[f64]) -> [f64; ORDER + 1] {
    std::array::from_fn(|lag| window[lag..].iter().zip(window).map(|(a, b)| a * b).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: Reflection = [
        -0.8, 0.45, -0.3, 0.22, -0.17, 0.12, -0.08, 0.05, -0.03, 0.02,
    ];

    #[test]
    fn direct_form_round_trips_through_reflection_coefficients() {
        let direct = reflection_to_direct(&SAMPLE);
        let recovered = direct_to_reflection(&direct).expect("stable filter");
        for (actual, expected) in recovered.iter().zip(SAMPLE) {
            assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
        }
    }

    #[test]
    fn model_autocorrelation_round_trips_through_levinson() {
        let autocorrelation = reflection_to_autocorrelation(&SAMPLE);
        assert_eq!(autocorrelation[0], 1.0);
        let recovered = autocorrelation_to_reflection(&autocorrelation);
        for (actual, expected) in recovered.iter().zip(SAMPLE) {
            assert!((actual - expected).abs() < 1e-9, "{actual} vs {expected}");
        }
    }

    #[test]
    fn unstable_direct_form_is_rejected() {
        let mut direct = reflection_to_direct(&SAMPLE);
        direct[0] *= 40.0;
        assert!(direct_to_reflection(&direct).is_none());
    }

    #[test]
    fn residual_scale_matches_the_product_of_one_minus_squares() {
        let expected = SAMPLE
            .iter()
            .map(|value| 1.0 - value * value)
            .product::<f64>()
            .sqrt();
        assert!((residual_scale(&SAMPLE) - expected).abs() < 1e-12);
    }
}
