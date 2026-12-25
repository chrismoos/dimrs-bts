//! iDEN receiver runtime: wideband input, per-carrier slicing and worker threads, the slot
//! pipeline from front end to layer 3, events and metrics. Radio input uses the `sdr-hal`
//! radio traits.
//!
//! The crate contains the batch, single-threaded [`BatchReceiver`] for one carrier of a recorded
//! file (front end, equalizer, SDB, PCCH, TCCH and DCCH decode), the per-slot [`slot_decoder`]
//! and the [`layer2`] pass over its output, and the burst-oriented [`UplinkReceiver`] for the
//! inbound random-access channel.
//!
//! The uplink scrambler is seeded from the **downlink** slot number of the random-access slot, so
//! [`UplinkReceiver`] takes its numbering from an [`UplinkSlotSource`]. A pair of recordings
//! uses [`DownlinkCompanionSlots`], built from a decoded downlink companion record, and a base
//! station uses [`FrameCounterSlots`], built from its own transmit frame counter.

mod batch_receiver;
mod error;
pub mod layer2;
pub mod radio;
pub mod slot_decoder;
pub mod uplink;
pub mod uplink_basic;

pub use batch_receiver::{
    BatchConfig, BatchOutput, BatchReceiver, DEFAULT_MAX_REFERENCE_DEVIATION_DEG,
    ReferenceAdaptation,
};
pub use error::RxError;
pub use layer2::{Layer2Event, Layer2EventKind, Layer2Summary};
pub use radio::{IqFileRadio, IqFileRadioRx, IqFileRadioTx};
pub use slot_decoder::{
    DecodeSummary, DecodedRecord, DecodedSlot, PcchSlot, SlotChannel, SlotNumberingSource,
    decode_record,
};
pub use uplink::{
    DEFAULT_PHASE_TOLERANCE_SLOTS, DEFAULT_SLOT_SEARCH, DEFAULT_SUB_SLOT_PHASE_SLOTS,
    DownlinkCompanionSlots, FrameCounterSlots, SubSlotGrid, SubSlotPosition, UplinkBurst,
    UplinkConfig, UplinkOutput, UplinkReceiver, UplinkSlotSource, UplinkSummary,
};
pub use uplink_basic::{
    BasicSlotBurst, BasicSlotConfig, BasicSlotL3, BasicSlotLattice, BasicSlotLink,
    BasicSlotReceiver, BasicSlotSummary, CodewordError, LinkOutcome,
};
