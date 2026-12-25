use dimrs_phy::SAMPLE_RATE_HZ;

#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
pub enum TxError {
    #[error("transmit pulse roll-off {alpha} must be in (0, 1]")]
    InvalidRolloff { alpha: f64 },
    #[error("transmit pulse span of {span_symbols} symbols must be at least 1")]
    InvalidPulseSpan { span_symbols: usize },
    #[error(
        "output sample rate {rate_hz} Hz is below the {minimum_hz} Hz the modulator synthesizes at"
    )]
    OutputRateTooLow { rate_hz: u32, minimum_hz: u32 },
    #[error("gain scale {scale} must be finite and positive")]
    InvalidGain { scale: f32 },
    #[error("peak-to-average power ratio {papr_db:.2} dB exceeds the {limit_db:.2} dB limit")]
    PeakToAverageTooHigh { papr_db: f32, limit_db: f32 },
    #[error("TX peak headroom {headroom_db} dB must be finite and nonnegative")]
    InvalidHeadroom { headroom_db: f32 },
    #[error("TX sample {index} exceeds digital full scale or is nonfinite: I={i} Q={q}")]
    SampleOutOfRange { index: usize, i: f32, q: f32 },
    #[error("no samples measured")]
    NoSamples,
}

impl TxError {
    pub(crate) fn output_rate_too_low(rate_hz: u32) -> Self {
        Self::OutputRateTooLow {
            rate_hz,
            minimum_hz: SAMPLE_RATE_HZ,
        }
    }
}
