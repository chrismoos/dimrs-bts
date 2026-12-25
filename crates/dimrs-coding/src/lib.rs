//! iDEN channel coding (ARIB RCR STD-32 Fascicle 2 §4.2.4–4.2.6): slot cell maps, interleavers,
//! rate-1/2 trellis and soft Viterbi, rate-3/4 TCM, CRCs and the LCG scrambler. Pure,
//! allocation-free in the decode path.
//!
//! Where US iDEN deviates from the STD-32 text, this crate follows US iDEN.
//!
//! Decode entry points per channel:
//!
//! | Channel | Input | Function |
//! |---|---|---|
//! | SICH (SDB) | 56 SI-TU real symbols | [`sdb::decode_sdb`] |
//! | DL PCCH / TCCH | 336 NTU real symbols, three PTUs | [`ptu::decode_dl_ptus`] |
//! | DCCH | 336 NTU real symbols, one PTU | [`dcch::decode_dcch`] |
//! | UL random access (RACH) | 104 STU real symbols of a sub-slot burst | [`rach::decode_rach`] |

pub mod acch;
pub mod bits;
pub mod crc;
pub mod dcch;
mod error;
mod ids;
pub mod interleave;
pub mod maps;
pub mod ptu;
pub mod rach;
mod rate12_block;
pub mod scrambler;
pub mod sdb;
pub mod speech;
pub mod speech_dispatch;
pub mod trellis;
pub mod trellis_order;
pub mod uplink_map;

pub use bits::Bits;
pub use error::CodingError;
pub use ids::{ColorCode, SlotNumber};
pub use maps::{Axis, Cell, NoiseVar, Slot, SlotNoiseVar, Symbols};
pub use rate12_block::DecodedBlock;
pub use uplink_map::UplinkBurstKind;
