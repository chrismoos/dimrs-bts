//! TCCH system information, RR $6 / $1F, holds the US iDEN cell prefix and neighbor list.
//!
//! | Offset | Field |
//! |---|---|
//! | 2–5 | the first 4 octets of the Cell Basic Parameters |
//! | 6–7 | unknown |
//! | 8 | LI of the neighbor list |
//! | 9–10 | foreground max (high) / window (low), fail threshold (high) / CINR threshold + 14 dB (low) |
//! | 11.. | 2 octets per neighbor: color code (high nibble) and the 12-bit carrier |

use serde::Serialize;

use crate::L3Error;
use crate::encode;
use crate::header::HEADER_OCTETS;
use crate::ie::{Reader, carrier, high_nibble, low_nibble};

const CINR_OFFSET_DB: u8 = 14;
const RR_PD: u8 = 6;
const TCCH_SYSTEM_INFORMATION: u8 = 0x1F;
const NEIGHBOR_HEADER_OCTETS: usize = 2;
const NEIGHBOR_OCTETS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TcchNeighbor {
    pub color_code: u8,
    pub carrier: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TcchSystemInformation {
    #[serde(serialize_with = "crate::hex::serialize")]
    pub cell_basic_prefix: [u8; 4],
    #[serde(serialize_with = "crate::hex::serialize")]
    pub octets6_7: [u8; 2],
    pub foreground_max: u8,
    pub foreground_window: u8,
    pub foreground_fail_threshold: u8,
    pub foreground_cinr_threshold_db: u8,
    pub neighbors: Vec<TcchNeighbor>,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub trailing: Vec<u8>,
}

impl TcchSystemInformation {
    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = vec![RR_PD, TCCH_SYSTEM_INFORMATION];
        out.extend(self.cell_basic_prefix);
        out.extend(self.octets6_7);
        let max = encode::fits(
            "TCCH foreground maximum",
            u32::from(self.foreground_max),
            encode::NIBBLE_MAX,
        )?;
        let window = encode::fits(
            "TCCH foreground window",
            u32::from(self.foreground_window),
            encode::NIBBLE_MAX,
        )?;
        let threshold = encode::fits(
            "TCCH fail threshold",
            u32::from(self.foreground_fail_threshold),
            encode::NIBBLE_MAX,
        )?;
        let cinr = encode::less_offset(
            "TCCH CINR threshold",
            u32::from(self.foreground_cinr_threshold_db),
            u32::from(CINR_OFFSET_DB),
            encode::NIBBLE_MAX,
        )?;
        let mut list = vec![
            encode::nibbles(max, window),
            encode::nibbles(threshold, cinr),
        ];
        for neighbor in &self.neighbors {
            let color = encode::fits(
                "TCCH neighbor color code",
                u32::from(neighbor.color_code),
                encode::NIBBLE_MAX,
            )?;
            let (high, low) = encode::carrier_halves("TCCH neighbor carrier", neighbor.carrier)?;
            list.extend([encode::nibbles(color, high), low]);
        }
        encode::push_length_value(&mut out, "TCCH neighbor list", &list)?;
        out.extend(&self.trailing);
        Ok(out)
    }

    /// Parses the whole message, header included.
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(octets);
        r.take(HEADER_OCTETS)?;
        let cell_basic_prefix = r.array()?;
        let octets6_7 = r.array()?;
        let list = r.length_value()?;
        let mut l = Reader::new(list);
        let [window, threshold] = l.array()?;
        if !(list.len() - NEIGHBOR_HEADER_OCTETS).is_multiple_of(NEIGHBOR_OCTETS) {
            return Err(L3Error::NotEncodable {
                field: "TCCH neighbor list octets",
                value: list.len() as u32,
            });
        }
        let neighbors = list[NEIGHBOR_HEADER_OCTETS..]
            .as_chunks::<NEIGHBOR_OCTETS>()
            .0
            .iter()
            .map(|c| TcchNeighbor {
                color_code: high_nibble(c[0]),
                carrier: carrier(c[0], c[1]),
            })
            .collect();
        Ok(Self {
            cell_basic_prefix,
            octets6_7,
            foreground_max: high_nibble(window),
            foreground_window: low_nibble(window),
            foreground_fail_threshold: high_nibble(threshold),
            foreground_cinr_threshold_db: low_nibble(threshold) + CINR_OFFSET_DB,
            neighbors,
            trailing: r.rest().to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn information() -> TcchSystemInformation {
        TcchSystemInformation {
            cell_basic_prefix: [0xD3, 0xA4, 0x60, 0x70],
            octets6_7: [0, 0x86],
            foreground_max: 3,
            foreground_window: 7,
            foreground_fail_threshold: 4,
            foreground_cinr_threshold_db: 16,
            trailing: Vec::new(),
            neighbors: vec![TcchNeighbor {
                color_code: 3,
                carrier: 551,
            }],
        }
    }

    #[test]
    fn tcch_reencoding_preserves_bytes_after_the_neighbor_list() {
        let mut value = information();
        value.trailing = vec![0, 0xAA, 0];
        let raw = value.encode().unwrap();
        assert_eq!(TcchSystemInformation::parse(&raw).unwrap(), value);
    }

    #[test]
    fn tcch_encodes_the_header_neighbor_order_and_measurement_nibbles() {
        let value = information();
        let raw = value.encode().unwrap();
        assert_eq!(
            raw,
            [
                6, 0x1F, 0xD3, 0xA4, 0x60, 0x70, 0, 0x86, 4, 0x37, 0x42, 0x32, 0x27
            ]
        );
        assert_eq!(TcchSystemInformation::parse(&raw).unwrap(), value);
    }

    #[test]
    fn tcch_rejects_incomplete_neighbors_and_values_that_exceed_their_fields() {
        let mut raw = information().encode().unwrap();
        raw[8] -= 1;
        raw.pop();
        assert!(TcchSystemInformation::parse(&raw).is_err());
        let mut value = information();
        value.foreground_cinr_threshold_db = CINR_OFFSET_DB - 1;
        assert!(value.encode().is_err());
        let mut value = information();
        value.neighbors[0].carrier = 4096;
        assert!(value.encode().is_err());
        let mut value = information();
        value.neighbors = vec![
            TcchNeighbor {
                color_code: 1,
                carrier: 1
            };
            127
        ];
        assert!(matches!(value.encode(), Err(L3Error::ListTooLong { .. })));
    }
}
