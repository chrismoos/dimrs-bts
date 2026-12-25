//! Four-sub-carrier channelizer.
//!
//! For each sub-carrier k: `x_k(n) = (y(n)·e^{−j2π·CFO·n/F}·e^{−j2π·f_k·n/F}) ∗ h`, with
//! `F = 100 kS/s`, `n` counted from the first sample given to the bank, and `h` the 401-tap
//! unit-energy RRC (α = 0.2, ±8 symbols). Two implementations produce the same outputs:
//!
//! - **Direct**: one NCO and one 401-tap SIMD FIR per sub-carrier (mirrored taps folded).
//! - **FFT overlap-save**: the CFO is mixed out once, then one forward FFT per frame serves all
//!   four sub-carriers. Their offsets are whole bins at FFT lengths that are multiples of 400.
//!
//! Both agree to within 6e-7 of their RMS. Overlap-save is the default because it is about five
//! times faster (see [`DEFAULT_OVERLAP_SAVE_FFT`]). The direct form has one sample of latency
//! against one frame for overlap-save.
//!
//! The streaming [`SubcarrierBank`] is causal, so its output lags the centered ("same") output
//! by [`MATCHED_FILTER_DELAY`] samples. [`channelize`] returns the centered batch form.

use num_complex::Complex32;

use dimrs_dsp::{ComplexFir, FftFilterBank, Nco};

use crate::PhyError;
use crate::air::{
    RRC_SPAN_SYMBOLS, SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL, SUBCARRIER_HZ, SUBCARRIERS, Streams,
    empty_streams, matched_filter_taps,
};

pub const MATCHED_FILTER_DELAY: usize = RRC_SPAN_SYMBOLS * SAMPLES_PER_SYMBOL;

/// Default FFT length of the overlap-save form. A multiple of 400 puts every sub-carrier on a
/// whole bin.
pub const DEFAULT_OVERLAP_SAVE_FFT: usize = 8000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelizerMethod {
    Direct,
    DirectUnfolded,
    /// Shared-FFT overlap-save with the given FFT length (a multiple of 400 and at least 401).
    FftOverlapSave {
        fft_len: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SubcarrierBankConfig {
    /// Residual carrier offset removed before channelizing, Hz.
    pub cfo_hz: f64,
    pub method: ChannelizerMethod,
}

impl Default for SubcarrierBankConfig {
    fn default() -> Self {
        Self {
            cfo_hz: 0.0,
            method: ChannelizerMethod::FftOverlapSave {
                fft_len: DEFAULT_OVERLAP_SAVE_FFT,
            },
        }
    }
}

#[derive(Clone)]
struct DirectEngine {
    mixers: [Nco; SUBCARRIERS],
    filters: [ComplexFir; SUBCARRIERS],
    mixed: Vec<Complex32>,
}

#[derive(Clone)]
enum Engine {
    Direct(Box<DirectEngine>),
    Fft {
        cfo: Nco,
        bank: Box<FftFilterBank>,
        derotated: Vec<Complex32>,
    },
}

#[derive(Clone)]
pub struct SubcarrierBank {
    engine: Engine,
}

impl SubcarrierBank {
    pub fn new(config: SubcarrierBankConfig) -> Result<Self, PhyError> {
        let fs = SAMPLE_RATE_HZ as f64;
        let taps = matched_filter_taps();
        let engine = match config.method {
            ChannelizerMethod::Direct | ChannelizerMethod::DirectUnfolded => {
                let fold = config.method == ChannelizerMethod::Direct;
                Engine::Direct(Box::new(DirectEngine {
                    mixers: std::array::from_fn(|k| {
                        Nco::new(-(config.cfo_hz + SUBCARRIER_HZ[k]), fs)
                    }),
                    filters: std::array::from_fn(|_| {
                        if fold {
                            ComplexFir::new(&taps)
                        } else {
                            ComplexFir::unfolded(&taps)
                        }
                    }),
                    mixed: Vec::new(),
                }))
            }
            ChannelizerMethod::FftOverlapSave { fft_len } => {
                let shifts = SUBCARRIER_HZ.map(|f| f / fs);
                Engine::Fft {
                    cfo: Nco::new(-config.cfo_hz, fs),
                    bank: Box::new(FftFilterBank::new(&taps, &shifts, fft_len)?),
                    derotated: Vec::new(),
                }
            }
        };
        Ok(Self { engine })
    }

    /// This bank with `cfo_hz` removed before channelizing. Cloning reuses the filter design and
    /// FFT plans, which cost far more than the oscillators that change.
    pub fn with_cfo(&self, cfo_hz: f64) -> Self {
        let fs = SAMPLE_RATE_HZ as f64;
        let mut bank = self.clone();
        match &mut bank.engine {
            Engine::Direct(direct) => {
                direct.mixers = std::array::from_fn(|k| Nco::new(-(cfo_hz + SUBCARRIER_HZ[k]), fs));
            }
            Engine::Fft { cfo, .. } => *cfo = Nco::new(-cfo_hz, fs),
        }
        bank
    }

    /// Consume `input` and append matched-filter outputs to each of the four streams. Direct
    /// mode appends exactly `input.len()` samples per stream. Overlap-save appends whole frames.
    pub fn process_into(&mut self, input: &[Complex32], outs: &mut Streams) {
        match &mut self.engine {
            Engine::Direct(direct) => {
                let DirectEngine {
                    mixers,
                    filters,
                    mixed,
                } = direct.as_mut();
                for k in 0..SUBCARRIERS {
                    mixers[k].mix_into(input, mixed);
                    filters[k].process_into(mixed, &mut outs[k]);
                }
            }
            Engine::Fft {
                cfo,
                bank,
                derotated,
            } => {
                cfo.mix_into(input, derotated);
                bank.process_into(derotated, outs);
            }
        }
    }
}

/// Centered ("same") matched-filter streams of a whole record, each `y.len()` samples long.
pub fn channelize(y: &[Complex32], config: SubcarrierBankConfig) -> Result<Streams, PhyError> {
    Ok(channelize_with(SubcarrierBank::new(config)?, y))
}

/// As [`channelize`], with a bank that has not processed any input yet.
pub fn channelize_with(mut bank: SubcarrierBank, y: &[Complex32]) -> Streams {
    let mut outs = empty_streams();
    for s in outs.iter_mut() {
        s.reserve(y.len() + MATCHED_FILTER_DELAY);
    }
    bank.process_into(y, &mut outs);
    let need = y.len() + MATCHED_FILTER_DELAY;
    const FLUSH_CHUNK: usize = 1024;
    let zeros = [Complex32::new(0.0, 0.0); FLUSH_CHUNK];
    while outs[0].len() < need {
        bank.process_into(&zeros, &mut outs);
    }
    for s in outs.iter_mut() {
        s.truncate(need);
        s.drain(..MATCHED_FILTER_DELAY);
    }
    outs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retuned_template_matches_a_freshly_built_bank() {
        let y = test_signal(4000);
        for method in [
            ChannelizerMethod::Direct,
            ChannelizerMethod::FftOverlapSave {
                fft_len: DEFAULT_OVERLAP_SAVE_FFT,
            },
        ] {
            let template = SubcarrierBank::new(SubcarrierBankConfig {
                cfo_hz: 0.0,
                method,
            })
            .unwrap();
            for cfo_hz in [-100.0, -35.0, 0.0, 85.0] {
                let fresh = channelize(&y, SubcarrierBankConfig { cfo_hz, method }).unwrap();
                assert_eq!(channelize_with(template.with_cfo(cfo_hz), &y), fresh);
            }
        }
    }

    fn test_signal(n: usize) -> Vec<Complex32> {
        let mut state = 0x9e37_79b9u32;
        (0..n)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let a = (state & 0xffff) as f32 / 65535.0 - 0.5;
                let b = (state >> 16) as f32 / 65535.0 - 0.5;
                Complex32::new(a, b)
            })
            .collect()
    }

    #[test]
    fn all_channelizer_methods_agree() {
        let y = test_signal(12_345);
        let cfo_hz = 3.81;
        let reference = channelize(
            &y,
            SubcarrierBankConfig {
                cfo_hz,
                method: ChannelizerMethod::Direct,
            },
        )
        .unwrap();
        for method in [
            ChannelizerMethod::DirectUnfolded,
            ChannelizerMethod::FftOverlapSave { fft_len: 4000 },
            ChannelizerMethod::FftOverlapSave { fft_len: 8000 },
        ] {
            let got = channelize(&y, SubcarrierBankConfig { cfo_hz, method }).unwrap();
            for k in 0..SUBCARRIERS {
                assert_eq!(got[k].len(), y.len());
                let worst = got[k]
                    .iter()
                    .zip(&reference[k])
                    .map(|(a, b)| (a - b).norm())
                    .fold(0.0f32, f32::max);
                assert!(worst < 2e-5, "{method:?} sub {k}: worst {worst}");
            }
        }
    }

    #[test]
    fn channelize_centers_a_subcarrier_impulse_response() {
        // An impulse at sample 1000 mixed onto sub-carrier 2 comes out of stream 2 as the RRC
        // centered on sample 1000 with zero phase.
        let n = 3000;
        let mut y = vec![Complex32::new(0.0, 0.0); n];
        let ph = std::f64::consts::TAU * SUBCARRIER_HZ[2] * 1000.0 / SAMPLE_RATE_HZ as f64;
        y[1000] = Complex32::from_polar(1.0, ph as f32);
        let out = channelize(&y, SubcarrierBankConfig::default()).unwrap();
        let taps = matched_filter_taps();
        let peak = out[2][1000];
        assert!(
            (peak.re as f64 - taps[200]).abs() < 1e-6 && peak.im.abs() < 1e-6,
            "{peak}"
        );
        assert!((out[2][1025].re as f64 - taps[225]).abs() < 1e-6);
    }

    #[test]
    fn overlap_save_rejects_an_fft_length_off_the_subcarrier_grid() {
        let err = SubcarrierBank::new(SubcarrierBankConfig {
            cfo_hz: 0.0,
            method: ChannelizerMethod::FftOverlapSave { fft_len: 4096 },
        });
        assert!(matches!(err, Err(PhyError::Channelizer(_))));
    }
}
