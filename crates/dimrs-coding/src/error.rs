use crate::crc::CrcWidth;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CodingError {
    #[error("speech parameter {field}={value} exceeds {max}")]
    SpeechParameterOutOfRange {
        field: &'static str,
        value: u64,
        max: u64,
    },
    #[error("speech CRC-6 mismatch: computed {computed:#x}, received {received:#x}")]
    SpeechCrcMismatch { computed: u8, received: u8 },
    #[error("speech decoder path metric is not finite")]
    SpeechMetricNotFinite,
    #[error("{width} mismatch: computed {computed:#x}, received {received:#x}")]
    CrcMismatch {
        width: CrcWidth,
        computed: u32,
        received: u32,
    },
    #[error("slot number {sn} out of range 0..{}", crate::SlotNumber::COUNT)]
    SlotNumberOutOfRange { sn: u32 },
    #[error("color code {cc} out of range 0..{}", crate::ColorCode::COUNT)]
    ColorCodeOutOfRange { cc: u8 },
    #[error("non-finite decoder input at index {index}")]
    NonFiniteInput { index: usize },
    #[error("bit string has {len} bits, expected {expected}")]
    BitLength { len: usize, expected: usize },
    #[error("bit value {value} at index {index} is not 0 or 1")]
    BitValue { index: usize, value: u8 },
    #[error("input length {len} is not a multiple of {multiple}")]
    LengthNotMultiple { len: usize, multiple: usize },
}
