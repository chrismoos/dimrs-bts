//! System Information Type 1, RR $6 / $19 (STD-32 Table 4.5.2.1-56).
//!
//! | Field | Format |
//! |---|---|
//! | Location Area List (interconnect), 2 octets per LAI | MV |
//! | Location Area List (dispatch) | MV |
//! | Option (1+n), ASCII text when present | MV |
//! | Service Area ID | MF 1 |
//! | Cell Basic Parameters | MF 6 |
//! | Cell Access Parameters | MF 10 |
//! | optional IEs ([`crate::optional_ie`]) | |
//!
//! Cell Basic Parameters, octets 1–6: option octet. Bits 7–5 cell_Pti_max (20, 10, 5, 2, 1,
//! 0.5 W, option, option), bit 8 spare in STD-32, bits 4–1 DTX_period. MS_fail_window = 2 × high
//! nibble, MS_fail_threshold = 2 × low. serving_window = 4 × high nibble (low nibble
//! spare in STD-32). High nibble color code, low nibble carrier bits 11–8. Carrier bits 7–0.
//!
//! Cell Access Parameters, octets 1–10: MAX_TX = high + 1, FIXED_WAIT_TIME = 30 ms × low.
//! Spare high nibble, INITIAL_RTX_TIME = 30 ms × low. Spare. MAX_RTX_TIME = 30 ms × value.
//! PA_NSUB high nibble, bit 4 ACT, bit 3 ATT, bit 2 option, bit 1 RE. Barred access classes
//! (bit 10 is an undefined option rather than an access class). T3206 in hours. T3212 = 10 h × value.
//! T3130 = 4 s × (1 + high), T3132 = 4 s × (1 + low).

use serde::Serialize;

use crate::L3Error;
use crate::encode;
use crate::encode::{NIBBLE_MAX, OCTET_MAX};
use crate::header::{HEADER_OCTETS, Header, ProtocolDiscriminator};
use crate::ie::{Reader, carrier, high_nibble, low_nibble};
use crate::optional_ie::{OptionalIe, read_optional_ies};

/// cell_Pti_max per 3-bit code, milliwatts. Codes 6 and 7 are "option".
const CELL_PTI_MAX_MW: [Option<u32>; 8] = [
    Some(20_000),
    Some(10_000),
    Some(5_000),
    Some(2_000),
    Some(1_000),
    Some(500),
    None,
    None,
];

const PTI_SHIFT: u32 = 4;
const PTI_MASK: u8 = 0b111;
const BIT8: u8 = 0x80;
const MS_FAIL_UNIT: u8 = 2;
const SERVING_WINDOW_UNIT: u8 = 4;
const ACCESS_TIME_UNIT_MS: u16 = 30;
const T3212_UNIT_H: u16 = 10;
const T313X_UNIT_S: u8 = 4;
const ACT_BIT: u8 = 0b1000;
const ATT_BIT: u8 = 0b0100;
const OPTION_BIT: u8 = 0b0010;
const RE_BIT: u8 = 0b0001;
const LAI_OCTETS: usize = 2;
const ACCESS_CLASS_OPTION_INDEX: u8 = 10;
const ACCESS_CLASS_OPTION_MASK: u16 = 1 << ACCESS_CLASS_OPTION_INDEX;
const NIBBLE_BITS: u32 = 4;

/// STD-32 Table 4.5.3.6-29.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellBasicParameters {
    pub option_octet: u8,
    pub cell_pti_max: CellPtiMax,
    /// STD-32 Table 4.5.3.6-29 marks bit 8 of value octet 2 as spare.
    pub octet2_bit8: bool,
    pub dtx_period: u8,
    pub ms_fail_window: u8,
    pub ms_fail_threshold: u8,
    pub serving_window: u8,
    pub serving_window_low_nibble: u8,
    pub color_code: u8,
    pub pcch_carrier: u16,
}

impl CellBasicParameters {
    pub fn octets(&self) -> Result<[u8; CELL_BASIC_OCTETS], L3Error> {
        CellBasicParams {
            option_octet: self.option_octet,
            cell_pti_max: self.cell_pti_max,
            octet2_bit8: self.octet2_bit8,
            dtx_period: self.dtx_period,
            ms_fail_window: self.ms_fail_window,
            ms_fail_threshold: self.ms_fail_threshold,
            serving_window: self.serving_window,
            serving_window_low_nibble: self.serving_window_low_nibble,
            color_code: self.color_code,
            pcch_carrier: self.pcch_carrier,
        }
        .octets()
    }

    pub fn from_octets(c: [u8; CELL_BASIC_OCTETS]) -> Self {
        Self {
            option_octet: c[0],
            cell_pti_max: CellPtiMax::ALL[usize::from((c[1] >> PTI_SHIFT) & PTI_MASK)],
            octet2_bit8: c[1] & BIT8 != 0,
            dtx_period: low_nibble(c[1]),
            ms_fail_window: MS_FAIL_UNIT * high_nibble(c[2]),
            ms_fail_threshold: MS_FAIL_UNIT * low_nibble(c[2]),
            serving_window: SERVING_WINDOW_UNIT * high_nibble(c[3]),
            serving_window_low_nibble: low_nibble(c[3]),
            color_code: high_nibble(c[4]),
            pcch_carrier: carrier(c[4], c[5]),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellAccessParameters {
    pub max_tx: u8,
    pub fixed_wait_time_ms: u16,
    /// High nibble of octet 2, spare in STD-32.
    pub octet2_high_nibble: u8,
    pub initial_rtx_time_ms: u16,
    /// Octet 3, spare in STD-32.
    pub octet3: u8,
    pub max_rtx_time_ms: u16,
    pub pa_nsub: u8,
    pub act: bool,
    pub att: bool,
    pub option_bit: bool,
    pub re: bool,
    /// STD-32 Table 4.5.3.6-23 uses bit 10 for an undefined option, retained in this raw mask.
    pub barred_access_classes: u16,
    pub t3206_h: u8,
    pub t3212_h: u16,
    pub t3130_s: u8,
    pub t3132_s: u8,
}

impl CellAccessParameters {
    pub fn from_octets(c: [u8; CELL_ACCESS_OCTETS]) -> Self {
        Self {
            max_tx: high_nibble(c[0]) + 1,
            fixed_wait_time_ms: ACCESS_TIME_UNIT_MS * u16::from(low_nibble(c[0])),
            octet2_high_nibble: high_nibble(c[1]),
            initial_rtx_time_ms: ACCESS_TIME_UNIT_MS * u16::from(low_nibble(c[1])),
            octet3: c[2],
            max_rtx_time_ms: ACCESS_TIME_UNIT_MS * u16::from(c[3]),
            pa_nsub: high_nibble(c[4]),
            act: c[4] & ACT_BIT != 0,
            att: c[4] & ATT_BIT != 0,
            option_bit: c[4] & OPTION_BIT != 0,
            re: c[4] & RE_BIT != 0,
            barred_access_classes: u16::from_be_bytes([c[5], c[6]]),
            t3206_h: c[7],
            t3212_h: T3212_UNIT_H * u16::from(c[8]),
            t3130_s: T313X_UNIT_S * (1 + high_nibble(c[9])),
            t3132_s: T313X_UNIT_S * (1 + low_nibble(c[9])),
        }
    }

    pub fn octets(&self) -> Result<[u8; CELL_ACCESS_OCTETS], L3Error> {
        CellAccessParams {
            max_tx: self.max_tx,
            fixed_wait_time_ms: self.fixed_wait_time_ms,
            octet2_high_nibble: self.octet2_high_nibble,
            initial_rtx_time_ms: self.initial_rtx_time_ms,
            octet3: self.octet3,
            max_rtx_time_ms: self.max_rtx_time_ms,
            pa_nsub: self.pa_nsub,
            act: self.act,
            att: self.att,
            option_bit: self.option_bit,
            re: self.re,
            barred_access_classes: self.barred_access_classes,
            t3206_h: self.t3206_h,
            t3212_h: self.t3212_h,
            t3130_s: self.t3130_s,
            t3132_s: self.t3132_s,
        }
        .octets()
    }

    pub fn access_class_option_bit(&self) -> bool {
        self.barred_access_classes & ACCESS_CLASS_OPTION_MASK != 0
    }

    pub fn barred_classes(&self) -> impl Iterator<Item = u8> + '_ {
        (0..u16::BITS as u8).filter(|n| {
            *n != ACCESS_CLASS_OPTION_INDEX && (self.barred_access_classes >> n) & 1 == 1
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SystemInformation1 {
    pub location_areas_interconnect: Vec<u16>,
    pub location_areas_dispatch: Vec<u16>,
    /// Option (1+n) value.
    #[serde(serialize_with = "crate::hex::serialize")]
    pub option: Vec<u8>,
    pub service_area_id: u8,
    pub cell_basic: CellBasicParameters,
    pub cell_access: CellAccessParameters,
    pub optional_ies: Vec<OptionalIe>,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

fn lai_list(value: &[u8]) -> Result<Vec<u16>, L3Error> {
    if !value.len().is_multiple_of(LAI_OCTETS) {
        return Err(L3Error::NotEncodable {
            field: "location area list length",
            value: value.len() as u32,
        });
    }
    Ok(value
        .as_chunks::<LAI_OCTETS>()
        .0
        .iter()
        .map(|c| u16::from_be_bytes([c[0], c[1]]))
        .collect())
}

impl SystemInformation1 {
    /// Parses the whole message, header included. Trailing zero padding ends the optional
    /// part.
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(octets);
        r.take(HEADER_OCTETS)?;
        let location_areas_interconnect = lai_list(r.length_value()?)?;
        let location_areas_dispatch = lai_list(r.length_value()?)?;
        let option = r.length_value()?.to_vec();
        let service_area_id = r.u8()?;
        let cell_basic = CellBasicParameters::from_octets(r.array()?);
        let cell_access = CellAccessParameters::from_octets(r.array()?);
        let optional_ies = read_optional_ies(&mut r)?;
        Ok(Self {
            location_areas_interconnect,
            location_areas_dispatch,
            option,
            service_area_id,
            cell_basic,
            cell_access,
            optional_ies,
            trailing: r.rest().to_vec(),
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = self.params().encode()?;
        out.extend(&self.trailing);
        if Self::parse(&out)? != *self {
            return Err(L3Error::NotEncodable {
                field: "System Information 1 field consistency",
                value: out.len() as u32,
            });
        }
        Ok(out)
    }

    /// The parameters that produce this message.
    pub fn params(&self) -> SystemInformation1Params {
        let b = &self.cell_basic;
        let a = &self.cell_access;
        SystemInformation1Params {
            location_areas_interconnect: self.location_areas_interconnect.clone(),
            location_areas_dispatch: self.location_areas_dispatch.clone(),
            option: self.option.clone(),
            service_area_id: self.service_area_id,
            cell_basic: CellBasicParams {
                option_octet: b.option_octet,
                cell_pti_max: b.cell_pti_max,
                octet2_bit8: b.octet2_bit8,
                dtx_period: b.dtx_period,
                ms_fail_window: b.ms_fail_window,
                ms_fail_threshold: b.ms_fail_threshold,
                serving_window: b.serving_window,
                serving_window_low_nibble: b.serving_window_low_nibble,
                color_code: b.color_code,
                pcch_carrier: b.pcch_carrier,
            },
            cell_access: CellAccessParams {
                max_tx: a.max_tx,
                fixed_wait_time_ms: a.fixed_wait_time_ms,
                octet2_high_nibble: a.octet2_high_nibble,
                initial_rtx_time_ms: a.initial_rtx_time_ms,
                octet3: a.octet3,
                max_rtx_time_ms: a.max_rtx_time_ms,
                pa_nsub: a.pa_nsub,
                act: a.act,
                att: a.att,
                option_bit: a.option_bit,
                re: a.re,
                barred_access_classes: a.barred_access_classes,
                t3206_h: a.t3206_h,
                t3212_h: a.t3212_h,
                t3130_s: a.t3130_s,
                t3132_s: a.t3132_s,
            },
            optional_ies: self.optional_ies.clone(),
        }
    }

    /// The Option (1+n) value as text, when it is printable ASCII.
    pub fn option_text(&self) -> Option<&str> {
        std::str::from_utf8(&self.option)
            .ok()
            .filter(|s| s.bytes().all(|b| b.is_ascii_graphic()))
    }
}

/// cell_Pti_max, Cell Basic Parameters octet 2 bits 7–5: the highest transmit power a mobile may
/// use on this cell. Codes 6 and 7 are "option" in STD-32. Wire values are the discriminants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[repr(u8)]
pub enum CellPtiMax {
    Watts20 = 0,
    Watts10 = 1,
    Watts5 = 2,
    Watts2 = 3,
    Watts1 = 4,
    Milliwatts500 = 5,
    Option6 = 6,
    Option7 = 7,
}

impl CellPtiMax {
    /// Every code in wire order.
    pub const ALL: [Self; 8] = [
        Self::Watts20,
        Self::Watts10,
        Self::Watts5,
        Self::Watts2,
        Self::Watts1,
        Self::Milliwatts500,
        Self::Option6,
        Self::Option7,
    ];

    pub const fn wire(self) -> u8 {
        self as u8
    }

    /// The power in milliwatts, `None` for the "option" codes.
    pub fn milliwatts(self) -> Option<u32> {
        CELL_PTI_MAX_MW[self.wire() as usize]
    }

    /// The code of a 3-bit wire value.
    pub fn from_code(code: u8) -> Result<Self, L3Error> {
        Self::ALL
            .get(usize::from(code))
            .copied()
            .ok_or(L3Error::NotEncodable {
                field: "cell_Pti_max",
                value: u32::from(code),
            })
    }
}

/// STD-32 Table 4.5.3.6-29.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellBasicParams {
    /// Octet 1, "option" in STD-32. Networks send $D3 or $CA.
    pub option_octet: u8,
    pub cell_pti_max: CellPtiMax,
    /// Octet 2 bit 8, meaning unknown. Networks set it.
    pub octet2_bit8: bool,
    pub dtx_period: u8,
    /// Even, up to 30.
    pub ms_fail_window: u8,
    /// Even, up to 30.
    pub ms_fail_threshold: u8,
    /// A multiple of 4, up to 60.
    pub serving_window: u8,
    /// Octet 4 low nibble, meaning unknown. Networks send zero.
    pub serving_window_low_nibble: u8,
    pub color_code: u8,
    pub pcch_carrier: u16,
}

pub const CELL_BASIC_OCTETS: usize = 6;
pub const CELL_ACCESS_OCTETS: usize = 10;

impl CellBasicParams {
    /// The IE value octets, which [`CellBasicParameters`] reads back.
    pub fn octets(&self) -> Result<[u8; CELL_BASIC_OCTETS], L3Error> {
        let (carrier_high, carrier_low) =
            encode::carrier_halves("PCCH_carrier", self.pcch_carrier)?;
        Ok([
            self.option_octet,
            (if self.octet2_bit8 { BIT8 } else { 0 })
                | (self.cell_pti_max.wire() << PTI_SHIFT)
                | encode::fits("DTX_period", u32::from(self.dtx_period), NIBBLE_MAX)? as u8,
            encode::nibbles(
                in_steps("MS_fail_window", self.ms_fail_window, MS_FAIL_UNIT)?,
                in_steps("MS_fail_threshold", self.ms_fail_threshold, MS_FAIL_UNIT)?,
            ),
            encode::nibbles(
                in_steps("serving_window", self.serving_window, SERVING_WINDOW_UNIT)?,
                encode::fits(
                    "serving_window low nibble",
                    u32::from(self.serving_window_low_nibble),
                    NIBBLE_MAX,
                )?,
            ),
            encode::nibbles(
                encode::fits("color_code", u32::from(self.color_code), NIBBLE_MAX)?,
                carrier_high,
            ),
            carrier_low,
        ])
    }
}

/// Cell Access Parameters as a cell is configured with them (STD-32 Table 4.5.3.6-9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellAccessParams {
    /// Access attempts per access, 1 to 16.
    pub max_tx: u8,
    /// A multiple of 30 ms, up to 450 ms.
    pub fixed_wait_time_ms: u16,
    /// Octet 2 high nibble, spare in STD-32.
    pub octet2_high_nibble: u8,
    /// A multiple of 30 ms, up to 450 ms.
    pub initial_rtx_time_ms: u16,
    /// Octet 3, spare in STD-32.
    pub octet3: u8,
    /// A multiple of 30 ms, up to 7650 ms.
    pub max_rtx_time_ms: u16,
    pub pa_nsub: u8,
    pub act: bool,
    pub att: bool,
    /// Octet 5 bit 2, "option" in STD-32.
    pub option_bit: bool,
    pub re: bool,
    /// STD-32 Table 4.5.3.6-23 uses bit 10 for an undefined option, retained in this raw mask.
    pub barred_access_classes: u16,
    pub t3206_h: u8,
    /// A multiple of 10 h, up to 2550 h.
    pub t3212_h: u16,
    /// A multiple of 4 s, 4 to 64 s.
    pub t3130_s: u8,
    /// A multiple of 4 s, 4 to 64 s.
    pub t3132_s: u8,
}

impl CellAccessParams {
    /// The IE value octets, which [`CellAccessParameters`] reads back.
    pub fn octets(&self) -> Result<[u8; CELL_ACCESS_OCTETS], L3Error> {
        let barred = self.barred_access_classes.to_be_bytes();
        let access_time = |field, ms: u16, max| {
            encode::in_units(field, u32::from(ms), u32::from(ACCESS_TIME_UNIT_MS), max)
        };
        Ok([
            encode::nibbles(
                encode::less_offset("MAX_TX", u32::from(self.max_tx), 1, NIBBLE_MAX)?,
                access_time("FIXED_WAIT_TIME", self.fixed_wait_time_ms, NIBBLE_MAX)?,
            ),
            encode::nibbles(
                encode::fits(
                    "Cell Access octet 2 high nibble",
                    u32::from(self.octet2_high_nibble),
                    NIBBLE_MAX,
                )?,
                access_time("INITIAL_RTX_TIME", self.initial_rtx_time_ms, NIBBLE_MAX)?,
            ),
            self.octet3,
            access_time("MAX_RTX_TIME", self.max_rtx_time_ms, OCTET_MAX)? as u8,
            (encode::fits("PA_NSUB", u32::from(self.pa_nsub), NIBBLE_MAX)? as u8) << NIBBLE_BITS
                | if self.act { ACT_BIT } else { 0 }
                | if self.att { ATT_BIT } else { 0 }
                | if self.option_bit { OPTION_BIT } else { 0 }
                | if self.re { RE_BIT } else { 0 },
            barred[0],
            barred[1],
            self.t3206_h,
            encode::in_units(
                "T3212",
                u32::from(self.t3212_h),
                u32::from(T3212_UNIT_H),
                OCTET_MAX,
            )? as u8,
            encode::nibbles(
                t313x_code("T3130", self.t3130_s)?,
                t313x_code("T3132", self.t3132_s)?,
            ),
        ])
    }
}

/// Parameters of the System Information Type 1 a cell broadcasts.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemInformation1Params {
    pub location_areas_interconnect: Vec<u16>,
    pub location_areas_dispatch: Vec<u16>,
    /// Option (1+n) value. ASCII text on some networks and empty on others.
    pub option: Vec<u8>,
    pub service_area_id: u8,
    pub cell_basic: CellBasicParams,
    pub cell_access: CellAccessParams,
    pub optional_ies: Vec<OptionalIe>,
}

impl SystemInformation1Params {
    /// The message octets, header first. The optional part ends at the end of the message, which
    /// on air is the trailing zero padding the BCCH adds.
    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = Vec::new();
        out.extend_from_slice(
            &Header::downlink(
                ProtocolDiscriminator::RadioResource,
                crate::broadcast::RR_SYSTEM_INFORMATION_1,
            )
            .octets(),
        );
        push_lai_list(
            &mut out,
            "Location Area List (interconnect)",
            &self.location_areas_interconnect,
        )?;
        push_lai_list(
            &mut out,
            "Location Area List (dispatch)",
            &self.location_areas_dispatch,
        )?;
        encode::push_length_value(&mut out, "Option (1+n)", &self.option)?;
        out.push(self.service_area_id);
        out.extend_from_slice(&self.cell_basic.octets()?);
        out.extend_from_slice(&self.cell_access.octets()?);
        for (index, ie) in self.optional_ies.iter().enumerate() {
            if matches!(ie, OptionalIe::OpaqueTail { .. }) && index + 1 != self.optional_ies.len() {
                return Err(L3Error::NotEncodable {
                    field: "opaque optional tail position",
                    value: u32::try_from(index).unwrap_or(u32::MAX),
                });
            }
            ie.push_to(&mut out)?;
        }
        Ok(out)
    }
}

/// `value / unit` as a nibble, for the fields STD-32 codes as a multiple of 2, 4 or 24.
fn in_steps(field: &'static str, value: u8, unit: u8) -> Result<u32, L3Error> {
    encode::in_units(field, u32::from(value), u32::from(unit), NIBBLE_MAX)
}

/// T3130 and T3132 are coded as 4 s × (1 + nibble), so 0 s has no code.
fn t313x_code(field: &'static str, seconds: u8) -> Result<u32, L3Error> {
    let value = u32::from(seconds);
    let steps = value / u32::from(T313X_UNIT_S);
    if value % u32::from(T313X_UNIT_S) != 0 || steps == 0 || steps - 1 > NIBBLE_MAX {
        return Err(L3Error::NotEncodable { field, value });
    }
    Ok(steps - 1)
}

fn push_lai_list(out: &mut Vec<u8>, field: &'static str, lais: &[u16]) -> Result<(), L3Error> {
    let octets: Vec<u8> = lais.iter().flat_map(|lai| lai.to_be_bytes()).collect();
    encode::push_length_value(out, field, &octets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optional_ie::{LocalTime, NeighborCell, NeighborCellList};

    fn configured_cell() -> SystemInformation1Params {
        SystemInformation1Params {
            location_areas_interconnect: vec![50],
            location_areas_dispatch: vec![63],
            option: Vec::new(),
            service_area_id: 1,
            cell_basic: CellBasicParams {
                option_octet: 0xD3,
                cell_pti_max: CellPtiMax::Watts5,
                octet2_bit8: true,
                dtx_period: 4,
                ms_fail_window: 12,
                ms_fail_threshold: 0,
                serving_window: 28,
                serving_window_low_nibble: 0,
                color_code: 4,
                pcch_carrier: 345,
            },
            cell_access: CellAccessParams {
                max_tx: 8,
                fixed_wait_time_ms: 390,
                octet2_high_nibble: 1,
                initial_rtx_time_ms: 60,
                octet3: 0x09,
                max_rtx_time_ms: 1920,
                pa_nsub: 9,
                act: true,
                att: true,
                option_bit: false,
                re: false,
                barred_access_classes: 0,
                t3206_h: 1,
                t3212_h: 10,
                t3130_s: 20,
                t3132_s: 12,
            },
            optional_ies: vec![
                OptionalIe::NeighborCellList(NeighborCellList {
                    foreground_max: 3,
                    foreground_window: 7,
                    foreground_fail_threshold: 4,
                    foreground_cinr_threshold_db: 16,
                    cells: vec![NeighborCell {
                        classes: 0xAA,
                        color_code: 14,
                        carrier: 701,
                    }],
                }),
                OptionalIe::LocalTime(LocalTime {
                    month: 10,
                    weekday: 1,
                    day: 28,
                    hour: 13,
                    minute: 50,
                }),
            ],
        }
    }

    #[test]
    fn si1_rejects_partial_lais_and_preserves_unknown_options_and_post_terminator_bytes() {
        assert!(lai_list(&[0x12]).is_err());
        assert_eq!(lai_list(&[0x12, 0x34]).unwrap(), [0x1234]);
        let mut raw = configured_cell().encode().unwrap();
        raw.extend([0x66, 0x15, 0x9A, 0, 0xFF, 0]);
        let parsed = SystemInformation1::parse(&raw).unwrap();
        assert_eq!(parsed.trailing, [0, 0xFF, 0]);
        assert_eq!(parsed.encode().unwrap(), raw);
    }

    #[test]
    fn cell_basic_parameters_reencode_all_option_bits_and_scaled_fields() {
        let baseline = [0xD3, 0xD9, 0x87, 0x8F, 0x43, 0x14];
        for position in 0..baseline.len() {
            for value in 0..=u8::MAX {
                let mut raw = baseline;
                raw[position] = value;
                assert_eq!(CellBasicParameters::from_octets(raw).octets().unwrap(), raw);
            }
        }
        let mut parsed = CellBasicParameters::from_octets(baseline);
        parsed.pcch_carrier = 4096;
        assert!(parsed.octets().is_err());
        parsed.pcch_carrier = 788;
        parsed.serving_window = 31;
        assert!(parsed.octets().is_err());
    }

    #[test]
    fn a_configured_cell_decodes_to_the_parameters_it_was_given() {
        let params = configured_cell();
        let decoded = SystemInformation1::parse(&params.encode().unwrap()).unwrap();
        assert_eq!(decoded.params(), params);
        assert_eq!(decoded.cell_basic.cell_pti_max.milliwatts(), Some(5_000));
        assert_eq!(decoded.cell_access.barred_classes().count(), 0);
    }

    #[test]
    fn cell_basic_and_access_parameters_encode_to_the_expected_octets() {
        let params = configured_cell();
        assert_eq!(
            params.cell_basic.octets().unwrap(),
            [0xD3, 0xA4, 0x60, 0x70, 0x41, 0x59]
        );
        assert_eq!(
            params.cell_access.octets().unwrap(),
            [0x7D, 0x12, 0x09, 0x40, 0x9C, 0x00, 0x00, 0x01, 0x01, 0x42]
        );
    }

    #[test]
    fn timers_and_windows_off_their_step_are_rejected() {
        let mut access = configured_cell().cell_access;
        access.t3130_s = 21;
        assert_eq!(
            access.octets(),
            Err(L3Error::NotEncodable {
                field: "T3130",
                value: 21
            })
        );
        access.t3130_s = 0;
        assert!(access.octets().is_err());
        let mut basic = configured_cell().cell_basic;
        basic.serving_window = 30;
        assert_eq!(
            basic.octets(),
            Err(L3Error::NotEncodable {
                field: "serving_window",
                value: 30
            })
        );
        basic.serving_window = 28;
        basic.pcch_carrier = 4096;
        assert!(basic.octets().is_err());
    }

    #[test]
    fn every_cell_pti_max_code_round_trips() {
        for code in CellPtiMax::ALL {
            let mut params = configured_cell();
            params.cell_basic.cell_pti_max = code;
            let decoded = SystemInformation1::parse(&params.encode().unwrap()).unwrap();
            assert_eq!(decoded.cell_basic.cell_pti_max, code);
            assert_eq!(CellPtiMax::from_code(code.wire()), Ok(code));
        }
        assert!(CellPtiMax::from_code(8).is_err());
    }
}
