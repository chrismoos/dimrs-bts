#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, serde::Serialize)]
pub enum L2Error {
    #[error("segment index {index} out of range for tag {tag:#04x}")]
    SegmentIndex { index: u8, tag: u8 },
    /// The pending octets are dropped.
    #[error("DCCH message on SAPI {sapi} reached {octets} octets")]
    DcchMessageTooLong { sapi: u8, octets: usize },
    #[error("broadcast message of {octets} octets needs more than {max_segments} segments")]
    BroadcastMessageTooLong { octets: usize, max_segments: usize },
    #[error("broadcast message is empty")]
    BroadcastMessageEmpty,
    #[error("interleave {interleave} has no code in Table 4.2.2.3-1")]
    InterleaveNotCoded { interleave: u8 },
}
