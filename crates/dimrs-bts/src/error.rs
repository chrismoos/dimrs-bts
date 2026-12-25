#[derive(Debug, thiserror::Error)]
pub enum BtsError {
    #[error("Invalid voice bit count or non-binary voice data")]
    VoiceBits,
    #[error("PCM sample count does not match the selected voice rate")]
    VoicePcmLength,
    #[error(transparent)]
    DispatchVocoder(#[from] dimrs_vocoder::dispatch::FrameError),
    #[error(transparent)]
    Sip(#[from] crate::sip::Error),
    #[error("SMS timestamp is outside the supported calendar: {unix_ms} ms")]
    SmsTimestamp { unix_ms: i64 },
    #[error("SMS timezone offset {seconds} seconds is not representable as an SMS timezone")]
    SmsTimezoneOffset { seconds: i32 },
    #[error("dispatch channel {channel_identifier:#04X} is already occupied")]
    DispatchChannelOccupied { channel_identifier: u8 },
    #[error("dedicated control command queue is full")]
    ControlQueueFull,
    #[error(transparent)]
    Operations(#[from] crate::operations::StoreError),
    /// A configuration value that cannot be used, naming the YAML field it came from.
    #[error("configuration field `{field}` is invalid: {detail}")]
    Config { field: &'static str, detail: String },
    #[error("reading configuration {path}: {source}")]
    ConfigRead {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("parsing configuration {path}: {source}")]
    ConfigParse {
        path: String,
        #[source]
        source: serde_yaml::Error,
    },
    #[error("radio: {detail}")]
    Radio { detail: String },
    /// The radio has no receive half, so the uplink receiver cannot run.
    #[error("radio kind {kind} has no receive half")]
    NoReceiveHalf { kind: &'static str },
    #[error("starting the {name} thread: {source}")]
    ThreadSpawn {
        name: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("capture file {path}: {source}")]
    CaptureIo {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("capture WAV {path}: {source}")]
    CaptureWav {
        path: String,
        #[source]
        source: hound::Error,
    },
    #[error("test-call WAV {path}: {source}")]
    AudioWav {
        path: String,
        #[source]
        source: hound::Error,
    },
    #[error(transparent)]
    Vocoder(#[from] dimrs_vocoder::CodecError),
    #[error(transparent)]
    Coding(#[from] dimrs_coding::CodingError),
    #[error(transparent)]
    L2(#[from] dimrs_l2::L2Error),
    #[error(transparent)]
    L3(#[from] dimrs_l3::L3Error),
    #[error(transparent)]
    Tx(#[from] dimrs_tx::TxError),
    #[error(transparent)]
    Rx(#[from] dimrs_rx::RxError),
}

impl BtsError {
    pub(crate) fn radio(error: sdr_hal::error::Error) -> Self {
        Self::Radio {
            detail: error.to_string(),
        }
    }
}
