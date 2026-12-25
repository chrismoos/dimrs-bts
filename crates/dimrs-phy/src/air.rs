//! Downlink air-interface constants (STD-32 §3.3).

use num_complex::Complex32;

pub use dimrs_coding::{Slot, SlotNoiseVar};

pub const SAMPLE_RATE_HZ: u32 = 100_000;

pub const SYMBOL_RATE_HZ: u32 = 4000;

pub const SAMPLES_PER_SYMBOL: usize = (SAMPLE_RATE_HZ / SYMBOL_RATE_HZ) as usize;

pub const SLOT_SYMBOLS: usize = dimrs_coding::maps::SLOT_POSITIONS;

pub const SUBCARRIERS: usize = dimrs_coding::maps::SUBCARRIERS;

/// Sub-carrier offsets f₀..f₃ (STD-32 subchannels 0..3, LO, LI, RI, RO), Hz.
pub const SUBCARRIER_HZ: [f64; SUBCARRIERS] = [-6750.0, -2250.0, 2250.0, 6750.0];

pub const RRC_ROLLOFF: f64 = 0.2;

/// Matched-filter span either side of the center, symbols (401 taps at 25 samples per symbol).
pub const RRC_SPAN_SYMBOLS: usize = 8;

pub type Streams = [Vec<Complex32>; SUBCARRIERS];

pub fn empty_streams() -> Streams {
    std::array::from_fn(|_| Vec::new())
}

pub fn matched_filter_taps() -> Vec<f64> {
    dimrs_dsp::rrc_taps(RRC_ROLLOFF, SAMPLES_PER_SYMBOL, RRC_SPAN_SYMBOLS)
}
