//! iDEN downlink transmitter: full-outbound slot assembly and the four-sub-carrier modulator
//! (ARIB RCR STD-32 Fascicle 2 §3.3 and §4.2).
//!
//! | Stage | Input | Output | Type |
//! |---|---|---|---|
//! | Channel coding | SDB bits and an NTU channel payload | SI-TU and NTU real symbols | [`SlotPayload`] |
//! | Slot assembly | real symbols, the color code and the slot type | one slot of 240 complex cells | [`SlotAssembler`] |
//! | Modulation | a stream of slots | complex baseband at the radio's rate | [`Modulator`] |
//!
//! The channel coding, the slot map and the sync and pilot values are `dimrs-coding`'s and
//! `dimrs-phy`'s, the ones the receiver decodes and equalizes against, so a loopback through
//! `dimrs-rx` is an exact inverse and not a second implementation of the same tables.
//!
//! Positions 49 and 57 of sub-carriers 1 and 2 hold either STD-32 pilots or copies of the steal
//! and color codes, by slot type. [`InnerPilotPolicy`] selects between them.
//!
//! A control carrier transmits continuously, so [`Modulator::next_slot`] is a streaming call that
//! keeps the transmit pulse, the sub-carrier mixers and the resampler state across slot boundaries
//! and allocates nothing after construction. Its defining property is the per-slot sub-carrier phase
//! restart of [`slot_phase`]: each sub-carrier is phase zero at its own slot's first sync symbol,
//! which a receiver with a continuous mixer sees as ±90° of rotation per slot.
//!
//! ```
//! use dimrs_coding::ColorCode;
//! use dimrs_coding::maps::{NTU_RS, SITU_RS, StealCode};
//! use dimrs_l2::SdbType;
//! use dimrs_tx::{Modulator, ModulatorConfig, SlotAssembler, SlotRealSymbols};
//!
//! let assembler = SlotAssembler::new();
//! let mut modulator = Modulator::new(ModulatorConfig {
//!     output_rate_hz: 1_000_000,
//!     ..ModulatorConfig::default()
//! })?;
//! let slot = assembler.assemble(&SlotRealSymbols {
//!     color_code: ColorCode::new(12)?,
//!     sdb_type: SdbType::Bcch,
//!     steal_code: StealCode::NoSteal,
//!     situ: [1; SITU_RS],
//!     ntu: [1; NTU_RS],
//! });
//! assert_eq!(modulator.next_slot(&slot).len(), 14_900);
//! assert_eq!(modulator.next_slot(&slot).len(), 15_000);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod error;
mod inner_pilot_policy;
mod modulator;
mod peak_guard;
mod power;
mod slot_assembler;
mod slot_payload;
mod subcarrier_synth;

pub use error::TxError;
pub use inner_pilot_policy::{InnerPilotForm, InnerPilotPolicy};
pub use modulator::{Modulator, ModulatorConfig};
pub use peak_guard::check_sample_range;
pub use power::{Gain, PowerMeter};
pub use slot_assembler::{SlotAssembler, silent_slot};
pub use slot_payload::{NtuPayload, SlotPayload, SlotRealSymbols};
pub use subcarrier_synth::{SLOT_PHASE_PERIOD, SLOT_SAMPLES, slot_phase};
