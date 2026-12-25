#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PhyError {
    #[error("{stage}: record too short ({have} {unit}, need {need})")]
    RecordTooShort {
        stage: &'static str,
        have: usize,
        need: usize,
        unit: &'static str,
    },
    #[error("invalid input sample rate {rate_hz} Hz")]
    InvalidInputRate { rate_hz: u32 },
    #[error("band-center search found no signal")]
    NoBand,
    /// The reference has no position known on every sub-carrier at once, so the equalizer cannot
    /// relate the sub-carrier gains.
    #[error("equalizer: no position is known on all four sub-carriers")]
    NoCommonReference,
    #[error("channelizer: {0}")]
    Channelizer(#[from] dimrs_dsp::FftFilterBankError),
}
