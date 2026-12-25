//! STD-32 Tables 4.5.2.1-2, -22–24, -27 and -28 define access, handover and measurement bodies.
//! Table 4.5.2.1-57 defines System Information Type 5 on the dedicated control channel.
//! Table 4.5.3.6-45 defines three-octet measurement entries with signed power in dBm.

use serde::Serialize;

use crate::optional_ie::{CellHandoverParameters, NeighborCellList};

use crate::{L3Error, encode, header::ProtocolDiscriminator, ie::Reader};

pub const MEASUREMENT_REQUEST: u8 = 0x14;
pub const MEASUREMENT_REPORT: u8 = 0x15;
pub const SYSTEM_INFORMATION_5: u8 = 0x1D;
pub const HANDOVER_FAILURE: u8 = 0x28;
pub const ASSIGNMENT_ACCESS: u8 = 0x29;
pub const HANDOVER_ACCESS: u8 = 0x2A;
pub const HANDOVER_COMMAND: u8 = 0x2B;
const MEASUREMENT_OCTETS: usize = 3;
const MAX_RESULTS_OCTETS: usize = 255;
const REFERENCE_MAX: u32 = 0x00FF_FFFF;
const TI_MAX: u32 = 0x0F;
const TI_SHIFT: u32 = 4;
const COLOR_CODE_MAX: u32 = 0x0F;
const COLOR_CODE_SHIFT: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellMeasurement {
    pub color_code: u8,
    pub carrier: u16,
    pub received_power_dbm: i8,
}

impl CellMeasurement {
    pub(crate) fn parse_list(results: &[u8]) -> Result<Vec<Self>, L3Error> {
        if !results.len().is_multiple_of(MEASUREMENT_OCTETS) {
            return Err(L3Error::NotEncodable {
                field: "measurement results length",
                value: results.len() as u32,
            });
        }
        let cells = results
            .as_chunks::<MEASUREMENT_OCTETS>()
            .0
            .iter()
            .map(|value| CellMeasurement {
                color_code: value[0] >> COLOR_CODE_SHIFT,
                carrier: crate::ie::carrier(value[0], value[1]),
                received_power_dbm: i8::from_be_bytes([value[2]]),
            })
            .collect();
        Ok(cells)
    }

    pub(crate) fn encode_list(cells: &[Self]) -> Result<Vec<u8>, L3Error> {
        if cells.len() > MAX_RESULTS_OCTETS / MEASUREMENT_OCTETS {
            return Err(L3Error::NotEncodable {
                field: "measurement result count",
                value: cells.len() as u32,
            });
        }
        let mut results = Vec::with_capacity(cells.len() * MEASUREMENT_OCTETS);
        for cell in cells {
            encode::fits(
                "measurement color code",
                u32::from(cell.color_code),
                COLOR_CODE_MAX,
            )?;
            let (high, low) = encode::carrier_halves("measurement carrier", cell.carrier)?;
            results.extend([
                (cell.color_code << COLOR_CODE_SHIFT) | high as u8,
                low,
                cell.received_power_dbm.to_be_bytes()[0],
            ]);
        }
        Ok(results)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum RadioResourceMessage {
    SystemInformation5 {
        handover: CellHandoverParameters,
        neighbors: NeighborCellList,
        trailing: Vec<u8>,
    },
    MeasurementRequest {
        trailing: Vec<u8>,
    },
    MeasurementReport {
        cells: Vec<CellMeasurement>,
        trailing: Vec<u8>,
    },
    AssignmentAccess {
        random_reference: u32,
        trailing: Vec<u8>,
    },
    HandoverAccess {
        random_reference: u32,
        trailing: Vec<u8>,
    },
    HandoverCommand {
        channel_descriptor: crate::ie::ChannelDescriptor,
        random_reference: u32,
        cell_basic: crate::system_information_1::CellBasicParameters,
        trailing: Vec<u8>,
    },
    HandoverFailure {
        cause: u8,
        trailing: Vec<u8>,
    },
}

impl RadioResourceMessage {
    /// `body` excludes the header and `message_type` excludes N(S) (STD-32 §4.5.3.5).
    pub fn parse(message_type: u8, body: &[u8]) -> Result<Option<Self>, L3Error> {
        let mut reader = Reader::new(body);
        let message = match message_type {
            SYSTEM_INFORMATION_5 => Self::SystemInformation5 {
                handover: CellHandoverParameters::from_octets(reader.array()?),
                neighbors: NeighborCellList::from_value(reader.length_value()?)?,
                trailing: reader.rest().to_vec(),
            },
            MEASUREMENT_REQUEST => Self::MeasurementRequest {
                trailing: body.to_vec(),
            },
            MEASUREMENT_REPORT => {
                let results = reader.length_value()?;
                let cells = CellMeasurement::parse_list(results)?;
                Self::MeasurementReport {
                    cells,
                    trailing: reader.rest().to_vec(),
                }
            }
            ASSIGNMENT_ACCESS => Self::AssignmentAccess {
                random_reference: reader.u24()?,
                trailing: reader.rest().to_vec(),
            },
            HANDOVER_ACCESS => Self::HandoverAccess {
                random_reference: reader.u24()?,
                trailing: reader.rest().to_vec(),
            },
            HANDOVER_COMMAND => Self::HandoverCommand {
                channel_descriptor: crate::ie::ChannelDescriptor::read(&mut reader)?,
                random_reference: reader.u24()?,
                cell_basic: crate::system_information_1::CellBasicParameters::from_octets(
                    reader.array()?,
                ),
                trailing: reader.rest().to_vec(),
            },
            HANDOVER_FAILURE => Self::HandoverFailure {
                cause: reader.u8()?,
                trailing: reader.rest().to_vec(),
            },
            _ => return Ok(None),
        };
        Ok(Some(message))
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::SystemInformation5 { .. } => "System Information Type 5",
            Self::MeasurementRequest { .. } => "Measurement Request",
            Self::MeasurementReport { .. } => "Measurement Report",
            Self::AssignmentAccess { .. } => "Assignment Access",
            Self::HandoverAccess { .. } => "Handover Access",
            Self::HandoverFailure { .. } => "Handover Failure",
            Self::HandoverCommand { .. } => "Handover Command",
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        // STD-32 Tables 4.5.3.6-29/-52 leave target-cell options and RR cause numbers undefined.
        matches!(
            self,
            Self::HandoverCommand { .. } | Self::HandoverFailure { .. }
        ) || matches!(self, Self::SystemInformation5 { handover, neighbors, .. } if handover.has_undecoded_elements() || neighbors.has_undecoded_elements())
            || self.optional_fields().has_undecoded_elements()
    }

    pub fn optional_fields(&self) -> crate::optional_ie::RrOptionalFields {
        crate::optional_ie::RrOptionalFields::from_octets(self.trailing())
    }

    fn trailing(&self) -> &[u8] {
        match self {
            Self::SystemInformation5 { trailing, .. }
            | Self::MeasurementRequest { trailing }
            | Self::MeasurementReport { trailing, .. }
            | Self::AssignmentAccess { trailing, .. }
            | Self::HandoverAccess { trailing, .. }
            | Self::HandoverFailure { trailing, .. }
            | Self::HandoverCommand { trailing, .. } => trailing,
        }
    }

    pub fn encode(&self, ti: u8) -> Result<Vec<u8>, L3Error> {
        encode::fits("RR transaction identifier", u32::from(ti), TI_MAX)?;
        let kind = match self {
            Self::SystemInformation5 { .. } => SYSTEM_INFORMATION_5,
            Self::MeasurementRequest { .. } => MEASUREMENT_REQUEST,
            Self::MeasurementReport { .. } => MEASUREMENT_REPORT,
            Self::AssignmentAccess { .. } => ASSIGNMENT_ACCESS,
            Self::HandoverAccess { .. } => HANDOVER_ACCESS,
            Self::HandoverFailure { .. } => HANDOVER_FAILURE,
            Self::HandoverCommand { .. } => HANDOVER_COMMAND,
        };
        let mut out = vec![
            (ti << TI_SHIFT) | ProtocolDiscriminator::RadioResource.wire(),
            kind,
        ];
        match self {
            Self::SystemInformation5 {
                handover,
                neighbors,
                ..
            } => {
                out.extend(handover.octets()?);
                encode::push_length_value(&mut out, "Neighbor Cell List", &neighbors.value()?)?;
            }
            Self::MeasurementRequest { .. } => {}
            Self::MeasurementReport { cells, .. } => {
                let results = CellMeasurement::encode_list(cells)?;
                encode::push_length_value(&mut out, "measurement results", &results)?;
            }
            Self::AssignmentAccess {
                random_reference, ..
            }
            | Self::HandoverAccess {
                random_reference, ..
            } => {
                let reference = encode::fits("random reference", *random_reference, REFERENCE_MAX)?
                    .to_be_bytes();
                out.extend(&reference[1..]);
            }
            Self::HandoverCommand {
                channel_descriptor,
                random_reference,
                cell_basic,
                ..
            } => {
                out.extend(channel_descriptor.octets()?);
                let reference = encode::fits("random reference", *random_reference, REFERENCE_MAX)?
                    .to_be_bytes();
                out.extend(&reference[1..]);
                out.extend(cell_basic.octets()?);
            }
            Self::HandoverFailure { cause, .. } => out.push(*cause),
        }
        out.extend(self.trailing());
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rr_messages_decode_known_optional_tails_without_changing_the_encoded_body() {
        for prefix in [
            vec![6, 0x14],
            vec![6, 0x15, 0],
            vec![6, 0x1D, 0x23, 0x86, 2, 0, 0],
            vec![6, 0x29, 0x12, 0x34, 0x56],
            vec![6, 0x2A, 0x12, 0x34, 0x56],
        ] {
            for (tail, partial) in [
                (vec![0x72, 9, 0x74, 0xA1, 0x75, 1], false),
                (vec![0x71, 0], true),
                (vec![0x74], true),
                (vec![0x70, 0, 0x72, 9], true),
                (vec![0], true),
            ] {
                let mut raw = prefix.clone();
                raw.extend(&tail);
                let parsed = crate::DcchL3Message::parse(&raw).unwrap();
                let crate::DcchL3Body::RadioResource(resource) = parsed.body else {
                    panic!("RR")
                };
                let options = resource.optional_fields();
                assert_eq!(options.octets().unwrap(), tail);
                assert_eq!(resource.has_undecoded_elements(), partial);
                assert_eq!(resource.encode(parsed.ti).unwrap(), raw);
            }
        }
    }

    #[test]
    fn system_information_five_uses_mandatory_handover_and_neighbor_fields_without_ieis() {
        let raw = [
            0xA6, 0x1D, 0x23, 0x86, 8, 0x37, 0x42, 0xAA, 0xE2, 0xBD, 0, 0x03, 0x14,
        ];
        let parsed = crate::DcchL3Message::parse(&raw).unwrap();
        let crate::DcchL3Body::RadioResource(message) = parsed.body else {
            panic!("SI5")
        };
        assert_eq!(message.name(), "System Information Type 5");
        assert!(message.has_undecoded_elements());
        assert_eq!(message.encode(parsed.ti).unwrap(), raw);
        let RadioResourceMessage::SystemInformation5 {
            handover,
            neighbors,
            trailing,
        } = message
        else {
            panic!("SI5")
        };
        assert!(trailing.is_empty());
        assert_eq!(handover.max_candidates, 2);
        assert_eq!(handover.report_interval, 72);
        assert_eq!(handover.cinr_threshold_db, 22);
        assert_eq!(handover.cinr_hysteresis_db, 6);
        assert_eq!(
            (neighbors.foreground_max, neighbors.foreground_window),
            (3, 7)
        );
        assert_eq!(
            (
                neighbors.foreground_fail_threshold,
                neighbors.foreground_cinr_threshold_db
            ),
            (4, 16)
        );
        assert_eq!(
            neighbors.cells,
            [
                crate::optional_ie::NeighborCell {
                    classes: 0xAA,
                    color_code: 14,
                    carrier: 701
                },
                crate::optional_ie::NeighborCell {
                    classes: 0,
                    color_code: 0,
                    carrier: 788
                },
            ]
        );
        for length in 0..raw.len() {
            assert!(crate::DcchL3Message::parse(&raw[..length]).is_err() || length == 0);
        }
        for mt in [0x5D, 0x9D, 0xDD] {
            assert!(
                RadioResourceMessage::parse(mt, &raw[2..])
                    .unwrap()
                    .is_none()
            );
        }
        let mut extended = raw.to_vec();
        extended.extend([0, 0xA5]);
        let parsed = crate::DcchL3Message::parse(&extended).unwrap();
        let crate::DcchL3Body::RadioResource(message) = parsed.body else {
            panic!("SI5")
        };
        assert!(message.has_undecoded_elements());
        assert_eq!(message.encode(parsed.ti).unwrap(), extended);
    }

    #[test]
    fn system_information_five_checks_every_neighbor_list_length_and_encoder_bound() {
        for length in 0..=u8::MAX {
            let mut body = vec![0xFF, 0xFF, length];
            body.resize(usize::from(length) + 3, 0xFF);
            let parsed = RadioResourceMessage::parse(SYSTEM_INFORMATION_5, &body);
            if length >= 2 && (length - 2).is_multiple_of(3) {
                let message = parsed.unwrap().unwrap();
                assert_eq!(message.encode(0).unwrap()[2..], body);
                let RadioResourceMessage::SystemInformation5 {
                    handover,
                    mut neighbors,
                    trailing,
                } = message
                else {
                    panic!("SI5")
                };
                if length == 254 {
                    neighbors.cells.push(crate::optional_ie::NeighborCell {
                        classes: 0,
                        color_code: 0,
                        carrier: 0,
                    });
                    assert!(
                        RadioResourceMessage::SystemInformation5 {
                            handover,
                            neighbors,
                            trailing
                        }
                        .encode(0)
                        .is_err()
                    );
                }
            } else {
                assert!(parsed.is_err(), "length={length}");
            }
        }
        let message = RadioResourceMessage::SystemInformation5 {
            handover: CellHandoverParameters {
                max_candidates: 1,
                report_interval: 25,
                cinr_threshold_db: 14,
                cinr_hysteresis_db: 0,
            },
            neighbors: NeighborCellList {
                foreground_max: 0,
                foreground_window: 0,
                foreground_fail_threshold: 0,
                foreground_cinr_threshold_db: 14,
                cells: vec![],
            },
            trailing: vec![],
        };
        assert!(message.encode(0).is_err());
    }

    #[test]
    fn handover_command_preserves_target_cell_options_and_independent_pcch_carrier() {
        let body = [
            0x81, 0x59, 0x31, 0x12, 0x34, 0x56, 0xD3, 0xD9, 0x87, 0x8F, 0x43, 0x14,
        ];
        let parsed = RadioResourceMessage::parse(HANDOVER_COMMAND, &body)
            .unwrap()
            .unwrap();
        let RadioResourceMessage::HandoverCommand {
            channel_descriptor,
            random_reference,
            cell_basic,
            ..
        } = &parsed
        else {
            panic!("command");
        };
        assert_eq!(channel_descriptor.carrier, 345);
        assert_eq!(*random_reference, 0x123456);
        assert_eq!(cell_basic.pcch_carrier, 788);
        assert_eq!(cell_basic.color_code, 4);
        assert_eq!(cell_basic.option_octet, 0xD3);
        assert_eq!(cell_basic.serving_window_low_nibble, 15);
        assert_eq!(cell_basic.ms_fail_window, 16);
        assert_eq!(cell_basic.ms_fail_threshold, 14);
        assert_eq!(cell_basic.serving_window, 32);
        assert!(parsed.has_undecoded_elements());
        for ti in 0..=TI_MAX as u8 {
            assert_eq!(parsed.encode(ti).unwrap()[2..], body);
        }
        for length in 0..body.len() {
            assert!(RadioResourceMessage::parse(HANDOVER_COMMAND, &body[..length]).is_err());
        }
        let mut extended = body.to_vec();
        extended.extend([0xAA, 0xBB]);
        let parsed = RadioResourceMessage::parse(HANDOVER_COMMAND, &extended)
            .unwrap()
            .unwrap();
        assert_eq!(parsed.encode(0).unwrap()[2..], extended);
        let RadioResourceMessage::HandoverCommand {
            mut channel_descriptor,
            random_reference,
            mut cell_basic,
            trailing,
        } = parsed
        else {
            panic!("command");
        };
        channel_descriptor.channel = None;
        assert!(
            RadioResourceMessage::HandoverCommand {
                channel_descriptor,
                random_reference,
                cell_basic,
                trailing: trailing.clone()
            }
            .encode(0)
            .is_err()
        );
        channel_descriptor = crate::ie::ChannelDescriptor::read(&mut Reader::new(&body)).unwrap();
        cell_basic.ms_fail_window = 15;
        assert!(
            RadioResourceMessage::HandoverCommand {
                channel_descriptor,
                random_reference,
                cell_basic,
                trailing
            }
            .encode(0)
            .is_err()
        );
    }

    #[test]
    fn measurement_reports_preserve_order_signed_power_and_twelve_bit_carriers() {
        let body = [9, 0x43, 0x14, 0xA0, 0xFF, 0xFF, 0x80, 0, 0, 0x7F];
        let parsed = RadioResourceMessage::parse(MEASUREMENT_REPORT, &body)
            .unwrap()
            .unwrap();
        let RadioResourceMessage::MeasurementReport { cells, .. } = &parsed else {
            panic!("report");
        };
        assert_eq!(
            cells,
            &[
                CellMeasurement {
                    color_code: 4,
                    carrier: 788,
                    received_power_dbm: -96
                },
                CellMeasurement {
                    color_code: 15,
                    carrier: 4095,
                    received_power_dbm: -128
                },
                CellMeasurement {
                    color_code: 0,
                    carrier: 0,
                    received_power_dbm: 127
                },
            ]
        );
        assert!(!parsed.has_undecoded_elements());
        for ti in 0..=TI_MAX as u8 {
            let encoded = parsed.encode(ti).unwrap();
            assert_eq!(encoded[0], (ti << TI_SHIFT) | 6);
            assert_eq!(encoded[2..], body);
        }
        for length in 0..body.len() {
            assert!(RadioResourceMessage::parse(MEASUREMENT_REPORT, &body[..length]).is_err());
        }
        for body in [&[1, 0][..], &[2, 0, 0][..]] {
            assert!(RadioResourceMessage::parse(MEASUREMENT_REPORT, body).is_err());
        }
        let empty = RadioResourceMessage::parse(MEASUREMENT_REPORT, &[0])
            .unwrap()
            .unwrap();
        assert_eq!(empty.encode(0).unwrap(), [6, MEASUREMENT_REPORT, 0]);
    }

    #[test]
    fn fixed_bodies_and_unknown_trailing_fields_round_trip_without_aliasing_reserved_types() {
        for (kind, body) in [
            (MEASUREMENT_REQUEST, vec![]),
            (ASSIGNMENT_ACCESS, vec![0x12, 0x34, 0x56]),
            (HANDOVER_ACCESS, vec![0xFF, 0xFF, 0xFF]),
            (HANDOVER_FAILURE, vec![0x23]),
        ] {
            for extra in [vec![], vec![0xAA, 0xBB]] {
                let mut raw = body.clone();
                raw.extend(&extra);
                let parsed = RadioResourceMessage::parse(kind, &raw).unwrap().unwrap();
                assert_eq!(parsed.encode(0).unwrap()[2..], raw);
                assert_eq!(
                    parsed.has_undecoded_elements(),
                    kind == HANDOVER_FAILURE || !extra.is_empty()
                );
            }
            for length in 0..body.len() {
                assert!(RadioResourceMessage::parse(kind, &body[..length]).is_err());
            }
            assert!(
                RadioResourceMessage::parse(kind | 0x40, &body)
                    .unwrap()
                    .is_none()
            );
            assert!(
                RadioResourceMessage::parse(kind | 0x80, &body)
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn encoder_rejects_out_of_range_references_and_measurement_fields() {
        assert!(
            RadioResourceMessage::AssignmentAccess {
                random_reference: REFERENCE_MAX + 1,
                trailing: vec![]
            }
            .encode(0)
            .is_err()
        );
        assert!(
            RadioResourceMessage::MeasurementRequest { trailing: vec![] }
                .encode(16)
                .is_err()
        );
        for cell in [
            CellMeasurement {
                color_code: 16,
                carrier: 0,
                received_power_dbm: 0,
            },
            CellMeasurement {
                color_code: 0,
                carrier: 4096,
                received_power_dbm: 0,
            },
        ] {
            assert!(
                RadioResourceMessage::MeasurementReport {
                    cells: vec![cell],
                    trailing: vec![]
                }
                .encode(0)
                .is_err()
            );
        }
        let cell = CellMeasurement {
            color_code: 0,
            carrier: 0,
            received_power_dbm: 0,
        };
        for (count, valid) in [(85, true), (86, false)] {
            assert_eq!(
                RadioResourceMessage::MeasurementReport {
                    cells: vec![cell; count],
                    trailing: vec![]
                }
                .encode(0)
                .is_ok(),
                valid
            );
        }
    }
}
