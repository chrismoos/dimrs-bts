//! Cell parameters that are fixed for iDEN phones. Values without a citation are
//! not specified by STD-32.

/// Spacing between carrier numbers.
pub const CHANNEL_STEP_HZ: u64 = 12_500;

/// Slots from a downlink slot to sub-slot 0 of the uplink (STD-32).
pub const SUB_SLOT_PHASE_SLOTS: f64 = 1.3783;

/// A PCCH slot is one with SN mod `PCCH_INTERLEAVE` = `PCCH_OFFSET` (STD-32 §4.2.3.2).
pub const PCCH_INTERLEAVE: u8 = 6;
pub const PCCH_OFFSET: u8 = 0;
/// Every `BCCH_INTERLEAVE`th PCCH slot is the BCCH.
pub const BCCH_INTERLEAVE: u8 = 4;
/// PA_NSUB, the paging sub-channels that phones are divided across.
pub const PAGING_SUBCHANNELS: u8 = 9;

pub const ACCESS_MAX_TX: u8 = 8;
/// The access times are multiples of 30 ms.
pub const ACCESS_FIXED_WAIT_MS: u16 = 390;
pub const ACCESS_INITIAL_RTX_MS: u16 = 60;
pub const ACCESS_MAX_RTX_MS: u16 = 1920;
pub const ACCESS_ACT: bool = true;
pub const ACCESS_ATT: bool = true;
pub const ACCESS_RE: bool = false;

pub const T3206_HOURS: u8 = 1;
/// A multiple of 10 h.
pub const T3212_HOURS: u16 = 10;
/// A multiple of 4 s. Also how long a dedicated channel stays reserved for a phone, because
/// STD-32 gives the phone this long to act on the assignment.
pub const T3130_SECONDS: u8 = 20;
/// A multiple of 4 s.
pub const T3132_SECONDS: u8 = 12;

pub const DTX_PERIOD: u8 = 4;
/// Even, up to 30.
pub const MS_FAIL_WINDOW: u8 = 12;
/// Even, up to 30.
pub const MS_FAIL_THRESHOLD: u8 = 0;
/// A multiple of 4, up to 60.
pub const SERVING_WINDOW: u8 = 28;
/// Cell Basic Parameters octet 1, "option" in STD-32, meaning unknown.
pub const CELL_BASIC_OPTION_OCTET: u8 = 0xD3;

/// Access classes octet of a neighbor cell, meaning unknown.
pub const NEIGHBOR_CLASSES: u8 = 0xAA;
pub const NEIGHBOR_FOREGROUND_MAX: u8 = 3;
pub const NEIGHBOR_FOREGROUND_WINDOW: u8 = 7;
pub const NEIGHBOR_FAIL_THRESHOLD: u8 = 4;
/// 14 dB or more.
pub const NEIGHBOR_CINR_THRESHOLD_DB: u8 = 16;

pub const REGISTRATION_ACK_TIMEOUT_MS: u64 = 720;
pub const REGISTRATION_COMPLETION_TIMEOUT_MS: u64 = 10_000;
pub const REGISTRATION_MAX_RETRIES: u8 = 5;
