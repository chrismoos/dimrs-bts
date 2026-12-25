//! Receiver errors.

/// Errors from the receiver runtime.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RxError {
    #[error(transparent)]
    Phy(#[from] dimrs_phy::PhyError),
    #[error("invalid receiver configuration: {0}")]
    InvalidConfig(&'static str),
}
