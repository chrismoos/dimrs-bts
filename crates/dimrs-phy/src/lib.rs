//! iDEN layer 1 receiver stages: four-sub-carrier channelizer, symbol timing, slot sync,
//! STD-32 sync and pilot references, and the known-reference equalizer.
//!
//! The front end runs [`Prep`] (DC, band center, resampling to 100 kS/s, symbol-clock
//! correction), [`SubcarrierBank`] (four mixers and the 401-tap RRC matched filter),
//! [`TimingTrack`] (squarer timing), [`sample_symbols`] (with the f_k·τ correction) and
//! [`find_slot_start`] / [`slot_tensor`] (lag-60 lattice and per-slot rotation), producing
//! [`Slot`]s. [`FrontEnd`] chains them for a whole record. The stages are batch first,
//! as stateful structs that a streaming receiver can drive block by block.
//!
//! [`Equalizer`] maps slots into the STD-32 frame against the known symbols of
//! [`KnownSymbols`] and returns [`EqSlot`]s with per-cell noise variances. [`Slot`] and
//! [`SlotNoiseVar`] are the `dimrs-coding` types, so its decoders read the equalizer's output
//! directly.
//!
//! The uplink is a separate, per-burst chain: [`detect_bursts`] finds the power regions of
//! a sparse record and [`UplinkBurstFrontEnd`] locks, equalizes and reads one burst against
//! [`UplinkReference`]. None of the downlink's second-scale smoothing applies to a 5 ms burst.

pub mod air;
pub mod burst_detector;
mod equalizer;
mod error;
mod frontend;
pub mod prep;
pub mod reference;
mod sampler;
pub mod slot_sync;
pub mod subcarrier_bank;
pub mod timing;
pub mod uplink_burst;
pub mod uplink_reference;

pub use air::{
    SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL, SLOT_SYMBOLS, SUBCARRIER_HZ, SUBCARRIERS, SYMBOL_RATE_HZ,
    Slot, SlotNoiseVar, Streams,
};
pub use burst_detector::{BurstDetection, BurstDetectorConfig, PowerRegion, detect_bursts};
pub use equalizer::{EqOutput, EqSlot, Equalizer, EqualizerConfig, decide_qam};
pub use error::PhyError;
pub use frontend::{FrontEnd, FrontEndConfig, FrontEndOutput, Spectrum};
pub use prep::{CenterMode, Prep, PrepConfig, PrepInfo, Prepared, SearchWindow, SymbolRateMode};
pub use reference::{DeviatingCell, InnerPilots, KnownSymbols, ReferenceSchedule, deviating_cells};
pub use sampler::{Symbols, sample_symbols};
pub use slot_sync::{SlotAlignment, find_slot_start, lag_coherence_map, lattice_mask, slot_tensor};
pub use subcarrier_bank::{ChannelizerMethod, SubcarrierBank, SubcarrierBankConfig, channelize};
pub use timing::{TimingConfig, TimingEstimate, TimingTrack};
pub use uplink_burst::{BurstLock, UplinkBurstConfig, UplinkBurstEq, UplinkBurstFrontEnd};
pub use uplink_reference::UplinkReference;
