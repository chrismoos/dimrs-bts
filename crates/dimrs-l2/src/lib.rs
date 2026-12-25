//! iDEN Layer 2 (STD-32 §4.2.2–4.2.5 and US iDEN framing). Pure and allocation-free in the
//! per-slot path.
//!
//! | Item | Module |
//! |---|---|
//! | Typed SDB fields per type | [`sdb`] |
//! | Slot numbering from BCCH SDBs | [`slot_numbering`] |
//! | PCCH placement (BCCH and CCCH slots) | [`pcch_schedule`] |
//! | Channels and channel identifiers, STD-32 and US codes | [`channel`] |
//! | BCCH and TCCH segment reassembly and splitting | [`segment_assembler`], [`segment_split`] |
//! | CCCH partial IDs and slot assembly | [`ccch`] |
//! | DCCH frames, segmentation and retransmission | [`dcch_frame`], [`dcch_link`] |

pub mod ccch;
pub mod channel;
pub mod dcch_frame;
pub mod dcch_link;
mod error;
pub mod pcch_schedule;
pub mod sdb;
pub mod segment_assembler;
pub mod segment_split;
pub mod slot_numbering;
mod vote;

pub use ccch::{CcchSlot, CcchUnit};
pub use channel::{Channel, ChannelIdTable};
pub use dcch_frame::{DcchControl, DcchFrame};
pub use dcch_link::{DcchFrameOutcome, DcchLink, DcchMessage};
pub use error::L2Error;
pub use pcch_schedule::{PcchChannel, PcchSchedule};
pub use sdb::{Sdb, SdbPayload, SdbType};
pub use segment_assembler::{AssembledMessage, Segment, SegmentAssembler};
pub use segment_split::MessageSegments;
pub use slot_numbering::SlotNumbering;
