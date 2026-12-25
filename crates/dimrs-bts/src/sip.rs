//! RFC 3261 SIP calls with RTP audio and RFC 4733 telephone events.

#[cfg(feature = "sip-backend")]
mod backend;
#[cfg(feature = "sip-backend")]
mod codec;
pub(crate) mod config;

/// SIP response status codes (RFC 3261 §21).
#[cfg_attr(not(feature = "sip-backend"), allow(dead_code))]
pub(crate) mod status {
    pub(crate) const RINGING: u16 = 180;
    pub(crate) const OK: u16 = 200;
    pub(crate) const NOT_FOUND: u16 = 404;
    pub(crate) const REQUEST_TIMEOUT: u16 = 408;
    pub(crate) const TEMPORARILY_UNAVAILABLE: u16 = 480;
    pub(crate) const ADDRESS_INCOMPLETE: u16 = 484;
    pub(crate) const BUSY_HERE: u16 = 486;
    pub(crate) const REQUEST_TERMINATED: u16 = 487;
    pub(crate) const SERVICE_UNAVAILABLE: u16 = 503;
    pub(crate) const BUSY_EVERYWHERE: u16 = 600;
    pub(crate) const SERVER_ERRORS: std::ops::RangeInclusive<u16> = 500..=599;
}
mod media;
#[cfg(feature = "sip-backend")]
mod transport;
#[cfg(feature = "sip-backend")]
pub(crate) use backend::Gateway;
#[cfg(all(test, feature = "sip-backend"))]
pub(crate) use backend::test_support;
#[cfg(not(feature = "sip-backend"))]
mod disabled;
#[cfg(not(feature = "sip-backend"))]
pub(crate) use disabled::Gateway;

pub use config::{SipAuth, SipConfig, SipLogging, SipRegistration};
pub(crate) use media::{Audio, SpeechFrames};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("SIP support requires the sip-backend build feature")]
    NotBuilt,
    #[cfg(feature = "sip-backend")]
    #[error("voice gateway: {0}")]
    Gateway(#[from] cdma_voice_gw::sip::SipBackendError),
    #[cfg(feature = "sip-backend")]
    #[error("embedded voice gateway: {0}")]
    Embedded(#[from] cdma_voice_gw::embedded::EmbeddedError),
    #[error("voice gateway RPC: {0}")]
    Rpc(String),
    #[error("SIP media: {0}")]
    Io(#[from] std::io::Error),
    #[error("SIP voice codec: {0}")]
    Codec(#[from] dimrs_vocoder::CodecError),
    #[error("SIP configuration: {0}")]
    Config(&'static str),
    #[error("SIP command queue is full or stopped")]
    QueueFull,
    #[error("SIP peer did not negotiate telephone-event")]
    DtmfNotNegotiated,
    #[error("invalid DTMF keypad digit {0}")]
    Digit(u8),
    #[error("SIP peer has no compatible audio description")]
    Sdp,
}

#[cfg_attr(
    not(feature = "sip-backend"),
    expect(dead_code, reason = "The disabled backend does not produce events.")
)]
#[derive(Clone, Debug)]
pub(crate) enum Destination {
    SubscriberNumber(String),
    Talkgroup(u32),
}

#[cfg_attr(
    not(feature = "sip-backend"),
    expect(dead_code, reason = "The disabled backend does not produce events.")
)]
pub(crate) enum Event {
    Incoming {
        id: String,
        destination: Destination,
        caller: String,
        audio: Audio,
    },
    Progress {
        id: String,
        ringing: bool,
        early_media: bool,
    },
    Connected {
        id: String,
    },
    Ended {
        id: String,
        status: u16,
    },
}

/// Releases a SIP session and logs a failure instead of returning it. A gateway that is
/// down must not stop the cell.
pub(crate) fn release_or_log(gateway: &Gateway, id: &str, status: u16) {
    if let Err(error) = gateway.release(id, status) {
        log::warn!("SIP release failed: session={id} status={status} error={error}");
    }
}

#[cfg(all(test, feature = "sip-backend"))]
mod tests;
