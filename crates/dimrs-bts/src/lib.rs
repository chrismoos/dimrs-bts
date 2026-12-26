//! iDEN base station runtime: one process, one radio, one cell.
//!
//! | Module | Contents |
//! |---|---|
//! | [`config`] | the YAML cell configuration, with `sdr_hal`'s radio section flattened in |
//! | [`radio`] | opening the radio and splitting it into transmit and receive halves |
//! | [`clock`] | the free-running slot clock, and the slot count the receiver reads |
//! | [`downlink`] | what every 15 ms slot contains, and its modulation |
//! | [`uplink`] | streaming the uplink and decoding random access |
//! | [`control`] | answering a Channel Request with an Immediate Assignment |
//! | [`capture`] | triggered raw I/Q recording with a JSON sidecar |
//!
//! [`run`] wires them together: the transmit loop runs in the calling thread and the receive
//! decoder thread holds the uplink receiver, the control logic and the capture recorder. A
//! separate reader drains the radio into a bounded sample queue. TX and the decoder share only
//! the published slot count and the CCCH queue, both lock-free, so the transmit path never waits
//! on a decode. [`run_with_radio`] takes a radio already open, which is how a caller runs the
//! cell on [`radio::loopback`] and reads the transmitted samples back.
//!
//! ## Bring-up on a real radio
//!
//! Set `radio.kind` and its device fields to the backend and build with that backend's feature
//! (`cargo build --release -p dimrs-bts --features uhd-backend`). `radio.sample_rate_hz` must be a
//! whole-Hz rate that the device reports and that divides a 15 ms slot. `band_plan`
//! must be set for a network that does not number its carriers from 851 MHz.
//!
//! The receive sample index has to line up with the transmit slot counter. The offset between them
//! is the transmit pulse delay plus the loop delay of the device, which `sdr-hal` measures when the
//! radio opens. `radio.rx_to_tx_delay_ns` replaces the measurement. On [`radio::loopback`] there is
//! no device delay.
//!
//! An offset that is wrong by more than `uplink.phase_tolerance_slots` reads as
//!
//! ```text
//! WARN  a CRC-19 valid random-access burst at t=0.193370s sits off the sub-slot grid, ...
//! ```
//!
//! with `unplaced=` climbing in the `uplink window` lines: the burst is real and its CRC passes,
//! and only the grid is wrong. The startup line prints the tolerance in samples. Two errors do
//! not read that way: a whole slot of error places bursts on the wrong slot number, which looks
//! like CRC-valid bursts holding no Channel Request, and half a slot puts them in the wrong
//! sub-slot, which answers with the wrong Request Reference.

mod calls;
pub mod capture;
pub mod clock;
pub mod config;
pub mod control;
mod dedicated;
pub mod dispatch;
pub mod downlink;
mod error;
pub(crate) mod hub_ptt;
pub mod operations;
pub mod protocol;
pub mod radio;
pub mod realtime;
mod registration;
mod runtime;
mod rx_queue;
pub mod sip;
mod sms;
pub mod sms_hub;
mod test_audio;
mod traffic;
pub mod uplink;
mod wall_clock;

pub use config::BtsConfig;
pub use error::BtsError;
pub use runtime::{RunOptions, RunSummary, run, run_managed, run_with_radio};

mod voice;
pub use voice::VoiceCodec;
