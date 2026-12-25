//! Generic DSP primitives with no iDEN knowledge: NCO, FIR and FFT filter banks, rational and
//! linear resampling, RRC design, Welch PSD, smoothers and NumPy-compatible interpolation.
//!
//! Batch helpers match the NumPy and SciPy functions they are named after. Streaming types keep
//! their own state and reuse their buffers, so a steady stream of equal-sized blocks does not
//! allocate.

mod fft_filter_bank;
mod fir;
mod gaussian_filter;
mod interp;
mod linear_resampler;
mod nco;
mod resample_poly;
mod rrc;
mod simd;
mod smooth;
mod welch;

pub use fft_filter_bank::{FftFilterBank, FftFilterBankError};
pub use fir::{ComplexFir, RealFir};
pub use gaussian_filter::{DIRECT_MAX_TAPS, GaussianFilter};
pub use interp::{interp, unwrap_in_place};
pub use linear_resampler::{LinearResampler, resample_linear};
pub use nco::Nco;
pub use resample_poly::{
    RESAMPLE_POLY_KAISER_BETA, Ratio, RationalResampler, bessel_i0, kaiser_lowpass, kaiser_window,
    resample_poly, resample_poly_taps, resample_poly_with, sinc,
};
pub use rrc::{rrc_taps, rrc_value};
pub use smooth::{
    GAUSSIAN_TRUNCATE_SIGMAS, box_sum_same, gaussian_filter_nearest, gaussian_filter_nearest_with,
    gaussian_kernel,
};
pub use welch::{Psd, hann_periodic, welch_psd};

pub use num_complex::{Complex32, Complex64};
