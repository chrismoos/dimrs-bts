use std::f64::consts::TAU;

use num_complex::{Complex32, Complex64};

use dimrs_dsp::{Ratio, resample_poly_taps, rrc_taps};
use dimrs_phy::air::SUBCARRIER_HZ;
use dimrs_phy::{SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL};

use crate::{Gain, ModulatorConfig, TxError};

const MAX_SYMBOL_POWER: f64 = 18.0;
const ROUNDING_MARGIN: f64 = 1.001;
const FULL_SCALE: f32 = 1.0;

// STD-32 sync, pilots and 16QAM cells have magnitude at most sqrt(18).
pub(crate) fn peak_safe_gain(config: ModulatorConfig, headroom_db: f32) -> Result<Gain, TxError> {
    if !headroom_db.is_finite() || headroom_db < 0.0 {
        return Err(TxError::InvalidHeadroom { headroom_db });
    }
    let ratio = Ratio::new(u64::from(config.output_rate_hz), u64::from(SAMPLE_RATE_HZ));
    let up = ratio.up as usize;
    let pulse = rrc_taps(
        config.rrc_rolloff,
        SAMPLES_PER_SYMBOL,
        config.rrc_span_symbols,
    );
    let interpolation = if ratio == Ratio::new(1, 1) {
        vec![1.0]
    } else {
        resample_poly_taps(ratio)
    };
    let phases = SAMPLES_PER_SYMBOL * up;
    let mut envelopes = vec![0.0; phases];
    for frequency_hz in SUBCARRIER_HZ {
        let mut composite =
            vec![Complex64::default(); (pulse.len() - 1) * up + interpolation.len()];
        for (n, &tap) in pulse.iter().enumerate() {
            let phase = TAU * frequency_hz * n as f64 / f64::from(SAMPLE_RATE_HZ);
            let coefficient = Complex64::from_polar(f64::from(tap as f32), phase);
            for (i, &tap) in interpolation.iter().enumerate() {
                composite[n * up + i] += coefficient * f64::from(tap as f32);
            }
        }
        for (i, coefficient) in composite.iter().enumerate() {
            envelopes[i % phases] += coefficient.norm();
        }
    }
    let bound =
        envelopes.into_iter().fold(0.0f64, f64::max) * MAX_SYMBOL_POWER.sqrt() * ROUNDING_MARGIN;
    let ceiling = 10.0f64.powf(-f64::from(headroom_db) / 20.0);
    Gain::linear((ceiling / bound) as f32)
}

pub fn check_sample_range(samples: &[Complex32]) -> Result<(), TxError> {
    for (index, sample) in samples.iter().enumerate() {
        if !sample.re.is_finite()
            || !sample.im.is_finite()
            || sample.re.abs() >= FULL_SCALE
            || sample.im.abs() >= FULL_SCALE
        {
            return Err(TxError::SampleOutOfRange {
                index,
                i: sample.re,
                q: sample.im,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guard_rejects_each_overrange_component_and_nonfinite_samples() {
        for sample in [
            Complex32::new(1.0, 0.0),
            Complex32::new(0.0, -1.0),
            Complex32::new(f32::NAN, 0.0),
            Complex32::new(0.0, f32::INFINITY),
        ] {
            assert!(matches!(
                check_sample_range(&[Complex32::default(), sample]),
                Err(TxError::SampleOutOfRange { index: 1, .. })
            ));
        }
        assert!(check_sample_range(&[Complex32::new(0.99, -0.99)]).is_ok());
    }

    #[test]
    fn the_peak_gain_is_repeatable_and_accounts_for_headroom() {
        let config = ModulatorConfig {
            output_rate_hz: 800_000,
            ..ModulatorConfig::default()
        };
        let first = peak_safe_gain(config, 0.5).unwrap();
        assert_eq!(first, peak_safe_gain(config, 0.5).unwrap());
        let second = peak_safe_gain(config, 1.5).unwrap();
        assert!((second.db() - first.db() + 1.0).abs() < 0.0001);
        assert!(peak_safe_gain(config, -1.0).is_err());
    }
}
