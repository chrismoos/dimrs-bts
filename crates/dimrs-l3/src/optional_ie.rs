//! Optional IEs follow STD-32 Table 4.5.3.6-21. Known fixed and single-octet layouts retain raw values when their meanings are undocumented.

mod channel_fields;
pub mod establishment;
pub mod neighbor_classification;
pub mod tail;
pub mod timing_alignment;
pub use establishment::EstablishmentCause;
pub use neighbor_classification::{
    NeighborCellClassification, NeighborPriority, ReconnectionClass,
};
pub use tail::RrOptionalFields;
pub use timing_alignment::TimingAlignment;

use serde::Serialize;

use crate::L3Error;
use crate::common_ie::{self, CommonIe};
use crate::encode;
use crate::encode::{NIBBLE_MAX, OCTET_MAX};
use crate::ie::{ChannelAssignment, ChannelDescriptor, Reader, carrier, high_nibble, low_nibble};
use crate::radio_resource::CellMeasurement;
use crate::system_information_1::{
    CELL_ACCESS_OCTETS, CELL_BASIC_OCTETS, CellAccessParameters, CellBasicParameters,
};

/// Cell availability, fixed-length (STD-32 Table 4.5.3.6-21).
pub const IEI_CELL_UTILISATION: u8 = 0x53;
// STD-32 Tables 4.5.3.6-21/-33/-34/-36 define channel IEIs and value lengths.
pub const IEI_CHANNEL_ASSIGNMENT: u8 = 0x50;
pub const IEI_CHANNEL_DESCRIPTION: u8 = 0x64;
pub const IEI_CHANNEL_DESCRIPTION_LIST: u8 = 0x65;
// STD-32 Tables 4.5.3.6-21/-23/-29 define fixed cell parameter values.
pub const IEI_CELL_ACCESS: u8 = 0x60;
pub const IEI_CELL_BASIC: u8 = 0x61;
// STD-32 Table 4.5.3.6-21 assigns these tagged RR fields.
pub const IEI_TALKGROUP_INDEX: u8 = 0x54;
pub const IEI_GROUP_CALL_MODIFIER: u8 = 0x55;
pub const IEI_INDIVIDUAL_ID_FRAGMENT: u8 = 0x57;
pub const IEI_ESTABLISHMENT_CAUSE: u8 = 0x68;
/// Cell Handover Parameters, type 3.
pub const IEI_CELL_HANDOVER: u8 = 0x62;
/// Cell Reselection Parameters, type 3.
pub const IEI_CELL_RESELECTION: u8 = 0x63;
/// Cell Reconnection Parameters, type 3.
pub const IEI_CELL_RECONNECTION: u8 = 0x67;
/// STD-32 Table 4.5.3.6-44.
pub const IEI_LOCATION_AREA_LIST: u8 = 0x69;
/// STD-32 Table 4.5.3.6-45.
pub const IEI_MEASUREMENT_RESULTS: u8 = 0x6A;
/// STD-32 Table 4.5.3.6-49.
pub const IEI_REGIONAL_NETWORK_INFORMATION: u8 = 0x6E;
const LOCATION_AREA_OCTETS: usize = 2;
const REGIONAL_NETWORK_OCTETS: usize = 3;
const REGIONAL_NETWORK_CODE_MAX: u32 = 0x00FF_FFFF;
/// Neighbor Cell List, type 4.
pub const IEI_NEIGHBOR_CELL_LIST: u8 = 0x6B;
/// Call Time Limit Parameters, type 3.
pub const IEI_CALL_TIME_LIMIT: u8 = 0x6C;
/// Local Time, type 3.
pub const IEI_LOCAL_TIME: u8 = 0x6D;
pub const LOCAL_TIME_IE_OCTETS: usize = 5;
/// Service Area ID, type 3.
pub const IEI_SERVICE_AREA_ID: u8 = 0x72;
/// Site position on US iDEN (not in STD-32), type 4 with LI 7.
pub const IEI_SITE_POSITION: u8 = 0x41;

const IEI_END: u8 = 0x00;
const IEI_FIXED_OPTION: u8 = 0x66;
// STD-32 Tables 4.5.3.6-1/-2 make both high-bit IE forms one octet long.
const SINGLE_OCTET_MARKER: u8 = 0x80;
// Table 4.5.3.6-21 lists two value octets for 0x6F. Table -48 defines three.
const IEI_RANDOM_REFERENCE_UNRESOLVED: u8 = 0x6F;
// Table 4.5.3.6-21 lists nine value octets for 0x70. Table -50 defines two.
const IEI_REQUEST_REFERENCE_UNRESOLVED: u8 = 0x70;
// STD-32 Tables 4.5.3.6-21/-46/-52/-55 define these fixed one-octet values.
pub const IEI_RR_CAUSE: u8 = 0x71;
pub const IEI_TIMING_ALIGNMENT: u8 = 0x74;
pub const IEI_MOBILE_STATION_STATUS: u8 = 0x75;
const MAX_SERVICE_AREA_ID: u8 = 99;
const ALL_SERVICE_AREAS: u8 = 0xFF;
const FIXED_LENGTHS: [(u8, usize); 19] = [
    (IEI_RR_CAUSE, 1),
    (IEI_TIMING_ALIGNMENT, 1),
    (IEI_MOBILE_STATION_STATUS, 1),
    (IEI_CELL_HANDOVER, 2),
    (IEI_CELL_RESELECTION, 2),
    (IEI_CELL_RECONNECTION, 2),
    (IEI_CALL_TIME_LIMIT, 2),
    (IEI_LOCAL_TIME, 4),
    (IEI_SERVICE_AREA_ID, 1),
    (IEI_CELL_UTILISATION, 1),
    (IEI_FIXED_OPTION, 1),
    (IEI_TALKGROUP_INDEX, 1),
    (IEI_GROUP_CALL_MODIFIER, 1),
    (IEI_INDIVIDUAL_ID_FRAGMENT, 2),
    (IEI_ESTABLISHMENT_CAUSE, 1),
    (IEI_CHANNEL_ASSIGNMENT, crate::ie::CHANNEL_IE_OCTETS),
    (IEI_CHANNEL_DESCRIPTION, crate::ie::CHANNEL_IE_OCTETS),
    (IEI_CELL_ACCESS, CELL_ACCESS_OCTETS),
    (IEI_CELL_BASIC, CELL_BASIC_OCTETS),
];

pub(crate) fn channel_description_has_undecoded_elements(value: &ChannelDescriptor) -> bool {
    channel_fields::description_has_undecoded_elements(value)
}

fn has_unresolved_length(iei: u8) -> bool {
    matches!(
        iei,
        IEI_RANDOM_REFERENCE_UNRESOLVED | IEI_REQUEST_REFERENCE_UNRESOLVED
    )
}

fn fixed_length(iei: u8) -> Option<usize> {
    if let Some(length) = common_ie::fixed_value_length(iei) {
        Some(length)
    } else if iei & SINGLE_OCTET_MARKER != 0 {
        Some(0)
    } else {
        FIXED_LENGTHS
            .iter()
            .find(|(key, _)| *key == iei)
            .map(|(_, length)| *length)
    }
}

/// CINR fields are coded as dB − 14.
const CINR_OFFSET_DB: u8 = 14;
/// The handover report interval is coded in units of 24.
const REPORT_INTERVAL_UNIT: u16 = 24;
// STD-32 Table 4.5.3.6-30 limits max_candidates to 0 through 5.
const MAX_HANDOVER_CANDIDATES: u8 = 5;
/// Call time limits are coded in units of 10 s.
const CALL_TIME_LIMIT_UNIT_S: u16 = 10;
const NEIGHBOR_HEADER_OCTETS: usize = 2;
const NEIGHBOR_CELL_OCTETS: usize = 3;
const SITE_POSITION_OCTETS: usize = 7;
/// Site position units per degree: 1/14 062.5 degree (0.256 arcsec) per step.
pub const SITE_POSITION_STEPS_PER_DEGREE: f64 = 14_062.5;
/// A site position magnitude is three octets.
const SITE_POSITION_STEPS_MAX: u32 = 0x00FF_FFFF;

/// Cell Handover Parameters ($62).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellHandoverParameters {
    pub max_candidates: u8,
    /// 24 × the coded value. STD-32 does not state the unit.
    pub report_interval: u16,
    pub cinr_threshold_db: u8,
    pub cinr_hysteresis_db: u8,
}

impl CellHandoverParameters {
    pub fn has_undecoded_elements(&self) -> bool {
        self.max_candidates > MAX_HANDOVER_CANDIDATES
    }

    pub(crate) fn from_octets([a, b]: [u8; 2]) -> Self {
        Self {
            max_candidates: high_nibble(a),
            report_interval: REPORT_INTERVAL_UNIT * u16::from(low_nibble(a)),
            cinr_threshold_db: high_nibble(b) + CINR_OFFSET_DB,
            cinr_hysteresis_db: low_nibble(b),
        }
    }

    pub(crate) fn octets(&self) -> Result<[u8; 2], L3Error> {
        Ok([
            encode::nibbles(
                encode::fits("max_candidates", u32::from(self.max_candidates), NIBBLE_MAX)?,
                encode::in_units(
                    "hdvr_report_interval",
                    u32::from(self.report_interval),
                    u32::from(REPORT_INTERVAL_UNIT),
                    NIBBLE_MAX,
                )?,
            ),
            encode::nibbles(
                cinr_code("hdvr_CINRo_threshold", self.cinr_threshold_db)?,
                encode::fits(
                    "hdvr_CINRo_hysteresis",
                    u32::from(self.cinr_hysteresis_db),
                    NIBBLE_MAX,
                )?,
            ),
        ])
    }
}

/// STD-32 Table 4.5.3.6-32 packs the period in bits 8–5 and spare bits in bits 4–1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellReselectionParameters {
    /// Coded high-nibble value. STD-32 Table 4.5.3.6-32 does not specify its time unit.
    pub measurement_period: u8,
    pub spare_bits: u8,
    pub cinr_threshold_db: u8,
    pub cinr_hysteresis_db: u8,
}

/// STD-32 Table 4.5.3.6-31 packs low CINR in bits 8–5 and spare bits in bits 4–1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellReconnectionParameters {
    pub cinr_low_db: u8,
    pub spare_bits: u8,
    pub cinr_threshold_db: u8,
    pub cinr_hysteresis_db: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(into = "neighbor_classification::NeighborCellDetails")]
pub struct NeighborCell {
    pub classes: u8,
    pub color_code: u8,
    pub carrier: u16,
}

impl NeighborCell {
    pub fn classification(&self) -> NeighborCellClassification {
        NeighborCellClassification::from_octet(self.classes)
    }
}

/// Neighbor Cell List ($6B).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NeighborCellList {
    pub foreground_max: u8,
    pub foreground_window: u8,
    pub foreground_fail_threshold: u8,
    pub foreground_cinr_threshold_db: u8,
    pub cells: Vec<NeighborCell>,
}

impl NeighborCellList {
    pub fn has_undecoded_elements(&self) -> bool {
        self.cells
            .iter()
            .any(|cell| cell.classification().has_undecoded_elements())
    }

    pub(crate) fn from_value(value: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(value);
        let [window, threshold] = r.array()?;
        if !(value.len() - NEIGHBOR_HEADER_OCTETS).is_multiple_of(NEIGHBOR_CELL_OCTETS) {
            return Err(L3Error::NotEncodable {
                field: "neighbor cell list length",
                value: value.len() as u32,
            });
        }
        let cells = value[NEIGHBOR_HEADER_OCTETS..]
            .as_chunks::<NEIGHBOR_CELL_OCTETS>()
            .0
            .iter()
            .map(|c| NeighborCell {
                classes: c[0],
                color_code: high_nibble(c[1]),
                carrier: carrier(c[1], c[2]),
            })
            .collect();
        Ok(Self {
            foreground_max: high_nibble(window),
            foreground_window: low_nibble(window),
            foreground_fail_threshold: high_nibble(threshold),
            foreground_cinr_threshold_db: low_nibble(threshold) + CINR_OFFSET_DB,
            cells,
        })
    }
    pub(crate) fn value(&self) -> Result<Vec<u8>, L3Error> {
        let mut value = vec![
            encode::nibbles(
                encode::fits("foreground_max", u32::from(self.foreground_max), NIBBLE_MAX)?,
                encode::fits(
                    "foreground_window",
                    u32::from(self.foreground_window),
                    NIBBLE_MAX,
                )?,
            ),
            encode::nibbles(
                encode::fits(
                    "foreground_fail_threshold",
                    u32::from(self.foreground_fail_threshold),
                    NIBBLE_MAX,
                )?,
                cinr_code(
                    "foreground_CINR_threshold",
                    self.foreground_cinr_threshold_db,
                )?,
            ),
        ];
        for cell in &self.cells {
            let (high, low) = encode::carrier_halves("neighbor carrier", cell.carrier)?;
            value.extend_from_slice(&[
                cell.classes,
                encode::nibbles(
                    encode::fits(
                        "neighbor color_code",
                        u32::from(cell.color_code),
                        NIBBLE_MAX,
                    )?,
                    high,
                ),
                low,
            ]);
        }
        Ok(value)
    }
}

/// Call Time Limit Parameters ($6C).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CallTimeLimit {
    pub interconnect_timeout_s: u16,
    pub dispatch_timeout_s: u16,
}

/// Local Time ($6D, STD-32 Table 4.5.3.6-43).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LocalTime {
    pub month: u8,
    /// 1 = Sunday.
    pub weekday: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

impl LocalTime {
    /// Month in the high nibble and weekday in the low nibble, day in binary, hour and minute
    /// in BCD with digit 1 (the tens) in the low nibble.
    fn from_value([month_weekday, day, hour, minute]: [u8; 4]) -> Self {
        let bcd = |o: u8| low_nibble(o) * 10 + high_nibble(o);
        Self {
            month: high_nibble(month_weekday),
            weekday: low_nibble(month_weekday),
            day,
            hour: bcd(hour),
            minute: bcd(minute),
        }
    }
}

/// IE $41 on US iDEN, the site position. STD-32 does not define it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct SitePosition {
    /// First value octet, $0D on US iDEN.
    pub octet1: u8,
    /// 1/14 062.5 degree steps.
    pub latitude_steps: u32,
    /// 1/14 062.5 degree steps. The sign is not interpreted.
    pub longitude_steps: u32,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
}

impl SitePosition {
    fn from_value(v: [u8; SITE_POSITION_OCTETS]) -> Self {
        let latitude_steps = u32::from_be_bytes([0, v[1], v[2], v[3]]);
        let longitude_steps = u32::from_be_bytes([0, v[4], v[5], v[6]]);
        Self {
            octet1: v[0],
            latitude_steps,
            longitude_steps,
            latitude_deg: f64::from(latitude_steps) / SITE_POSITION_STEPS_PER_DEGREE,
            longitude_deg: f64::from(longitude_steps) / SITE_POSITION_STEPS_PER_DEGREE,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "ie", rename_all = "snake_case")]
#[non_exhaustive]
pub enum OptionalIe {
    Common(CommonIe),
    RadioResourceCause {
        value: u8,
    },
    TimingAlignment(TimingAlignment),
    MobileStationStatus {
        status: u8,
    },
    CellAccess(CellAccessParameters),
    CellBasic(CellBasicParameters),
    ChannelAssignment(ChannelAssignment),
    ChannelDescription(ChannelDescriptor),
    ChannelDescriptionList {
        channels: Vec<ChannelDescriptor>,
    },
    TalkgroupIndex {
        value: u8,
    },
    GroupCallModifier {
        modifier: u8,
    },
    IndividualIdFragment {
        fragment: u16,
    },
    EstablishmentCause {
        cause: EstablishmentCause,
    },
    CellAvailability(crate::system_information_0::CellUtilization),
    ServiceAreaId {
        value: u8,
    },
    CellHandover(CellHandoverParameters),
    CellReselection(CellReselectionParameters),
    CellReconnection(CellReconnectionParameters),
    LocationAreaList {
        location_areas: Vec<u16>,
    },
    MeasurementResults {
        cells: Vec<CellMeasurement>,
    },
    RegionalNetworkInformation {
        network_codes: Vec<u32>,
    },
    NeighborCellList(NeighborCellList),
    CallTimeLimit(CallTimeLimit),
    LocalTime(LocalTime),
    SitePosition(SitePosition),
    /// Includes the unresolved IEI and all remaining bytes, and must be the final optional element.
    OpaqueTail {
        #[serde(serialize_with = "crate::hex::serialize")]
        octets: Vec<u8>,
    },
    Unknown {
        /// For STD-32 type 1/2 IEs, this retains the complete octet, including content bits.
        iei: u8,
        #[serde(serialize_with = "crate::hex::serialize")]
        value: Vec<u8>,
    },
}

impl OptionalIe {
    pub fn has_undecoded_elements(&self) -> bool {
        match self {
            Self::Common(value) => value.has_undecoded_elements(),
            Self::RadioResourceCause { .. } => true,
            Self::TimingAlignment(value) => value.has_undecoded_elements(),
            Self::MobileStationStatus { .. } => false,
            Self::ChannelAssignment(value) => {
                channel_fields::assignment_has_undecoded_elements(value)
            }
            Self::ChannelDescription(value) => {
                channel_fields::description_has_undecoded_elements(value)
            }
            Self::ChannelDescriptionList { channels } => channels
                .iter()
                .any(channel_fields::description_has_undecoded_elements),
            Self::CellAvailability(_)
            | Self::CellAccess(_)
            | Self::CellBasic(_)
            | Self::SitePosition(_)
            | Self::OpaqueTail { .. }
            | Self::Unknown { .. } => true,
            Self::ServiceAreaId { value } => {
                *value > MAX_SERVICE_AREA_ID && *value != ALL_SERVICE_AREAS
            }
            Self::TalkgroupIndex { value } => *value == 0,
            Self::GroupCallModifier { modifier } => {
                !crate::call_abort::modifier_is_defined(*modifier)
            }
            Self::EstablishmentCause { cause } => !cause.is_defined(),
            Self::CellHandover(value) => value.has_undecoded_elements(),
            Self::NeighborCellList(value) => value.has_undecoded_elements(),
            Self::IndividualIdFragment { .. }
            | Self::CellReselection(_)
            | Self::CellReconnection(_)
            | Self::LocationAreaList { .. }
            | Self::MeasurementResults { .. }
            | Self::RegionalNetworkInformation { .. }
            | Self::CallTimeLimit(_)
            | Self::LocalTime(_) => false,
        }
    }

    pub fn iei(&self) -> u8 {
        match self {
            Self::RadioResourceCause { .. } => IEI_RR_CAUSE,
            Self::TimingAlignment(_) => IEI_TIMING_ALIGNMENT,
            Self::MobileStationStatus { .. } => IEI_MOBILE_STATION_STATUS,
            Self::Common(value) => value.iei(),
            Self::CellAccess(_) => IEI_CELL_ACCESS,
            Self::CellBasic(_) => IEI_CELL_BASIC,
            Self::ChannelAssignment(_) => IEI_CHANNEL_ASSIGNMENT,
            Self::ChannelDescription(_) => IEI_CHANNEL_DESCRIPTION,
            Self::ChannelDescriptionList { .. } => IEI_CHANNEL_DESCRIPTION_LIST,
            Self::TalkgroupIndex { .. } => IEI_TALKGROUP_INDEX,
            Self::GroupCallModifier { .. } => IEI_GROUP_CALL_MODIFIER,
            Self::IndividualIdFragment { .. } => IEI_INDIVIDUAL_ID_FRAGMENT,
            Self::EstablishmentCause { .. } => IEI_ESTABLISHMENT_CAUSE,
            Self::CellAvailability(_) => IEI_CELL_UTILISATION,
            Self::ServiceAreaId { .. } => IEI_SERVICE_AREA_ID,
            Self::CellHandover(_) => IEI_CELL_HANDOVER,
            Self::CellReselection(_) => IEI_CELL_RESELECTION,
            Self::CellReconnection(_) => IEI_CELL_RECONNECTION,
            Self::LocationAreaList { .. } => IEI_LOCATION_AREA_LIST,
            Self::MeasurementResults { .. } => IEI_MEASUREMENT_RESULTS,
            Self::RegionalNetworkInformation { .. } => IEI_REGIONAL_NETWORK_INFORMATION,
            Self::NeighborCellList(_) => IEI_NEIGHBOR_CELL_LIST,
            Self::CallTimeLimit(_) => IEI_CALL_TIME_LIMIT,
            Self::LocalTime(_) => IEI_LOCAL_TIME,
            Self::SitePosition(_) => IEI_SITE_POSITION,
            Self::OpaqueTail { octets } => octets.first().copied().unwrap_or(IEI_END),
            Self::Unknown { iei, .. } => *iei,
        }
    }

    fn from_value(iei: u8, value: &[u8]) -> Result<Self, L3Error> {
        let pair = || -> [u8; 2] { [value[0], value[1]] };
        Ok(match iei {
            IEI_RR_CAUSE => Self::RadioResourceCause { value: value[0] },
            IEI_TIMING_ALIGNMENT => Self::TimingAlignment(TimingAlignment::from_octet(value[0])),
            IEI_MOBILE_STATION_STATUS => Self::MobileStationStatus { status: value[0] },
            common if common_ie::is_common(common) => {
                Self::Common(CommonIe::from_value(common, value)?)
            }
            IEI_CELL_ACCESS => Self::CellAccess(CellAccessParameters::from_octets(
                Reader::new(value).array()?,
            )),
            IEI_CELL_BASIC => Self::CellBasic(CellBasicParameters::from_octets(
                Reader::new(value).array()?,
            )),
            IEI_CHANNEL_ASSIGNMENT => {
                Self::ChannelAssignment(ChannelAssignment::read(&mut Reader::new(value))?)
            }
            IEI_CHANNEL_DESCRIPTION => {
                Self::ChannelDescription(ChannelDescriptor::read(&mut Reader::new(value))?)
            }
            IEI_CHANNEL_DESCRIPTION_LIST => Self::ChannelDescriptionList {
                channels: channel_fields::read_list(value)?,
            },
            IEI_TALKGROUP_INDEX => Self::TalkgroupIndex { value: value[0] },
            IEI_GROUP_CALL_MODIFIER => Self::GroupCallModifier { modifier: value[0] },
            IEI_INDIVIDUAL_ID_FRAGMENT => Self::IndividualIdFragment {
                fragment: u16::from_be_bytes(pair()),
            },
            IEI_ESTABLISHMENT_CAUSE => Self::EstablishmentCause {
                cause: EstablishmentCause::from_wire(value[0]),
            },
            IEI_CELL_UTILISATION => Self::CellAvailability(
                crate::system_information_0::CellUtilization::from_octet(value[0]),
            ),
            IEI_SERVICE_AREA_ID => Self::ServiceAreaId { value: value[0] },
            IEI_CELL_HANDOVER => Self::CellHandover(CellHandoverParameters::from_octets(pair())),
            IEI_CELL_RESELECTION => {
                let [a, b] = pair();
                Self::CellReselection(CellReselectionParameters {
                    measurement_period: high_nibble(a),
                    spare_bits: low_nibble(a),
                    cinr_threshold_db: high_nibble(b) + CINR_OFFSET_DB,
                    cinr_hysteresis_db: low_nibble(b),
                })
            }
            IEI_CELL_RECONNECTION => {
                let [a, b] = pair();
                Self::CellReconnection(CellReconnectionParameters {
                    cinr_low_db: high_nibble(a) + CINR_OFFSET_DB,
                    spare_bits: low_nibble(a),
                    cinr_threshold_db: high_nibble(b) + CINR_OFFSET_DB,
                    cinr_hysteresis_db: low_nibble(b),
                })
            }
            IEI_CALL_TIME_LIMIT => {
                let [a, b] = pair();
                Self::CallTimeLimit(CallTimeLimit {
                    interconnect_timeout_s: CALL_TIME_LIMIT_UNIT_S * u16::from(a),
                    dispatch_timeout_s: CALL_TIME_LIMIT_UNIT_S * u16::from(b),
                })
            }
            IEI_LOCATION_AREA_LIST => {
                let (entries, remainder) = value.as_chunks::<LOCATION_AREA_OCTETS>();
                if !remainder.is_empty() {
                    return Err(L3Error::NotEncodable {
                        field: "location area list length",
                        value: value.len() as u32,
                    });
                }
                Self::LocationAreaList {
                    location_areas: entries.iter().copied().map(u16::from_be_bytes).collect(),
                }
            }
            IEI_MEASUREMENT_RESULTS => Self::MeasurementResults {
                cells: CellMeasurement::parse_list(value)?,
            },
            IEI_REGIONAL_NETWORK_INFORMATION => {
                let (entries, remainder) = value.as_chunks::<REGIONAL_NETWORK_OCTETS>();
                if !remainder.is_empty() {
                    return Err(L3Error::NotEncodable {
                        field: "regional network list length",
                        value: value.len() as u32,
                    });
                }
                Self::RegionalNetworkInformation {
                    network_codes: entries
                        .iter()
                        .map(|v| u32::from_be_bytes([0, v[0], v[1], v[2]]))
                        .collect(),
                }
            }
            IEI_NEIGHBOR_CELL_LIST => Self::NeighborCellList(NeighborCellList::from_value(value)?),
            IEI_LOCAL_TIME
                if value[2..]
                    .iter()
                    .all(|octet| high_nibble(*octet) <= 9 && low_nibble(*octet) <= 9) =>
            {
                Self::LocalTime(LocalTime::from_value(
                    value.try_into().expect("fixed length 4"),
                ))
            }
            IEI_SITE_POSITION if value.len() == SITE_POSITION_OCTETS => Self::SitePosition(
                SitePosition::from_value(value.try_into().expect("length checked")),
            ),
            iei => Self::Unknown {
                iei,
                value: value.to_vec(),
            },
        })
    }
}

impl OptionalIe {
    pub fn push_to(&self, out: &mut Vec<u8>) -> Result<(), L3Error> {
        out.push(self.iei());
        match self {
            Self::RadioResourceCause { value } => out.push(*value),
            Self::TimingAlignment(value) => out.push(value.octet()?),
            Self::MobileStationStatus { status } => out.push(*status),
            Self::Common(value) => out.extend(value.encode()?.into_iter().skip(1)),
            Self::CellAccess(value) => out.extend(value.octets()?),
            Self::CellBasic(value) => out.extend(value.octets()?),
            Self::ChannelAssignment(value) => out.extend(value.octets()?),
            Self::ChannelDescription(value) => out.extend(value.octets()?),
            Self::ChannelDescriptionList { channels } => {
                let value = channel_fields::encode_list(channels)?;
                encode::push_length_value(out, "channel description list", &value)?;
            }
            Self::TalkgroupIndex { value } => out.push(*value),
            Self::GroupCallModifier { modifier } => out.push(*modifier),
            Self::IndividualIdFragment { fragment } => out.extend(fragment.to_be_bytes()),
            Self::EstablishmentCause { cause } => {
                if EstablishmentCause::from_wire(cause.wire()) != *cause {
                    return Err(L3Error::NotEncodable {
                        field: "establishment cause variant",
                        value: u32::from(cause.wire()),
                    });
                }
                out.push(cause.wire());
            }
            Self::CellAvailability(value) => out.push(value.octet()?),
            Self::ServiceAreaId { value } => out.push(*value),
            Self::CellHandover(h) => out.extend_from_slice(&h.octets()?),
            Self::CellReselection(r) => out.extend_from_slice(&[
                encode::nibbles(
                    encode::fits(
                        "rsel_measurement_period",
                        u32::from(r.measurement_period),
                        NIBBLE_MAX,
                    )?,
                    encode::fits("rsel_spare_bits", u32::from(r.spare_bits), NIBBLE_MAX)?,
                ),
                encode::nibbles(
                    cinr_code("rsel_CINRo_threshold", r.cinr_threshold_db)?,
                    encode::fits(
                        "rsel_CINRo_hysteresis",
                        u32::from(r.cinr_hysteresis_db),
                        NIBBLE_MAX,
                    )?,
                ),
            ]),
            Self::CellReconnection(r) => out.extend_from_slice(&[
                encode::nibbles(
                    cinr_code("rcon_CINRo_low", r.cinr_low_db)?,
                    encode::fits("rcon_spare_bits", u32::from(r.spare_bits), NIBBLE_MAX)?,
                ),
                encode::nibbles(
                    cinr_code("rcon_CINRo_threshold", r.cinr_threshold_db)?,
                    encode::fits(
                        "rcon_CINRo_hysteresis",
                        u32::from(r.cinr_hysteresis_db),
                        NIBBLE_MAX,
                    )?,
                ),
            ]),
            Self::CallTimeLimit(l) => out.extend_from_slice(&[
                timeout_code("interconnect_timeout", l.interconnect_timeout_s)?,
                timeout_code("dispatch_timeout", l.dispatch_timeout_s)?,
            ]),
            Self::LocationAreaList { location_areas } => {
                let value: Vec<u8> = location_areas
                    .iter()
                    .flat_map(|v| v.to_be_bytes())
                    .collect();
                encode::push_length_value(out, "location area list", &value)?;
            }
            Self::MeasurementResults { cells } => {
                let value = CellMeasurement::encode_list(cells)?;
                encode::push_length_value(out, "measurement results", &value)?;
            }
            Self::RegionalNetworkInformation { network_codes } => {
                let mut value = Vec::new();
                for code in network_codes {
                    let bytes =
                        encode::fits("regional network code", *code, REGIONAL_NETWORK_CODE_MAX)?
                            .to_be_bytes();
                    value.extend_from_slice(&bytes[1..]);
                }
                encode::push_length_value(out, "regional network information", &value)?;
            }
            Self::NeighborCellList(n) => {
                encode::push_length_value(out, "Neighbor Cell List", &n.value()?)?;
            }
            Self::LocalTime(t) => out.extend_from_slice(&[
                encode::nibbles(
                    encode::fits("month", u32::from(t.month), NIBBLE_MAX)?,
                    encode::fits("weekday", u32::from(t.weekday), NIBBLE_MAX)?,
                ),
                t.day,
                encode::bcd_low_first("hour", t.hour)?,
                encode::bcd_low_first("minute", t.minute)?,
            ]),
            Self::SitePosition(p) => {
                let steps = |field, value| -> Result<[u8; 3], L3Error> {
                    let v = encode::fits(field, value, SITE_POSITION_STEPS_MAX)?.to_be_bytes();
                    Ok([v[1], v[2], v[3]])
                };
                let mut value = vec![p.octet1];
                value.extend_from_slice(&steps("latitude_steps", p.latitude_steps)?);
                value.extend_from_slice(&steps("longitude_steps", p.longitude_steps)?);
                encode::push_length_value(out, "site position", &value)?;
            }
            Self::OpaqueTail { octets } => {
                if !octets
                    .first()
                    .is_some_and(|iei| has_unresolved_length(*iei))
                {
                    return Err(L3Error::NotEncodable {
                        field: "opaque optional tail IEI",
                        value: u32::from(self.iei()),
                    });
                }
                out.extend(octets.iter().skip(1));
            }
            Self::Unknown { iei, value } => {
                if has_unresolved_length(*iei) {
                    return Err(L3Error::NotEncodable {
                        field: "unresolved optional IE length",
                        value: u32::from(*iei),
                    });
                }
                if let Some(length) = fixed_length(*iei) {
                    if value.len() != length {
                        return Err(L3Error::NotEncodable {
                            field: "fixed optional IE length",
                            value: value.len() as u32,
                        });
                    }
                    out.extend(value);
                } else {
                    encode::push_length_value(out, "optional IE", value)?;
                }
            }
        }
        Ok(())
    }
}

/// A CINR threshold nibble, the dB value less the 14 dB the field is offset by.
fn cinr_code(field: &'static str, db: u8) -> Result<u32, L3Error> {
    encode::less_offset(field, u32::from(db), u32::from(CINR_OFFSET_DB), NIBBLE_MAX)
}

/// A Call Time Limit octet, in units of 10 s.
fn timeout_code(field: &'static str, seconds: u16) -> Result<u8, L3Error> {
    Ok(encode::in_units(
        field,
        u32::from(seconds),
        u32::from(CALL_TIME_LIMIT_UNIT_S),
        OCTET_MAX,
    )? as u8)
}

/// IEI 0x00 remains unread. An unresolved-length IE retains the entire remainder as `OpaqueTail`.
pub fn read_optional_ies(r: &mut Reader<'_>) -> Result<Vec<OptionalIe>, L3Error> {
    let mut out = Vec::new();
    while let Some(iei) = r.peek().filter(|&iei| iei != IEI_END) {
        if has_unresolved_length(iei) {
            let remaining = r.rest().len();
            out.push(OptionalIe::OpaqueTail {
                octets: r.take(remaining)?.to_vec(),
            });
            break;
        }
        r.u8()?;
        let value = match fixed_length(iei) {
            Some(len) => r.take(len)?,
            None => r.length_value()?,
        };
        out.push(OptionalIe::from_value(iei, value)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_lists_decode_wire_order_and_signed_measurements_without_normalization() {
        let raw = [
            0x69, 4, 0x12, 0x34, 0xAB, 0xCD, 0x6A, 6, 0xF3, 0x14, 0x80, 0x01, 0x59, 0x7F, 0x6E, 6,
            0x12, 0x34, 0x56, 0xAB, 0xCD, 0xEF,
        ];
        let ies = read_optional_ies(&mut Reader::new(&raw)).unwrap();
        assert_eq!(
            ies,
            [
                OptionalIe::LocationAreaList {
                    location_areas: vec![0x1234, 0xABCD]
                },
                OptionalIe::MeasurementResults {
                    cells: vec![
                        CellMeasurement {
                            color_code: 15,
                            carrier: 788,
                            received_power_dbm: -128
                        },
                        CellMeasurement {
                            color_code: 0,
                            carrier: 345,
                            received_power_dbm: 127
                        },
                    ]
                },
                OptionalIe::RegionalNetworkInformation {
                    network_codes: vec![0x123456, 0xABCDEF]
                },
            ]
        );
        let mut encoded = Vec::new();
        for ie in &ies {
            assert!(!ie.has_undecoded_elements());
            ie.push_to(&mut encoded).unwrap();
        }
        assert_eq!(encoded, raw);
    }

    #[test]
    fn optional_list_lengths_reject_partial_records_and_enforce_one_octet_limits() {
        for (iei, width) in [
            (IEI_LOCATION_AREA_LIST, LOCATION_AREA_OCTETS),
            (IEI_MEASUREMENT_RESULTS, 3),
            (IEI_REGIONAL_NETWORK_INFORMATION, REGIONAL_NETWORK_OCTETS),
        ] {
            for len in 0..=u8::MAX {
                let mut raw = vec![iei, len];
                raw.resize(usize::from(len) + 2, 0xFF);
                let parsed = read_optional_ies(&mut Reader::new(&raw));
                if usize::from(len).is_multiple_of(width) {
                    let ie = parsed.unwrap().remove(0);
                    let mut encoded = Vec::new();
                    ie.push_to(&mut encoded).unwrap();
                    assert_eq!(encoded, raw);
                } else {
                    assert!(parsed.is_err(), "iei={iei:#X} length={len}");
                }
                raw.pop();
                assert!(read_optional_ies(&mut Reader::new(&raw)).is_err());
            }
        }
        for ie in [
            OptionalIe::LocationAreaList {
                location_areas: vec![0; 128],
            },
            OptionalIe::RegionalNetworkInformation {
                network_codes: vec![0; 86],
            },
            OptionalIe::RegionalNetworkInformation {
                network_codes: vec![0x0100_0000],
            },
            OptionalIe::MeasurementResults {
                cells: vec![
                    CellMeasurement {
                        color_code: 0,
                        carrier: 0,
                        received_power_dbm: 0
                    };
                    86
                ],
            },
            OptionalIe::MeasurementResults {
                cells: vec![CellMeasurement {
                    color_code: 16,
                    carrier: 0,
                    received_power_dbm: 0,
                }],
            },
            OptionalIe::MeasurementResults {
                cells: vec![CellMeasurement {
                    color_code: 0,
                    carrier: 4096,
                    received_power_dbm: 0,
                }],
            },
        ] {
            assert!(ie.push_to(&mut Vec::new()).is_err());
        }
    }

    #[test]
    fn reconnection_and_clock_values_reencode_every_received_octet() {
        for value in 0..=u8::MAX {
            for raw in [
                vec![IEI_CELL_RECONNECTION, value, 0x86],
                vec![IEI_LOCAL_TIME, 0xA1, 28, value, 0x05],
            ] {
                let parsed = read_optional_ies(&mut Reader::new(&raw)).unwrap();
                let mut encoded = Vec::new();
                for ie in parsed {
                    ie.push_to(&mut encoded).unwrap();
                }
                assert_eq!(encoded, raw);
            }
        }
    }

    #[test]
    fn fixed_and_single_octet_options_keep_their_framing_without_guessing_meanings() {
        let raw = [0x53, 7, 0x72, 0xFF, 0x66, 0x15, 0x9A, 0xB3, 0x6B, 2, 0, 0];
        let ies = read_optional_ies(&mut Reader::new(&raw)).unwrap();
        assert!(matches!(ies[0], OptionalIe::CellAvailability(_)));
        assert!(matches!(ies[1], OptionalIe::ServiceAreaId { value: 0xFF }));
        assert!(matches!(&ies[2], OptionalIe::Unknown { iei: 0x66, value } if value == &[0x15]));
        assert!(matches!(&ies[3], OptionalIe::Unknown { iei: 0x9A, value } if value.is_empty()));
        let mut encoded = Vec::new();
        for ie in &ies {
            ie.push_to(&mut encoded).unwrap();
        }
        assert_eq!(encoded, raw);
        assert!(ies[0].has_undecoded_elements());
        assert!(!ies[1].has_undecoded_elements());
        assert!(ies[2].has_undecoded_elements());
        assert!(OptionalIe::ServiceAreaId { value: 100 }.has_undecoded_elements());
        assert!(
            OptionalIe::Unknown {
                iei: 0x66,
                value: vec![]
            }
            .push_to(&mut Vec::new())
            .is_err()
        );
        for raw in [
            vec![0x6B, 1, 0],
            vec![0x6B, 3, 0, 0, 1],
            vec![0x6B, 4, 0, 0, 1, 2],
        ] {
            assert!(read_optional_ies(&mut Reader::new(&raw)).is_err());
        }
    }

    #[test]
    fn fixed_and_variable_ies_until_the_end_marker() {
        let o = [
            0x51, 0x02, 0x06, 0x86, 0x62, 0x23, 0x86, 0x6D, 0xA1, 0x1C, 0x31, 0x05, 0x00, 0xFF,
        ];
        let mut r = Reader::new(&o);
        let ies = read_optional_ies(&mut r).unwrap();
        assert_eq!(
            ies[0],
            OptionalIe::Unknown {
                iei: 0x51,
                value: vec![0x06, 0x86]
            }
        );
        assert_eq!(
            ies[1],
            OptionalIe::CellHandover(CellHandoverParameters {
                max_candidates: 2,
                report_interval: 72,
                cinr_threshold_db: 22,
                cinr_hysteresis_db: 6
            })
        );
        assert_eq!(
            ies[2],
            OptionalIe::LocalTime(LocalTime {
                month: 10,
                weekday: 1,
                day: 28,
                hour: 13,
                minute: 50
            })
        );
        assert_eq!(r.rest(), &[0x00, 0xFF]);
    }

    #[test]
    fn a_call_time_limit_that_is_not_a_multiple_of_ten_seconds_is_rejected() {
        let ie = OptionalIe::CallTimeLimit(CallTimeLimit {
            interconnect_timeout_s: 95,
            dispatch_timeout_s: 10,
        });
        assert_eq!(
            ie.push_to(&mut Vec::new()),
            Err(L3Error::NotEncodable {
                field: "interconnect_timeout",
                value: 95
            })
        );
    }

    #[test]
    fn truncated_fixed_ie_is_an_error() {
        let mut r = Reader::new(&[0x62, 0x23]);
        assert!(read_optional_ies(&mut r).is_err());
    }
}

#[cfg(test)]
mod cell_fields_tests;

#[cfg(test)]
mod framing_tests;

#[cfg(test)]
mod mobility_fields_tests;
