//! Cell configuration, one YAML file.
//!
//! The radio section is `sdr_hal::config::DeviceConfig` flattened, so `kind` and its device fields
//! come straight from the radio layer and this crate adds only the sample rate and the transmit
//! level. Everything else describes the cell: the band plan, the identity the System
//! Information messages include, the capture triggers and the log levels. Parameters that do not
//! depend on the site are constants in [`crate::protocol`].
//!
//! [`BtsConfig::validate`] runs on load. Field-level encoding limits are checked by building the
//! System Information parameters and encoding them, so an unrepresentable value is reported as
//! the STD-32 field that cannot hold it rather than as a generic range error.
//!
//! The default band plan numbers downlink carriers as 851.000 + 0.0125·N MHz. Some networks use
//! 850.000 + 0.0125·N MHz.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use dimrs_coding::ColorCode;
use dimrs_l2::sdb::PcchInterleaves;
use dimrs_l2::segment_assembler::MAX_MESSAGE_OCTETS;
use dimrs_l2::{PcchSchedule, segment_assembler};
use dimrs_l3::ie::NetworkCode;
use dimrs_l3::optional_ie::{NeighborCell, NeighborCellList, OptionalIe};
use dimrs_l3::system_information_0::{CellStatus, SystemInformation0Params};
use dimrs_l3::system_information_1::{
    CellAccessParams, CellBasicParams, CellPtiMax, SystemInformation1Params,
};
use sdr_hal::config::DeviceConfig;

use crate::BtsError;
use crate::protocol;

/// Slots per second on the downlink: a 15 ms slot (STD-32 §4.2.2.2).
pub const SLOTS_PER_SECOND_NUMERATOR: u64 = 1000;
/// Slot period in milliseconds (STD-32 §4.2.2.2).
pub const SLOT_PERIOD_MS: u64 = 15;

/// Access classes the barred-class bitmap of the Cell Access Parameters IE can name.
const ACCESS_CLASSES: u8 = 16;
/// The widest carrier number the 12-bit carrier fields hold.
const CARRIER_MAX: u16 = 0x0FFF;
const DEFAULT_TX_BANDWIDTH_HZ: u32 = 200_000;
/// Largest oscillator offset, as a fraction of the sample rate, that keeps the carrier clear of Nyquist.
const TX_LO_OFFSET_MAX_RATE_FRACTION: f64 = 0.4;
/// The widest Regional Network Code the 3-octet entry holds.
const REGIONAL_NETWORK_CODE_MAX: u32 = 0x00FF_FFFF;

/// Cell Basic Parameters octet 2 bit 8. Networks set it, and its meaning is unknown.
const CELL_BASIC_OCTET2_BIT8: bool = true;
/// Cell Basic Parameters octet 4 low nibble. Networks send zero, and its meaning is unknown.
const CELL_BASIC_SERVING_WINDOW_LOW_NIBBLE: u8 = 0;
/// Cell Access Parameters octet 2 high nibble, spare in STD-32. Networks send 1.
const CELL_ACCESS_OCTET2_HIGH_NIBBLE: u8 = 1;
/// Cell Access Parameters octet 3, spare in STD-32. Networks send $09.
const CELL_ACCESS_OCTET3: u8 = 0x09;
/// Cell Utilization bit 1, "option" in STD-32. Networks set it.
const CELL_UTILIZATION_OPTION_BIT: bool = true;

const DEFAULT_UPLINK_BASE_HZ: u64 = 806_000_000;
const DEFAULT_DOWNLINK_BASE_HZ: u64 = 851_000_000;
const DEFAULT_INTERCONNECT_LOCATION_AREA: u16 = 50;
const DEFAULT_DISPATCH_LOCATION_AREA: u16 = 63;
const DEFAULT_SERVICE_AREA_ID: u8 = 1;
const DEFAULT_REGIONAL_NETWORK_CODE: u32 = 660;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BtsConfig {
    #[serde(default, alias = "voice_rate")]
    pub voice_codec: crate::VoiceCodec,
    pub radio: RadioSection,
    #[serde(default)]
    pub band_plan: BandPlan,
    pub cell: CellConfig,
    #[serde(default)]
    pub access: AccessConfig,
    #[serde(default)]
    pub registration: RegistrationConfig,
    #[serde(default)]
    pub calls: CallConfig,
    #[serde(default)]
    pub sip: crate::sip::SipConfig,
    #[serde(default)]
    pub sms_hub: crate::sms_hub::SmsHubConfig,
    #[serde(default)]
    pub dispatch: DispatchConfig,
    #[serde(default)]
    pub neighbors: Vec<NeighborConfig>,
    #[serde(default)]
    pub uplink: UplinkSection,
    #[serde(default)]
    pub capture: CaptureConfig,
    #[serde(default)]
    pub log: LogConfig,
    #[serde(default)]
    pub realtime: crate::realtime::Config,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DispatchConfig {
    pub capture_only: bool,
    pub forward_speech: bool,
}

const MAX_SPEECH_CAPTURE_SECONDS: u16 = 10;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CallConfig {
    pub speech_capture_seconds: u16,
    pub unmatched_number_audio: Option<std::path::PathBuf>,
    pub unmatched_number_audio_loop: bool,
}

const REGISTRATION_GROUPS_MAX: usize = 2;
const REGISTRATION_ID_MAX: u32 = 0xFF_FFFF;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RegistrationConfig {
    pub enabled: bool,
    pub allow_unknown: bool,
    pub request_imei: bool,
    pub group_ids: Vec<u32>,
}
impl Default for RegistrationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            allow_unknown: true,
            request_imei: true,
            group_ids: vec![1],
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UplinkSection {
    /// Samples decoded in one pass, ms. The burst detector works over a whole window.
    #[serde(default = "default_uplink_window_ms")]
    pub window_ms: u32,
    /// How far a burst may sit from its grid point before it stops being a sub-slot burst.
    #[serde(default = "default_phase_tolerance_slots")]
    pub phase_tolerance_slots: f64,
    /// Measure the random-access burst residual at runtime and shift the slot grid to zero it, so
    /// reserved-access basic slots align without manual per-launch calibration. Needs real uplink
    /// bursts, so leave it off for loopback and captures.
    #[serde(default)]
    pub auto_calibrate: bool,
    /// Minimum basic-slot sync correlation to attempt a decode. Lower it for a weak uplink, where
    /// CRC-29 still rejects false bursts. Raise it to reject noise.
    #[serde(default = "default_basic_min_sync_score")]
    pub basic_min_sync_score: f64,
}

fn default_basic_min_sync_score() -> f64 {
    0.85
}

fn default_uplink_window_ms() -> u32 {
    90
}

fn default_phase_tolerance_slots() -> f64 {
    dimrs_rx::DEFAULT_PHASE_TOLERANCE_SLOTS
}

impl Default for UplinkSection {
    fn default() -> Self {
        Self {
            window_ms: default_uplink_window_ms(),
            phase_tolerance_slots: default_phase_tolerance_slots(),
            auto_calibrate: false,
            basic_min_sync_score: default_basic_min_sync_score(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct RadioSection {
    #[serde(flatten)]
    pub device: DeviceConfig,
    /// Rate handed to the radio for both directions. The modulator synthesizes at 100 kS/s and
    /// interpolates to this rate.
    pub sample_rate_hz: u32,
    #[serde(default)]
    pub tx_bandwidth_hz: Option<u32>,
    /// Analog receive bandwidth. Defaults to the sample rate.
    #[serde(default)]
    pub rx_bandwidth_hz: Option<u32>,
    #[serde(default = "default_tx_level_db")]
    pub tx_level_db: TxLevel,
    #[serde(default)]
    pub network_tx_gain_db: Option<f64>,
    #[serde(default)]
    pub tx_lo_offset_hz: Option<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxLevelMode {
    Auto,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub enum TxLevel {
    Decibels(f32),
    Mode(TxLevelMode),
}

fn default_tx_level_db() -> TxLevel {
    TxLevel::Mode(TxLevelMode::Auto)
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BandPlan {
    pub uplink_base_hz: u64,
    pub downlink_base_hz: u64,
}

impl Default for BandPlan {
    fn default() -> Self {
        Self {
            uplink_base_hz: DEFAULT_UPLINK_BASE_HZ,
            downlink_base_hz: DEFAULT_DOWNLINK_BASE_HZ,
        }
    }
}

impl BandPlan {
    pub fn downlink_hz(&self, carrier: u16) -> u64 {
        self.downlink_base_hz + protocol::CHANNEL_STEP_HZ * u64::from(carrier)
    }

    pub fn uplink_hz(&self, carrier: u16) -> u64 {
        self.uplink_base_hz + protocol::CHANNEL_STEP_HZ * u64::from(carrier)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LocationArea {
    pub interconnect: u16,
    pub dispatch: u16,
}

impl Default for LocationArea {
    fn default() -> Self {
        Self {
            interconnect: DEFAULT_INTERCONNECT_LOCATION_AREA,
            dispatch: DEFAULT_DISPATCH_LOCATION_AREA,
        }
    }
}

/// Cell status of the Cell Utilization IE (STD-32 Table 4.5.3.6-12).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CellStatusConfig {
    #[default]
    Operational,
    Barred,
    NotUsed,
    Isolated,
}

impl CellStatusConfig {
    fn to_l3(self) -> CellStatus {
        match self {
            Self::Operational => CellStatus::FullyOperational,
            Self::Barred => CellStatus::Barred,
            Self::NotUsed => CellStatus::NotUsed,
            Self::Isolated => CellStatus::Isolated,
        }
    }
}

/// cell_Pti_max, the mobile's maximum transmit power (STD-32 Table 4.5.3.6-11).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
pub enum PtiMaxConfig {
    #[serde(rename = "watts_20")]
    Watts20,
    #[serde(rename = "watts_10")]
    Watts10,
    #[default]
    #[serde(rename = "watts_5")]
    Watts5,
    #[serde(rename = "watts_2")]
    Watts2,
    #[serde(rename = "watts_1")]
    Watts1,
    #[serde(rename = "milliwatts_500")]
    Milliwatts500,
}

impl PtiMaxConfig {
    fn to_l3(self) -> CellPtiMax {
        match self {
            Self::Watts20 => CellPtiMax::Watts20,
            Self::Watts10 => CellPtiMax::Watts10,
            Self::Watts5 => CellPtiMax::Watts5,
            Self::Watts2 => CellPtiMax::Watts2,
            Self::Watts1 => CellPtiMax::Watts1,
            Self::Milliwatts500 => CellPtiMax::Milliwatts500,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellConfig {
    /// Control carrier number, which the band plan turns into two frequencies.
    pub carrier: u16,
    pub color_code: u8,
    pub mcc: u16,
    pub ndc: u16,
    /// NDC digits, which decides whether a one-digit NDC is sent as `9` or `09`.
    #[serde(default = "default_ndc_digits")]
    pub ndc_digits: u8,
    pub cell_id: u16,
    #[serde(default)]
    pub location_area: LocationArea,
    #[serde(default = "default_service_area_id")]
    pub service_area_id: u8,
    #[serde(default = "default_regional_network_code")]
    pub regional_network_code: u32,
    #[serde(default)]
    pub operator_codes: Vec<u16>,
    #[serde(default)]
    pub status: CellStatusConfig,
    #[serde(default)]
    pub basic: CellBasicSection,
}

fn default_ndc_digits() -> u8 {
    2
}

fn default_service_area_id() -> u8 {
    DEFAULT_SERVICE_AREA_ID
}

fn default_regional_network_code() -> u32 {
    DEFAULT_REGIONAL_NETWORK_CODE
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CellBasicSection {
    pub pti_max: PtiMaxConfig,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AccessConfig {
    /// Access classes to bar, 0 to 15.
    pub barred_classes: Vec<u8>,
}

/// One entry of the Neighbor Cell List IE.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeighborConfig {
    pub color_code: u8,
    pub carrier: u16,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum CaptureTrigger {
    DispatchAccess,
    DecodeFailure,
    RandomAccess,
    Assignment,
    ChannelTransfer,
    Speech,
    AlwaysUplink,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CaptureFormat {
    #[default]
    WavF32,
    WavI16,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureConfig {
    #[serde(default = "default_capture_dir")]
    pub dir: PathBuf,
    #[serde(default)]
    pub triggers: Vec<CaptureTrigger>,
    /// Samples kept before a trigger, ms. The ring buffer holds this much so the burst that
    /// fired the trigger is in the file.
    #[serde(default = "default_capture_pre_ms")]
    pub pre_ms: u32,
    /// Samples written after a trigger, ms.
    #[serde(default = "default_capture_post_ms")]
    pub post_ms: u32,
    #[serde(default)]
    pub format: CaptureFormat,
    #[serde(default = "default_capture_max_bytes")]
    pub max_bytes: u64,
    #[serde(default = "default_capture_max_files")]
    pub max_files: usize,
}

fn default_capture_max_bytes() -> u64 {
    1024 * 1024 * 1024
}
fn default_capture_max_files() -> usize {
    200
}

fn default_capture_dir() -> PathBuf {
    PathBuf::from("captures/bts")
}

fn default_capture_pre_ms() -> u32 {
    50
}

fn default_capture_post_ms() -> u32 {
    500
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            dir: default_capture_dir(),
            triggers: Vec::new(),
            pre_ms: default_capture_pre_ms(),
            post_ms: default_capture_post_ms(),
            format: CaptureFormat::default(),
            max_bytes: default_capture_max_bytes(),
            max_files: default_capture_max_files(),
        }
    }
}

impl CaptureConfig {
    pub fn triggers_on(&self, trigger: CaptureTrigger) -> bool {
        self.triggers.contains(&trigger)
            || (trigger == CaptureTrigger::ChannelTransfer
                && self.triggers.contains(&CaptureTrigger::Assignment))
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogConfig {
    #[serde(default = "default_log_level")]
    pub level: String,
    /// Per-slot `trace!`, very verbose.
    #[serde(default)]
    pub slots: bool,
    /// Print what the uplink receiver decodes.
    #[serde(default = "default_true")]
    pub decoded_slots: bool,
}

fn default_log_level() -> String {
    "info".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: default_log_level(),
            slots: false,
            decoded_slots: true,
        }
    }
}

fn invalid(field: &'static str, detail: impl Into<String>) -> BtsError {
    BtsError::Config {
        field,
        detail: detail.into(),
    }
}

impl BtsConfig {
    pub fn load(path: &Path) -> Result<Self, BtsError> {
        let text = std::fs::read_to_string(path).map_err(|source| BtsError::ConfigRead {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&text, path)
    }

    /// Parses and validates YAML. `path` is used only in errors.
    pub fn parse(text: &str, path: &Path) -> Result<Self, BtsError> {
        let config: Self = serde_yaml::from_str(text).map_err(|source| BtsError::ConfigParse {
            path: path.display().to_string(),
            source,
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn color_code(&self) -> Result<ColorCode, BtsError> {
        ColorCode::new(self.cell.color_code).map_err(|e| invalid("cell.color_code", e.to_string()))
    }

    pub fn samples_per_slot(&self) -> Result<u32, BtsError> {
        let numerator = u64::from(self.radio.sample_rate_hz) * SLOT_PERIOD_MS;
        if !numerator.is_multiple_of(SLOTS_PER_SECOND_NUMERATOR) {
            return Err(invalid(
                "radio.sample_rate_hz",
                format!(
                    "{} Hz does not give a whole number of samples in a {SLOT_PERIOD_MS} ms slot",
                    self.radio.sample_rate_hz
                ),
            ));
        }
        Ok((numerator / SLOTS_PER_SECOND_NUMERATOR) as u32)
    }

    pub fn pcch_interleaves(&self) -> PcchInterleaves {
        PcchInterleaves {
            pcch_interleave: protocol::PCCH_INTERLEAVE,
            bcch_interleave: protocol::BCCH_INTERLEAVE,
        }
    }

    pub fn pcch_schedule(&self) -> PcchSchedule {
        PcchSchedule {
            pcch_interleave: protocol::PCCH_INTERLEAVE,
            bcch_interleave: protocol::BCCH_INTERLEAVE,
            offset: protocol::PCCH_OFFSET,
        }
    }

    pub fn downlink_frequency_hz(&self) -> u64 {
        self.band_plan.downlink_hz(self.cell.carrier)
    }

    pub fn uplink_frequency_hz(&self) -> u64 {
        self.band_plan.uplink_hz(self.cell.carrier)
    }

    pub fn tx_bandwidth_hz(&self) -> u32 {
        self.radio.tx_bandwidth_hz.unwrap_or_else(|| {
            // The analog filter is centered on the oscillator, not on the carrier.
            let offset_hz = self.radio.tx_lo_offset_hz.unwrap_or(0).unsigned_abs();
            DEFAULT_TX_BANDWIDTH_HZ + 2 * offset_hz as u32
        })
    }

    pub fn rx_bandwidth_hz(&self) -> u32 {
        self.radio
            .rx_bandwidth_hz
            .unwrap_or(self.radio.sample_rate_hz)
    }

    fn network_code(&self) -> Result<NetworkCode, BtsError> {
        NetworkCode::from_digits(self.cell.mcc, self.cell.ndc, self.cell.ndc_digits)
            .map_err(|e| invalid("cell.mcc / cell.ndc", e.to_string()))
    }

    fn barred_access_classes(&self) -> Result<u16, BtsError> {
        let mut mask = 0u16;
        for &class in &self.access.barred_classes {
            if class >= ACCESS_CLASSES {
                return Err(invalid(
                    "access.barred_classes",
                    format!("class {class} is not below {ACCESS_CLASSES}"),
                ));
            }
            mask |= 1 << class;
        }
        Ok(mask)
    }

    pub fn system_information_0(&self) -> Result<SystemInformation0Params, BtsError> {
        Ok(SystemInformation0Params {
            network: self.network_code()?,
            local_lai: self.cell.location_area.interconnect,
            cell_id: self.cell.cell_id,
            cell_status: self.cell.status.to_l3(),
            cell_utilization_option_bit: CELL_UTILIZATION_OPTION_BIT,
            cell_utilization_spare: 0,
            regional_networks: vec![self.cell.regional_network_code],
            operator_ids: self.cell.operator_codes.clone(),
        })
    }

    pub(crate) fn tcch_system_information(
        &self,
    ) -> Result<dimrs_l3::TcchSystemInformation, BtsError> {
        let basic = self.system_information_1()?.cell_basic.octets()?;
        // The TCCH system information includes these two option octets, which STD-32 does not
        // define.
        const TCCH_OPTIONS: [u8; 2] = [0, 0x86];
        const TCCH_CELL_BASIC_PREFIX_OCTETS: usize = 4;
        Ok(dimrs_l3::TcchSystemInformation {
            trailing: Vec::new(),
            cell_basic_prefix: basic[..TCCH_CELL_BASIC_PREFIX_OCTETS]
                .try_into()
                .expect("cell basic has six octets"),
            octets6_7: TCCH_OPTIONS,
            foreground_max: protocol::NEIGHBOR_FOREGROUND_MAX,
            foreground_window: protocol::NEIGHBOR_FOREGROUND_WINDOW,
            foreground_fail_threshold: protocol::NEIGHBOR_FAIL_THRESHOLD,
            foreground_cinr_threshold_db: protocol::NEIGHBOR_CINR_THRESHOLD_DB,
            neighbors: self
                .neighbors
                .iter()
                .map(|neighbor| dimrs_l3::tcch_system_information::TcchNeighbor {
                    color_code: neighbor.color_code,
                    carrier: neighbor.carrier,
                })
                .collect(),
        })
    }

    pub fn system_information_1(&self) -> Result<SystemInformation1Params, BtsError> {
        let mut optional_ies = Vec::new();
        if !self.neighbors.is_empty() {
            optional_ies.push(OptionalIe::NeighborCellList(NeighborCellList {
                foreground_max: protocol::NEIGHBOR_FOREGROUND_MAX,
                foreground_window: protocol::NEIGHBOR_FOREGROUND_WINDOW,
                foreground_fail_threshold: protocol::NEIGHBOR_FAIL_THRESHOLD,
                foreground_cinr_threshold_db: protocol::NEIGHBOR_CINR_THRESHOLD_DB,
                cells: self
                    .neighbors
                    .iter()
                    .map(|n| NeighborCell {
                        classes: protocol::NEIGHBOR_CLASSES,
                        color_code: n.color_code,
                        carrier: n.carrier,
                    })
                    .collect(),
            }));
        }
        Ok(SystemInformation1Params {
            location_areas_interconnect: vec![self.cell.location_area.interconnect],
            location_areas_dispatch: vec![self.cell.location_area.dispatch],
            option: Vec::new(),
            service_area_id: self.cell.service_area_id,
            cell_basic: CellBasicParams {
                option_octet: protocol::CELL_BASIC_OPTION_OCTET,
                cell_pti_max: self.cell.basic.pti_max.to_l3(),
                octet2_bit8: CELL_BASIC_OCTET2_BIT8,
                dtx_period: protocol::DTX_PERIOD,
                ms_fail_window: protocol::MS_FAIL_WINDOW,
                ms_fail_threshold: protocol::MS_FAIL_THRESHOLD,
                serving_window: protocol::SERVING_WINDOW,
                serving_window_low_nibble: CELL_BASIC_SERVING_WINDOW_LOW_NIBBLE,
                color_code: self.cell.color_code,
                pcch_carrier: self.cell.carrier,
            },
            cell_access: CellAccessParams {
                max_tx: protocol::ACCESS_MAX_TX,
                fixed_wait_time_ms: protocol::ACCESS_FIXED_WAIT_MS,
                octet2_high_nibble: CELL_ACCESS_OCTET2_HIGH_NIBBLE,
                initial_rtx_time_ms: protocol::ACCESS_INITIAL_RTX_MS,
                octet3: CELL_ACCESS_OCTET3,
                max_rtx_time_ms: protocol::ACCESS_MAX_RTX_MS,
                pa_nsub: protocol::PAGING_SUBCHANNELS,
                act: protocol::ACCESS_ACT,
                att: protocol::ACCESS_ATT,
                option_bit: false,
                re: protocol::ACCESS_RE,
                barred_access_classes: self.barred_access_classes()?,
                t3206_h: protocol::T3206_HOURS,
                t3212_h: protocol::T3212_HOURS,
                t3130_s: protocol::T3130_SECONDS,
                t3132_s: protocol::T3132_SECONDS,
            },
            optional_ies,
        })
    }

    /// Checks everything that can be checked without a radio: the sample rate, the band plan, and
    /// that both System Information messages encode and fit
    /// the BCCH's 15 segments.
    pub fn validate(&self) -> Result<(), BtsError> {
        self.sms_hub
            .validate()
            .map_err(|detail| invalid("sms_hub", detail))?;
        self.sip
            .validate()
            .map_err(|detail| invalid("sip", detail))?;
        if self.registration.group_ids.len() > REGISTRATION_GROUPS_MAX
            || self
                .registration
                .group_ids
                .iter()
                .any(|id| *id > REGISTRATION_ID_MAX)
        {
            return Err(invalid(
                "registration",
                "requires at most two 24-bit group IDs",
            ));
        }
        if self.voice_codec == crate::VoiceCodec::Vselp4200 {
            return Err(invalid(
                "voice_codec",
                "vselp_4200 (6:1) telephone calls are not supported. Select voice_codec: vselp_8000",
            ));
        }
        self.validate_radio()?;
        self.validate_band_plan()?;
        self.validate_cell()?;
        if self.dispatch.capture_only && self.dispatch.forward_speech {
            return Err(invalid(
                "dispatch.capture_only",
                "cannot be combined with forward_speech",
            ));
        }
        if crate::control::voice_channel_pool(self.voice_codec, &self.pcch_schedule()).is_empty() {
            return Err(invalid(
                "voice_codec",
                "no voice channel fits around the configured control channel",
            ));
        }

        if self.calls.unmatched_number_audio_loop && self.calls.unmatched_number_audio.is_none() {
            return Err(invalid(
                "calls.unmatched_number_audio_loop",
                "requires unmatched_number_audio",
            ));
        }
        if self.calls.speech_capture_seconds > MAX_SPEECH_CAPTURE_SECONDS {
            return Err(invalid(
                "calls.speech_capture_seconds",
                "must be between 0 (disabled) and 10 seconds",
            ));
        }
        self.realtime
            .validate()
            .map_err(|field| invalid(field, "must be between 1 and 99"))?;
        self.validate_uplink()?;
        self.validate_capture()?;
        self.validate_system_information()?;
        Ok(())
    }

    fn validate_radio(&self) -> Result<(), BtsError> {
        if self.radio.sample_rate_hz < dimrs_phy::SAMPLE_RATE_HZ {
            return Err(invalid(
                "radio.sample_rate_hz",
                format!(
                    "{} Hz is below the {} Hz the modulator synthesizes at",
                    self.radio.sample_rate_hz,
                    dimrs_phy::SAMPLE_RATE_HZ
                ),
            ));
        }
        self.samples_per_slot()?;
        if let TxLevel::Decibels(level_db) = self.radio.tx_level_db
            && !level_db.is_finite()
        {
            return Err(invalid(
                "radio.tx_level_db",
                format!("{level_db} is not a finite level"),
            ));
        }
        if let Some(gain_db) = self.radio.network_tx_gain_db
            && (!gain_db.is_finite() || !matches!(self.radio.device, DeviceConfig::Network { .. }))
        {
            return Err(invalid(
                "radio.network_tx_gain_db",
                "requires a finite gain in dB and a network radio",
            ));
        }
        let offset_max_hz = f64::from(self.radio.sample_rate_hz) * TX_LO_OFFSET_MAX_RATE_FRACTION;
        if let Some(offset_hz) = self.radio.tx_lo_offset_hz
            && offset_hz.unsigned_abs() as f64 > offset_max_hz
        {
            return Err(invalid(
                "radio.tx_lo_offset_hz",
                format!("must be within ±{offset_max_hz:.0} Hz at this sample rate"),
            ));
        }
        if self.radio.tx_bandwidth_hz == Some(0) {
            return Err(invalid("radio.tx_bandwidth_hz", "must be positive"));
        }
        if let Some(bandwidth_hz) = self.radio.rx_bandwidth_hz
            && bandwidth_hz == 0
        {
            return Err(invalid("radio.rx_bandwidth_hz", "must be positive"));
        }
        Ok(())
    }

    fn validate_band_plan(&self) -> Result<(), BtsError> {
        let plan = &self.band_plan;
        if plan.downlink_base_hz <= plan.uplink_base_hz {
            return Err(invalid(
                "band_plan.downlink_base_hz",
                format!(
                    "{} Hz is not above the uplink base {} Hz",
                    plan.downlink_base_hz, plan.uplink_base_hz
                ),
            ));
        }
        Ok(())
    }

    fn validate_cell(&self) -> Result<(), BtsError> {
        self.color_code()?;
        if self.cell.carrier > CARRIER_MAX {
            return Err(invalid(
                "cell.carrier",
                format!("{} exceeds the 12-bit carrier field", self.cell.carrier),
            ));
        }
        if self.cell.regional_network_code > REGIONAL_NETWORK_CODE_MAX {
            return Err(invalid(
                "cell.regional_network_code",
                format!(
                    "{} exceeds the 3-octet entry",
                    self.cell.regional_network_code
                ),
            ));
        }
        self.network_code()?;
        for neighbor in &self.neighbors {
            if neighbor.carrier > CARRIER_MAX {
                return Err(invalid(
                    "neighbors[].carrier",
                    format!("{} exceeds the 12-bit carrier field", neighbor.carrier),
                ));
            }
            ColorCode::new(neighbor.color_code)
                .map_err(|e| invalid("neighbors[].color_code", e.to_string()))?;
        }
        Ok(())
    }

    fn validate_uplink(&self) -> Result<(), BtsError> {
        if self.uplink.window_ms == 0 {
            return Err(invalid("uplink.window_ms", "must be positive"));
        }
        if !(self.uplink.phase_tolerance_slots > 0.0 && self.uplink.phase_tolerance_slots <= 0.5) {
            return Err(invalid(
                "uplink.phase_tolerance_slots",
                format!(
                    "{} is not in (0, 0.5], and the two sub-slot phases are 0.5 slots apart",
                    self.uplink.phase_tolerance_slots
                ),
            ));
        }
        Ok(())
    }

    pub fn uplink_window_samples(&self) -> usize {
        self.radio.sample_rate_hz as usize * self.uplink.window_ms as usize / 1000
    }

    fn validate_capture(&self) -> Result<(), BtsError> {
        if self.capture.triggers.is_empty() {
            return Ok(());
        }
        if self.capture.post_ms == 0 {
            return Err(invalid(
                "capture.post_ms",
                "must be positive when a trigger is configured",
            ));
        }
        // A burst trigger fires after its whole receive window has been pushed, so the burst is
        // only in the file when the pre-trigger ring holds a window.
        let burst_triggered = self.capture.triggers_on(CaptureTrigger::DispatchAccess)
            || self.capture.triggers_on(CaptureTrigger::RandomAccess)
            || self.capture.triggers_on(CaptureTrigger::Assignment)
            || self.capture.triggers_on(CaptureTrigger::DecodeFailure)
            || self.capture.triggers_on(CaptureTrigger::Speech);
        if burst_triggered && self.capture.pre_ms < self.uplink.window_ms {
            return Err(invalid(
                "capture.pre_ms",
                format!(
                    "{} ms is less than the {} ms uplink window, and a burst trigger fires only \
                     after its whole window is recorded, so the burst that fired it would not be \
                     in the file",
                    self.capture.pre_ms, self.uplink.window_ms
                ),
            ));
        }
        Ok(())
    }

    fn validate_system_information(&self) -> Result<(), BtsError> {
        let si0 = self
            .system_information_0()?
            .encode()
            .map_err(|e| invalid("cell", e.to_string()))?;
        let si1 = self
            .system_information_1()?
            .encode()
            .map_err(|e| invalid("cell", e.to_string()))?;
        for (field, octets) in [
            ("cell", si0.len()),
            (
                "access",
                si1.len() + dimrs_l3::optional_ie::LOCAL_TIME_IE_OCTETS,
            ),
        ] {
            if octets > MAX_MESSAGE_OCTETS {
                return Err(invalid(
                    field,
                    format!(
                        "System Information of {octets} octets needs more than the \
                         {} segments the BCCH tag can count",
                        segment_assembler::MAX_SEGMENTS
                    ),
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../tests/data/full.yaml");
    const MINIMAL: &str = include_str!("../tests/data/bts.example.yaml");

    fn example() -> BtsConfig {
        BtsConfig::parse(EXAMPLE, Path::new("full.yaml")).expect("the example is valid")
    }

    #[test]
    fn the_band_plan_defaults_to_800_mhz_and_can_be_replaced() {
        let block = "band_plan:\n  uplink_base_hz: 806000000\n  downlink_base_hz: 851000000\n";
        assert!(MINIMAL.contains(block));
        let omitted =
            BtsConfig::parse(&MINIMAL.replace(block, ""), Path::new("bts.example.yaml")).unwrap();
        assert_eq!(omitted.downlink_frequency_hz(), 855_312_500);
        assert_eq!(omitted.uplink_frequency_hz(), 810_312_500);
        let replaced = MINIMAL
            .replace("806000000", "805000000")
            .replace("851000000", "850000000");
        let replaced = BtsConfig::parse(&replaced, Path::new("bts.example.yaml")).unwrap();
        assert_eq!(replaced.downlink_frequency_hz(), 854_312_500);
        assert_eq!(replaced.uplink_frequency_hz(), 809_312_500);
    }

    #[test]
    fn shipped_configurations_parse() {
        for (name, text) in [
            ("bts.uhd.yaml", include_str!("../../../config/bts.uhd.yaml")),
            (
                "bts.plutosky.yaml",
                include_str!("../../../config/bts.plutosky.yaml"),
            ),
            (
                "bts.lime.yaml",
                include_str!("../../../config/bts.lime.yaml"),
            ),
            (
                "bts.bladerf.yaml",
                include_str!("../../../config/bts.bladerf.yaml"),
            ),
            (
                "bts.network.yaml",
                include_str!("../../../config/bts.network.yaml"),
            ),
            #[cfg(feature = "sip-backend")]
            (
                "bts.uhd.sip.yaml",
                include_str!("../../../config/bts.uhd.sip.yaml"),
            ),
        ] {
            BtsConfig::parse(text, Path::new(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }

    #[test]
    fn omitted_protocol_parameters_default_to_the_explicit_values() {
        let minimal =
            BtsConfig::parse(MINIMAL, Path::new("bts.example.yaml")).expect("the example is valid");
        let full = example();
        assert_eq!(
            format!("{:?}", minimal.cell.location_area),
            format!("{:?}", full.cell.location_area)
        );
        assert_eq!(minimal.cell.service_area_id, full.cell.service_area_id);
        assert_eq!(
            minimal.cell.regional_network_code,
            full.cell.regional_network_code
        );
        assert_eq!(
            format!("{:?}", minimal.cell.basic),
            format!("{:?}", full.cell.basic)
        );
        assert_eq!(
            format!("{:?}", minimal.registration),
            format!("{:?}", full.registration)
        );
        assert_eq!(minimal.uplink.window_ms, full.uplink.window_ms);
        assert_eq!(
            minimal.uplink.phase_tolerance_slots,
            full.uplink.phase_tolerance_slots
        );
    }

    #[test]
    fn automatic_and_numeric_transmit_levels_parse() {
        assert!(matches!(
            example().radio.tx_level_db,
            TxLevel::Decibels(-13.0)
        ));
        let config = with_line("tx_level_db: -13.0", "tx_level_db: auto").unwrap();
        assert!(matches!(
            config.radio.tx_level_db,
            TxLevel::Mode(TxLevelMode::Auto)
        ));
        let config = with_line("  tx_level_db: -13.0\n", "").unwrap();
        assert!(matches!(
            config.radio.tx_level_db,
            TxLevel::Mode(TxLevelMode::Auto)
        ));
        assert!(with_line("tx_level_db: -13.0", "tx_level_db: automatic").is_err());
        assert!(with_line("tx_level_db: -13.0", "tx_level_db: .nan").is_err());
    }

    #[test]
    fn the_example_config_parses_and_validates() {
        let config = example();
        assert_eq!(config.cell.carrier, 345);
        assert_eq!(config.cell.color_code, 4);
        assert_eq!(config.samples_per_slot().unwrap(), 15_000);
        assert_eq!(config.downlink_frequency_hz(), 855_312_500);
        assert_eq!(config.uplink_frequency_hz(), 810_312_500);
        assert_eq!(config.pcch_schedule().pcch_interleave, 6);
        assert_eq!(config.pcch_schedule().bcch_interleave, 4);
        assert!(config.capture.triggers_on(CaptureTrigger::RandomAccess));
        assert!(config.capture.triggers_on(CaptureTrigger::Assignment));
        assert!(!config.capture.triggers_on(CaptureTrigger::AlwaysUplink));
    }

    #[test]
    fn the_example_system_information_round_trips_through_the_decoder() {
        let config = example();
        let si0 = config.system_information_0().unwrap().encode().unwrap();
        let decoded = dimrs_l3::SystemInformation0::parse(&si0).unwrap();
        assert_eq!(decoded.cell_identifier.cell_id, 48);
        assert_eq!(decoded.cell_identifier.local_lai, 50);
        assert_eq!(decoded.regional_networks, vec![660]);
        assert_eq!(decoded.operator_ids, vec![160]);

        let si1 = config.system_information_1().unwrap().encode().unwrap();
        let decoded = dimrs_l3::SystemInformation1::parse(&si1).unwrap();
        assert_eq!(decoded.cell_basic.color_code, 4);
        assert_eq!(decoded.cell_basic.pcch_carrier, 345);
        assert_eq!(decoded.cell_access.max_tx, 8);
        assert_eq!(decoded.cell_access.pa_nsub, 9);
    }

    fn with_line(replace: &str, with: &str) -> Result<BtsConfig, BtsError> {
        let text = EXAMPLE.replace(replace, with);
        assert_ne!(text, EXAMPLE, "the example does not contain {replace:?}");
        BtsConfig::parse(&text, Path::new("full.yaml"))
    }

    fn field_of(error: BtsError) -> &'static str {
        match error {
            BtsError::Config { field, .. } => field,
            other => panic!("expected a configuration error, got {other}"),
        }
    }

    #[test]
    fn a_sample_rate_below_the_modulator_names_its_field() {
        let error = with_line("sample_rate_hz: 1000000", "sample_rate_hz: 50000").unwrap_err();
        assert_eq!(field_of(error), "radio.sample_rate_hz");
    }

    #[test]
    fn a_sample_rate_with_a_fractional_slot_names_its_field() {
        let error = with_line("sample_rate_hz: 1000000", "sample_rate_hz: 1000001").unwrap_err();
        assert_eq!(field_of(error), "radio.sample_rate_hz");
    }

    #[test]
    fn a_color_code_past_four_bits_names_its_field() {
        let error = with_line("color_code: 4", "color_code: 16").unwrap_err();
        assert_eq!(field_of(error), "cell.color_code");
    }

    #[test]
    fn a_barred_class_past_the_bitmap_names_its_field() {
        let error = with_line("barred_classes: []", "barred_classes: [16]").unwrap_err();
        assert_eq!(field_of(error), "access.barred_classes");
    }

    #[test]
    fn an_unknown_key_is_rejected_rather_than_ignored() {
        let text = format!("{EXAMPLE}\nunknown_section: 1\n");
        let error = BtsConfig::parse(&text, Path::new("full.yaml")).unwrap_err();
        assert!(
            matches!(error, BtsError::ConfigParse { .. }),
            "expected a parse error, got {error}"
        );
    }

    #[test]
    fn the_remote_radio_example_receives_on_the_uplink_frequency() {
        let text = include_str!("../../../config/bts.network.yaml");
        let config = BtsConfig::parse(text, Path::new("bts.network.yaml")).unwrap();
        assert_eq!(config.radio.device.kind_name(), "network");
        assert!(config.radio.device.has_rx());
        assert_eq!(config.downlink_frequency_hz(), 860_850_000);
        assert_eq!(config.uplink_frequency_hz(), 815_850_000);
        assert_eq!(config.radio.sample_rate_hz, 800_000);
    }

    #[test]
    fn the_radio_kind_selects_the_sdr_hal_device_configuration() {
        let config = example();
        assert_eq!(config.radio.device.kind_name(), "noop");
        let text = EXAMPLE.replace(
            "  kind: noop\n",
            "  kind: file_output\n  path: captures/bts/downlink.wav\n",
        );
        let config = BtsConfig::parse(&text, Path::new("full.yaml")).unwrap();
        assert_eq!(config.radio.device.kind_name(), "file_output");
        assert!(!config.radio.device.has_rx());
    }

    #[test]
    fn transmit_bandwidth_can_be_narrower_than_the_sample_rate() {
        let default = example();
        assert_eq!(default.tx_bandwidth_hz(), 200_000);
        let text = EXAMPLE.replace(
            "  sample_rate_hz: 1000000",
            "  sample_rate_hz: 1000000\n  tx_bandwidth_hz: 30000",
        );
        let config = BtsConfig::parse(&text, Path::new("full.yaml")).unwrap();
        assert_eq!(config.tx_bandwidth_hz(), 30_000);
        assert_eq!(config.radio.sample_rate_hz, 1_000_000);
        let text = text.replace("tx_bandwidth_hz: 30000", "tx_bandwidth_hz: 0");
        assert_eq!(
            field_of(BtsConfig::parse(&text, Path::new("full.yaml")).unwrap_err()),
            "radio.tx_bandwidth_hz"
        );
    }

    #[test]
    fn an_oscillator_offset_widens_the_default_transmit_filter_and_stays_inside_the_sample_rate() {
        let with_offset = |lines: &str| {
            with_line(
                "sample_rate_hz: 1000000",
                &format!("sample_rate_hz: 1000000\n  {lines}"),
            )
        };
        let config = with_offset("tx_lo_offset_hz: -100000").unwrap();
        assert_eq!(config.radio.tx_lo_offset_hz, Some(-100_000));
        assert_eq!(config.tx_bandwidth_hz(), 400_000);
        let config = with_offset("tx_lo_offset_hz: 100000\n  tx_bandwidth_hz: 300000").unwrap();
        assert_eq!(config.tx_bandwidth_hz(), 300_000);
        assert!(with_offset("tx_lo_offset_hz: 400000").is_ok());
        for offset_hz in ["400001", "-9223372036854775808"] {
            let error = with_offset(&format!("tx_lo_offset_hz: {offset_hz}")).unwrap_err();
            assert_eq!(field_of(error), "radio.tx_lo_offset_hz");
        }
    }

    #[test]
    fn a_zero_uplink_window_names_its_field() {
        let error = with_line("window_ms: 90", "window_ms: 0").unwrap_err();
        assert_eq!(field_of(error), "uplink.window_ms");
    }

    #[test]
    fn a_phase_tolerance_wider_than_half_a_slot_names_its_field() {
        let error =
            with_line("phase_tolerance_slots: 0.04", "phase_tolerance_slots: 0.6").unwrap_err();
        assert_eq!(field_of(error), "uplink.phase_tolerance_slots");
    }

    #[test]
    fn a_pre_trigger_window_shorter_than_the_uplink_window_names_its_field() {
        let error = with_line("pre_ms: 300", "pre_ms: 89").unwrap_err();
        assert_eq!(field_of(error), "capture.pre_ms");
    }

    #[test]
    fn omitted_uplink_window_uses_the_low_latency_default() {
        let text = EXAMPLE.replace("  window_ms: 90\n", "");
        let config = BtsConfig::parse(&text, Path::new("full.yaml")).unwrap();
        assert_eq!(config.uplink.window_ms, 90);
    }

    #[test]
    fn the_uplink_window_is_the_configured_period_of_samples() {
        let config = example();
        assert_eq!(config.uplink_window_samples(), 90_000);
    }
    #[test]
    fn invalid_registration_settings_are_rejected() {
        for text in [
            EXAMPLE.replace("group_ids: [1]", "group_ids: [16777216]"),
            EXAMPLE.replace("group_ids: [1]", "group_ids: [1,2,3]"),
        ] {
            assert!(BtsConfig::parse(&text, Path::new("invalid.yaml")).is_err());
        }
    }
    #[test]
    fn codec_configuration_rejects_unsupported_voice_before_startup() {
        for value in ["vselp_4200", "6:1"] {
            let text = EXAMPLE.replace("vselp_8000", value);
            let error = BtsConfig::parse(&text, Path::new("example.yaml")).unwrap_err();
            assert!(
                matches!(error, BtsError::Config { field: "voice_codec", ref detail }
                if detail.contains("not supported") && detail.contains("vselp_8000"))
            );
        }
        for setting in [
            "voice_codec: vselp_8000",
            "voice_codec: '3:1'",
            "voice_rate: '3:1'",
        ] {
            let text = EXAMPLE.replacen("voice_codec: vselp_8000", setting, 1);
            let config = BtsConfig::parse(&text, Path::new("example.yaml")).unwrap();
            assert_eq!(config.voice_codec, crate::VoiceCodec::Vselp8000);
        }
        let alias = EXAMPLE.replacen("voice_codec: vselp_8000", "voice_rate: '6:1'", 1);
        assert!(matches!(
            BtsConfig::parse(&alias, Path::new("alias.yaml")),
            Err(BtsError::Config {
                field: "voice_codec",
                ..
            })
        ));
    }

    #[test]
    fn unknown_call_settings_are_rejected() {
        let yaml = format!("{EXAMPLE}\ncalls:\n  unknown_setting: value\n");
        assert!(BtsConfig::parse(&yaml, Path::new("unknown.yaml")).is_err());
    }

    #[test]
    fn voice_channel_overrides_are_not_configuration_fields() {
        for section in [
            "calls:\n  channel_identifier: 0x19",
            "calls:\n  additional_channel_identifiers: [0x1A]",
            "dispatch:\n  channel_identifiers: [0x2A]",
        ] {
            let text = format!("{EXAMPLE}\n{section}\n");
            assert!(matches!(
                BtsConfig::parse(&text, Path::new("example.yaml")),
                Err(BtsError::ConfigParse { .. })
            ));
        }
    }

    #[test]
    fn yaml_subscriber_number_routes_are_rejected() {
        for section in ["calls:\n  numbers:", "sip:\n  inbound_subscribers:"] {
            let text = format!("{EXAMPLE}\n{section}\n    '1001': '316010123450001'\n");
            assert!(BtsConfig::parse(&text, Path::new("full.yaml")).is_err());
        }
    }

    #[test]
    fn speech_capture_duration_defaults_to_disabled_and_is_bounded() {
        let original = BtsConfig::parse(EXAMPLE, Path::new("full.yaml")).unwrap();
        assert_eq!(original.calls.speech_capture_seconds, 0);
        for seconds in [0, 1, 10] {
            let text = format!("{EXAMPLE}\ncalls:\n  speech_capture_seconds: {seconds}\n");
            let profile = BtsConfig::parse(&text, Path::new("full.yaml")).unwrap();
            assert_eq!(profile.calls.speech_capture_seconds, seconds);
        }
        let text = format!("{EXAMPLE}\ncalls:\n  speech_capture_seconds: 11\n");
        let error = BtsConfig::parse(&text, Path::new("full.yaml")).unwrap_err();
        assert_eq!(field_of(error), "calls.speech_capture_seconds");
    }
}
