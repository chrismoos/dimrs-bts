//! Output level and the peak-to-average measurement a linear amplifier needs.
//!
//! Four sub-carriers of 16QAM add to a signal with peaks well above its RMS, so a transmit
//! chain has to be backed off by at least the measured ratio. [`PowerMeter::check_papr`] is where
//! a bring-up run asserts that.

use num_complex::Complex32;

use crate::TxError;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Gain(f32);

impl Gain {
    pub const UNITY: Self = Self(1.0);

    pub fn linear(scale: f32) -> Result<Self, TxError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(TxError::InvalidGain { scale });
        }
        Ok(Self(scale))
    }

    pub fn from_db(db: f32) -> Result<Self, TxError> {
        Self::linear(10.0f32.powf(db / 20.0))
    }

    pub fn for_target_rms(measured_rms: f32, target_rms: f32) -> Result<Self, TxError> {
        if !measured_rms.is_finite() || measured_rms <= 0.0 {
            return Err(TxError::InvalidGain {
                scale: measured_rms,
            });
        }
        Self::linear(target_rms / measured_rms)
    }

    pub const fn scale(self) -> f32 {
        self.0
    }

    pub fn db(self) -> f32 {
        20.0 * self.0.log10()
    }
}

impl Default for Gain {
    fn default() -> Self {
        Self::UNITY
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerMeter {
    samples: u64,
    power_sum: f64,
    peak_power: f64,
    peak_component: f32,
}

impl PowerMeter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, block: &[Complex32]) {
        for s in block {
            self.peak_component = self.peak_component.max(s.re.abs()).max(s.im.abs());
            let p = f64::from(s.norm_sqr());
            self.power_sum += p;
            if p > self.peak_power {
                self.peak_power = p;
            }
        }
        self.samples += block.len() as u64;
    }

    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// RMS amplitude, `None` before any sample.
    pub fn rms(&self) -> Option<f32> {
        (self.samples > 0).then(|| (self.power_sum / self.samples as f64).sqrt() as f32)
    }

    /// Maximum absolute I or Q component, in full-scale sample units.
    pub fn peak_component(&self) -> Option<f32> {
        (self.samples > 0).then_some(self.peak_component)
    }

    /// Complex magnitude in full-scale sample units.
    pub fn peak_amplitude(&self) -> Option<f32> {
        (self.samples > 0).then(|| self.peak_power.sqrt() as f32)
    }

    /// Peak-to-average power ratio in decibels, `None` before any sample or on an all-zero run.
    pub fn papr_db(&self) -> Option<f32> {
        if self.samples == 0 || self.power_sum <= 0.0 {
            return None;
        }
        let mean = self.power_sum / self.samples as f64;
        Some((10.0 * (self.peak_power / mean).log10()) as f32)
    }

    /// The measured ratio when it is at or below `limit_db`.
    pub fn check_papr(&self, limit_db: f32) -> Result<f32, TxError> {
        let papr_db = self.papr_db().ok_or(TxError::NoSamples)?;
        if papr_db > limit_db {
            return Err(TxError::PeakToAverageTooHigh { papr_db, limit_db });
        }
        Ok(papr_db)
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_round_trips_through_decibels() {
        assert_eq!(Gain::default(), Gain::UNITY);
        assert!((Gain::UNITY.db()).abs() < 1e-6);
        assert!((Gain::from_db(-6.0).unwrap().scale() - 0.501_187_2).abs() < 1e-6);
        assert!((Gain::from_db(12.0).unwrap().db() - 12.0).abs() < 1e-4);
    }

    #[test]
    fn gain_rejects_non_positive_and_non_finite_scales() {
        assert_eq!(Gain::linear(0.0), Err(TxError::InvalidGain { scale: 0.0 }));
        assert!(matches!(
            Gain::linear(f32::NAN),
            Err(TxError::InvalidGain { .. })
        ));
        assert!(Gain::from_db(f32::NEG_INFINITY).is_err());
    }

    #[test]
    fn target_rms_gain_scales_a_measured_level() {
        let g = Gain::for_target_rms(0.25, 1.0).unwrap();
        assert!((g.scale() - 4.0).abs() < 1e-6);
        assert!(Gain::for_target_rms(0.0, 1.0).is_err());
    }

    #[test]
    fn constant_amplitude_has_no_peak_to_average_ratio() {
        let mut m = PowerMeter::new();
        m.push(&[Complex32::new(0.0, 2.0); 16]);
        assert_eq!(m.samples(), 16);
        assert!((m.rms().unwrap() - 2.0).abs() < 1e-6);
        assert!((m.peak_amplitude().unwrap() - 2.0).abs() < 1e-6);
        assert!(m.papr_db().unwrap().abs() < 1e-5);
        assert!(m.check_papr(0.1).is_ok());
    }

    #[test]
    fn one_tall_sample_raises_the_ratio_and_fails_the_check() {
        let mut m = PowerMeter::new();
        m.push(&[Complex32::new(1.0, 0.0); 3]);
        m.push(&[Complex32::new(3.0, 0.0)]);
        let papr = m.papr_db().unwrap();
        assert!((papr - 10.0 * 3.0f32.log10()).abs() < 1e-4, "{papr}");
        assert_eq!(
            m.check_papr(1.0),
            Err(TxError::PeakToAverageTooHigh {
                papr_db: papr,
                limit_db: 1.0
            })
        );
    }

    #[test]
    fn component_peak_is_distinct_from_complex_magnitude_and_resets() {
        let mut meter = PowerMeter::new();
        assert_eq!(meter.peak_component(), None);
        meter.push(&[Complex32::new(-0.6, 0.8)]);
        assert_eq!(meter.peak_component(), Some(0.8));
        assert_eq!(meter.peak_amplitude(), Some(1.0));
        meter.push(&[Complex32::new(-0.9, 0.0)]);
        assert_eq!(meter.peak_component(), Some(0.9));
        assert_eq!(meter.peak_amplitude(), Some(1.0));
        meter.reset();
        assert_eq!(meter.peak_component(), None);
        assert_eq!(meter.peak_amplitude(), None);
    }

    #[test]
    fn an_empty_or_silent_meter_reports_nothing() {
        let mut m = PowerMeter::new();
        assert_eq!(m.rms(), None);
        assert_eq!(m.check_papr(10.0), Err(TxError::NoSamples));
        m.push(&[Complex32::new(0.0, 0.0); 4]);
        assert_eq!(m.papr_db(), None);
        m.reset();
        assert_eq!(m.samples(), 0);
    }
}
