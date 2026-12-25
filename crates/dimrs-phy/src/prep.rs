//! Front-end prep: from raw I/Q at the input rate to a centered,
//! unit-RMS baseband at exactly 100 kS/s and 25 samples per symbol.
//!
//! 1. Remove the mean (DC).
//! 2. Band center: unless fixed by the caller, the two-sided Welch PSD (16384-sample Hann
//!    segments) is smoothed by a box of `floor(18000 / bin width)` bins and its peak taken as the
//!    carrier. Within ±12 kHz of the peak, the bins above 1 % (−20 dB) of the strongest bin give
//!    the occupied edges, and the center is their midpoint. An optional search window restricts
//!    the PSD first.
//! 3. Mix by `exp(−j2π f_center n / f_in)`.
//! 4. Resample to 100 kS/s by the rational ratio `100000 / f_in`, limited to a denominator of
//!    2000, with a polyphase filter.
//! 5. Symbol rate: the 4 kHz line of `|y|² − mean` is mixed to DC, summed in blocks of 250
//!    samples (400 S/s) and located by a zoomed DFT, first on −4..+4 Hz in steps of `0.25 / T`,
//!    then on ±`0.5 / T` around the best point in 101 steps (`T` = record length). A fixed grid
//!    misses the line on long records because the line is only about `1 / T` wide.
//! 6. Clock correction: linear interpolation at positions `0, r, 2r, …` with
//!    `r = 4000 / r_s`, so the output has exactly 25 samples per measured symbol.
//! 7. Normalize to unit RMS.
//!
//! This is the batch form. A streaming receiver runs steps 2 and 5 once on an acquisition prefix
//! and then tracks them.

use num_complex::{Complex32, Complex64};

use dimrs_dsp::{Nco, Ratio, box_sum_same, resample_linear, resample_poly, welch_psd};

use crate::PhyError;
use crate::air::{SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL, SYMBOL_RATE_HZ};

pub const BAND_WELCH_SEGMENT: usize = 1 << 14;

pub const OCCUPIED_BANDWIDTH_HZ: f64 = 18_000.0;

pub const BAND_EDGE_SEARCH_HZ: f64 = 12_000.0;

/// PSD level, relative to the strongest bin near the peak, that counts as occupied (−20 dB).
pub const BAND_EDGE_RELATIVE_LEVEL: f64 = 0.01;

pub const MAX_RESAMPLE_DENOMINATOR: u64 = 2000;

pub const SYMBOL_RATE_BLOCK_SAMPLES: usize = 250;

pub const SYMBOL_RATE_SPAN_HZ: f64 = 4.0;

const SYMBOL_RATE_COARSE_STEP_PER_T: f64 = 0.25;

const SYMBOL_RATE_FINE_HALF_WIDTH_PER_T: f64 = 0.5;

const SYMBOL_RATE_FINE_POINTS: usize = 101;

/// Restricts the band-center search to `|f − center_hz| < half_width_hz`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchWindow {
    pub center_hz: f64,
    pub half_width_hz: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CenterMode {
    Search {
        window: Option<SearchWindow>,
    },
    /// Carrier offset from the input center, Hz.
    Fixed {
        offset_hz: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SymbolRateMode {
    Measure,
    /// Use a known rate (from a clock tracker or an earlier measurement), Bd.
    Fixed {
        rate_hz: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrepConfig {
    pub center: CenterMode,
    pub symbol_rate: SymbolRateMode,
}

impl Default for PrepConfig {
    fn default() -> Self {
        Self {
            center: CenterMode::Search { window: None },
            symbol_rate: SymbolRateMode::Measure,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrepInfo {
    pub input_rate_hz: u32,
    /// Carrier offset from the input center that was mixed out, Hz.
    pub center_hz: f64,
    /// Rational resampling ratio from the input rate to 100 kS/s.
    pub ratio: Ratio,
    /// Measured symbol rate on the resampled signal, Bd.
    pub symbol_rate_hz: f64,
    /// Sample clock error implied by the symbol rate, ppm.
    pub clock_ppm: f64,
}

#[derive(Clone, Debug)]
pub struct Prepared {
    /// Unit-RMS baseband at 100 kS/s, 25 samples per symbol.
    pub baseband: Vec<Complex32>,
    pub info: PrepInfo,
}

#[derive(Clone, Debug, Default)]
pub struct Prep {
    config: PrepConfig,
}

impl Prep {
    pub fn new(config: PrepConfig) -> Self {
        Self { config }
    }

    pub fn run(&self, input: &[Complex32], input_rate_hz: u32) -> Result<Prepared, PhyError> {
        if input_rate_hz == 0 {
            return Err(PhyError::InvalidInputRate {
                rate_hz: input_rate_hz,
            });
        }
        let fs = input_rate_hz as f64;
        let mut x = remove_mean(input);
        let center_hz = match self.config.center {
            CenterMode::Fixed { offset_hz } => offset_hz,
            CenterMode::Search { window } => band_center(&x, fs, window).ok_or(PhyError::NoBand)?,
        };
        Nco::new(-center_hz, fs).mix_in_place(&mut x);
        let ratio = Ratio::limit_denominator(
            SAMPLE_RATE_HZ as u64,
            input_rate_hz as u64,
            MAX_RESAMPLE_DENOMINATOR,
        );
        let mut resampled = Vec::new();
        resample_poly(&x, ratio, &mut resampled);
        drop(x);
        let symbol_rate_hz = match self.config.symbol_rate {
            SymbolRateMode::Measure => measure_symbol_rate(&resampled)?,
            SymbolRateMode::Fixed { rate_hz } => rate_hz,
        };
        let mut baseband = Vec::new();
        resample_linear(
            &resampled,
            SYMBOL_RATE_HZ as f64 / symbol_rate_hz,
            &mut baseband,
        );
        normalize_rms(&mut baseband);
        Ok(Prepared {
            baseband,
            info: PrepInfo {
                input_rate_hz,
                center_hz,
                ratio,
                symbol_rate_hz,
                clock_ppm: (symbol_rate_hz / SYMBOL_RATE_HZ as f64 - 1.0) * 1e6,
            },
        })
    }
}

fn remove_mean(input: &[Complex32]) -> Vec<Complex32> {
    let sum = input.iter().fold(Complex64::new(0.0, 0.0), |a, v| {
        a + Complex64::new(v.re as f64, v.im as f64)
    });
    let mean = sum / input.len().max(1) as f64;
    input
        .iter()
        .map(|v| {
            Complex32::new(
                (v.re as f64 - mean.re) as f32,
                (v.im as f64 - mean.im) as f32,
            )
        })
        .collect()
}

fn normalize_rms(y: &mut [Complex32]) {
    let power: f64 = y.iter().map(|v| v.norm_sqr() as f64).sum::<f64>() / y.len().max(1) as f64;
    if power > 0.0 {
        let gain = (1.0 / power.sqrt()) as f32;
        for v in y {
            *v *= gain;
        }
    }
}

/// Band center of the strongest iDEN-wide occupied band, Hz from the input center, or `None`
/// when the (windowed) PSD is empty or flat zero.
pub fn band_center(x: &[Complex32], fs_hz: f64, window: Option<SearchWindow>) -> Option<f64> {
    let psd = welch_psd(x, fs_hz, BAND_WELCH_SEGMENT);
    let (freqs, density): (Vec<f64>, Vec<f64>) = psd
        .freqs_hz
        .iter()
        .zip(&psd.density)
        .filter(|(f, _)| window.is_none_or(|w| (**f - w.center_hz).abs() < w.half_width_hz))
        .map(|(&f, &p)| (f, p))
        .unzip();
    if freqs.is_empty() {
        return None;
    }
    let nominal_bin_hz = fs_hz / BAND_WELCH_SEGMENT as f64;
    let width = ((OCCUPIED_BANDWIDTH_HZ / nominal_bin_hz) as usize).max(1);
    let mut smoothed = Vec::new();
    box_sum_same(&density, width, &mut smoothed);
    let peak = first_argmax(&smoothed)?;
    let fc = freqs[peak];
    let near: Vec<(f64, f64)> = freqs
        .iter()
        .zip(&density)
        .filter(|(f, _)| (**f - fc).abs() < BAND_EDGE_SEARCH_HZ)
        .map(|(&f, &p)| (f, p))
        .collect();
    let max = near
        .iter()
        .map(|&(_, p)| p)
        .fold(f64::NEG_INFINITY, f64::max);
    if max.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return None;
    }
    let mut occupied = near
        .iter()
        .filter(|&&(_, p)| p / max > BAND_EDGE_RELATIVE_LEVEL)
        .map(|&(f, _)| f);
    let first = occupied.next()?;
    let (lo, hi) = occupied.fold((first, first), |(lo, hi), f| (lo.min(f), hi.max(f)));
    Some(0.5 * (lo + hi))
}

/// Index of the first maximum, `None` for an empty slice.
fn first_argmax(v: &[f64]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, &x) in v.iter().enumerate() {
        if best.is_none_or(|(_, b)| x > b) {
            best = Some((i, x));
        }
    }
    best.map(|(i, _)| i)
}

pub fn measure_symbol_rate(y: &[Complex32]) -> Result<f64, PhyError> {
    let blocks = y.len() / SYMBOL_RATE_BLOCK_SAMPLES;
    if blocks < 2 {
        return Err(PhyError::RecordTooShort {
            stage: "symbol rate",
            have: y.len(),
            need: 2 * SYMBOL_RATE_BLOCK_SAMPLES,
            unit: "samples",
        });
    }
    let fs = SAMPLE_RATE_HZ as f64;
    let mean_power = y.iter().map(|v| v.norm_sqr() as f64).sum::<f64>() / y.len() as f64;
    // 4000 Hz at 100 kS/s is exactly one cycle per 25 samples, and blocks start on multiples of
    // 25, so one 25-entry table holds the mixer for every block.
    let mixer: Vec<Complex64> = (0..SAMPLES_PER_SYMBOL)
        .map(|n| {
            Complex64::from_polar(
                1.0,
                -std::f64::consts::TAU * n as f64 / SAMPLES_PER_SYMBOL as f64,
            )
        })
        .collect();
    let sums: Vec<Complex64> = y[..blocks * SYMBOL_RATE_BLOCK_SAMPLES]
        .as_chunks::<SYMBOL_RATE_BLOCK_SAMPLES>()
        .0
        .iter()
        .map(|block| {
            block
                .iter()
                .enumerate()
                .map(|(i, v)| mixer[i % SAMPLES_PER_SYMBOL] * (v.norm_sqr() as f64 - mean_power))
                .sum()
        })
        .collect();
    let block_times: Vec<f64> = (0..blocks)
        .map(|b| {
            (b as f64 * SYMBOL_RATE_BLOCK_SAMPLES as f64
                + (SYMBOL_RATE_BLOCK_SAMPLES as f64 - 1.0) / 2.0)
                / fs
        })
        .collect();
    let record_s = (blocks * SYMBOL_RATE_BLOCK_SAMPLES) as f64 / fs;
    let line = |df: f64| -> f64 {
        sums.iter()
            .zip(&block_times)
            .map(|(q, &t)| q * Complex64::from_polar(1.0, -std::f64::consts::TAU * df * t))
            .sum::<Complex64>()
            .norm()
    };
    // ceil(8 / step) points at start + i·step.
    let coarse_step = SYMBOL_RATE_COARSE_STEP_PER_T / record_s;
    let coarse_points = (2.0 * SYMBOL_RATE_SPAN_HZ / coarse_step).ceil() as usize;
    let coarse = (0..coarse_points).map(|i| -SYMBOL_RATE_SPAN_HZ + i as f64 * coarse_step);
    let best = best_by(coarse, line);
    // 101 points from best − w to best + w, the last exactly best + w.
    let half = SYMBOL_RATE_FINE_HALF_WIDTH_PER_T / record_s;
    let (lo, hi) = (best - half, best + half);
    let fine_step = (hi - lo) / (SYMBOL_RATE_FINE_POINTS - 1) as f64;
    let fine = (0..SYMBOL_RATE_FINE_POINTS).map(|i| {
        if i == SYMBOL_RATE_FINE_POINTS - 1 {
            hi
        } else {
            lo + i as f64 * fine_step
        }
    });
    Ok(SYMBOL_RATE_HZ as f64 + best_by(fine, line))
}

/// First point of `grid` with the largest `metric`.
fn best_by(grid: impl Iterator<Item = f64>, metric: impl Fn(f64) -> f64) -> f64 {
    let mut best = (f64::NAN, f64::NEG_INFINITY);
    for x in grid {
        let m = metric(x);
        if m > best.1 {
            best = (x, m);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_center_finds_the_midpoint_of_an_18_khz_band() {
        let fs = 250_000.0;
        let n = 1 << 17;
        let mut state = 0x1234_5678u32;
        let mut noise = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 - 0.5
        };
        // Sum of tones filling 21 kHz..39 kHz, centered on 30 kHz, plus weak noise.
        let x: Vec<Complex32> = (0..n)
            .map(|i| {
                let mut v = Complex32::new(1e-3 * noise(), 1e-3 * noise());
                for k in 0..=36 {
                    let f = 21_000.0 + 500.0 * k as f64;
                    let ph = std::f64::consts::TAU * f * i as f64 / fs + k as f64 * 1.3;
                    v += Complex32::from_polar(1.0, ph as f32);
                }
                v
            })
            .collect();
        let center = band_center(&x, fs, None).unwrap();
        assert!((center - 30_000.0).abs() < 50.0, "{center}");
        let windowed = band_center(
            &x,
            fs,
            Some(SearchWindow {
                center_hz: 26_000.0,
                half_width_hz: 14_000.0,
            }),
        )
        .unwrap();
        assert!((windowed - 30_000.0).abs() < 50.0, "{windowed}");
    }

    #[test]
    fn symbol_rate_measures_a_clock_offset_in_the_squared_envelope() {
        // |y|² contains a 4 kHz·(1 + ppm) line, as a 16QAM RRC signal does.
        let rate = 3999.81;
        let n = 400_000;
        let y: Vec<Complex32> = (0..n)
            .map(|i| {
                let ph = std::f64::consts::TAU * rate * i as f64 / SAMPLE_RATE_HZ as f64;
                let amp = (1.0 + 0.3 * ph.cos()).sqrt();
                Complex32::new(amp as f32, 0.0)
            })
            .collect();
        let measured = measure_symbol_rate(&y).unwrap();
        assert!((measured - rate).abs() < 0.01, "{measured}");
    }

    #[test]
    fn prep_reports_too_short_records() {
        let prep = Prep::new(PrepConfig {
            center: CenterMode::Fixed { offset_hz: 0.0 },
            ..PrepConfig::default()
        });
        let err = prep
            .run(&[Complex32::new(1.0, 0.0); 100], 100_000)
            .unwrap_err();
        assert!(matches!(err, PhyError::RecordTooShort { .. }), "{err}");
        assert!(matches!(
            prep.run(&[], 0),
            Err(PhyError::InvalidInputRate { .. })
        ));
    }
}
