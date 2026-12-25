mod decoder;
mod encoder;
pub mod frame;
mod tables;

pub use decoder::Decoder;
pub use encoder::Encoder;
pub use frame::{
    Excitation, FRAME_BITS, FRAME_BYTES, FrameError, Parameters, UnvoicedSubframe, VoicedMode,
    VoicedSubframe,
};

pub const FRAME_SAMPLES: usize = 240;
pub const SUBFRAMES: usize = 4;
pub(crate) const SUBFRAME_SAMPLES: usize = FRAME_SAMPLES / SUBFRAMES;
pub(crate) const VOICING_MODES: usize = 4;
pub(crate) const GAIN_LEVELS: usize = 32;
pub(crate) const LAG_LEVELS: usize = 512;
pub(crate) const PITCH_HISTORY: usize = 151;
