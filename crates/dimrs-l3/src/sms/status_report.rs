//! TS 23.040 §§9.2.2.3 and 9.2.3.27 define network-to-mobile status reports and optional fields.

use serde::Serialize;

use super::{Address, UserData, address, digits, encode_address, invalid, read_user_data, udh};
use crate::{L3Error, ie::Reader};

pub(super) const TP_STATUS_REPORT: u8 = 0x02;
const PI_EXTENSION: u8 = 0x80;
const PI_PID: u8 = 0x01;
const PI_DCS: u8 = 0x02;
const PI_USER_DATA: u8 = 0x04;
const PI_RESERVED: u8 = 0x78;
const MTI_MASK: u8 = 0x03;
const DEFAULT_DCS: u8 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct StatusReport {
    pub first_octet: u8,
    pub message_reference: u8,
    pub recipient: Address,
    pub service_center_timestamp: [u8; 7],
    pub discharge_timestamp: [u8; 7],
    pub status: u8,
    pub parameter_indicators: Vec<u8>,
    pub protocol_identifier: Option<u8>,
    pub data_coding_scheme: Option<u8>,
    pub user_data: Option<UserData>,
    pub trailing: Vec<u8>,
}

impl StatusReport {
    /// Only network-to-mobile TP-MTI $2 denotes a status report. Mobile-to-network $2 is SMS-COMMAND.
    pub fn parse(raw: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(raw);
        let first_octet = reader.u8()?;
        if first_octet & MTI_MASK != TP_STATUS_REPORT {
            return Err(invalid("SMS status-report type", usize::from(first_octet)));
        }
        let message_reference = reader.u8()?;
        let count = usize::from(reader.u8()?);
        let value = reader.take(1 + count.div_ceil(2))?;
        let recipient =
            address(value, Some(count))?.ok_or(invalid("SMS status-report recipient", count))?;
        let service_center_timestamp = reader.array()?;
        let discharge_timestamp = reader.array()?;
        let status = reader.u8()?;
        let mut parameter_indicators = Vec::new();
        if !reader.rest().is_empty() {
            loop {
                let indicator = reader.u8()?;
                parameter_indicators.push(indicator);
                if indicator & PI_EXTENSION == 0 {
                    break;
                }
            }
        }
        let flags = parameter_indicators.first().copied().unwrap_or_default();
        let protocol_identifier = if flags & PI_PID != 0 {
            Some(reader.u8()?)
        } else {
            None
        };
        let data_coding_scheme = if flags & PI_DCS != 0 {
            Some(reader.u8()?)
        } else {
            None
        };
        let user_data = if flags & PI_USER_DATA != 0 {
            Some(read_user_data(
                &mut reader,
                first_octet,
                data_coding_scheme.unwrap_or(DEFAULT_DCS),
            )?)
        } else {
            None
        };
        Ok(Self {
            first_octet,
            message_reference,
            recipient,
            service_center_timestamp,
            discharge_timestamp,
            status,
            parameter_indicators,
            protocol_identifier,
            data_coding_scheme,
            user_data,
            trailing: reader.rest().to_vec(),
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.trailing.is_empty()
            || self
                .parameter_indicators
                .first()
                .is_some_and(|value| value & PI_RESERVED != 0)
            || self
                .parameter_indicators
                .iter()
                .skip(1)
                .any(|value| value & !PI_EXTENSION != 0)
            || self.user_data.as_ref().is_some_and(|data| {
                data.coding.is_partial() || data.elements.iter().any(udh::Element::is_partial)
            })
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let count = digits(&self.recipient.number)?.len();
        let mut recipient = encode_address(&self.recipient.number)?;
        recipient[0] = self.recipient.type_of_address;
        let mut out = vec![self.first_octet, self.message_reference, count as u8];
        out.extend(recipient);
        out.extend(self.service_center_timestamp);
        out.extend(self.discharge_timestamp);
        out.push(self.status);
        out.extend(&self.parameter_indicators);
        if let Some(pid) = self.protocol_identifier {
            out.push(pid);
        }
        if let Some(dcs) = self.data_coding_scheme {
            out.push(dcs);
        }
        if let Some(data) = &self.user_data {
            out.push(data.length);
            out.extend(&data.octets);
        }
        out.extend(&self.trailing);
        if Self::parse(&out)? != *self {
            return Err(invalid("SMS status-report field layout", out.len()));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Vec<u8> {
        let mut raw = vec![2, 7, 4, 0x81, 0x01, 0x20];
        raw.extend([0x62, 0x01, 0x61, 0x10, 0x20, 0, 0x8A]);
        raw.extend([0x62, 0x01, 0x61, 0x10, 0x21, 0, 0x8A]);
        raw.push(0);
        raw
    }

    #[test]
    fn relay_direction_distinguishes_status_reports_from_commands() {
        let report = StatusReport::parse(&report()).unwrap();
        let mut raw = super::super::deliver_status_report("1000", 9, &report).unwrap();
        let super::super::CpMessage::Data {
            rp:
                super::super::RpMessage::StatusReport {
                    report: decoded,
                    reference,
                    ..
                },
            ..
        } = super::super::parse(&raw).unwrap()
        else {
            panic!("status report");
        };
        assert_eq!(*decoded, report);
        assert_eq!(reference, 9);
        raw[3] = super::super::RP_DATA_MS;
        assert!(super::super::parse(&raw).is_err());
    }

    #[test]
    fn status_report_fields_and_optional_indicators_round_trip_exactly() {
        let raw = report();
        let parsed = StatusReport::parse(&raw).unwrap();
        assert_eq!(parsed.message_reference, 7);
        assert_eq!(parsed.recipient.number, "1002");
        assert_eq!(parsed.status, 0);
        assert!(parsed.parameter_indicators.is_empty());
        assert_eq!(parsed.encode().unwrap(), raw);
        for suffix in [
            vec![0],
            vec![7, 0x1F, 0xF7, 2, b'o', b'k'],
            vec![0x84, 0, 2, 0xE8, 0x34],
        ] {
            let mut raw = raw.clone();
            raw.extend(&suffix);
            let parsed = StatusReport::parse(&raw).unwrap();
            assert!(!parsed.has_undecoded_elements());
            assert_eq!(parsed.encode().unwrap(), raw);
            if suffix[0] == 7 {
                assert_eq!(parsed.user_data.unwrap().text.as_deref(), Some("ok"));
            }
        }
    }

    #[test]
    fn status_report_truncation_and_unknown_optional_fields_are_not_hidden() {
        let base = report();
        for length in 0..base.len() {
            assert!(StatusReport::parse(&base[..length]).is_err());
        }
        for suffix in [
            vec![0x80],
            vec![1],
            vec![2],
            vec![4],
            vec![7, 0x1F, 0xF7, 2, b'o'],
        ] {
            let mut raw = base.clone();
            raw.extend(suffix);
            assert!(StatusReport::parse(&raw).is_err());
        }
        for suffix in [vec![8, 0xAA], vec![0x80, 1, 0xAA]] {
            let mut raw = base.clone();
            raw.extend(suffix);
            let parsed = StatusReport::parse(&raw).unwrap();
            assert!(parsed.has_undecoded_elements());
            assert_eq!(parsed.encode().unwrap(), raw);
        }
        let mut inconsistent = StatusReport::parse(&base).unwrap();
        inconsistent.protocol_identifier = Some(0x1F);
        assert!(inconsistent.encode().is_err());
    }
}
