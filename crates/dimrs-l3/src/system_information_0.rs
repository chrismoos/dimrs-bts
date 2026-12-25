//! System Information Type 0, RR $6 / $18 (STD-32 Table 4.5.2.1-55).
//!
//! | Offset | Field | Format |
//! |---|---|---|
//! | 2–8 | Cell Identifier: MCC, NDC, local LAI, cell | MF 7 |
//! | 9 | Cell Utilization: bits 3–2 cell status, bit 1 option | MF 1 |
//! | 10.. | Regional Network Information: 3 octets per entry | MV |
//! | next | Operator ID: 2-octet service provider codes | MV |
//! | rest | padding | |

use serde::Serialize;

use crate::L3Error;
use crate::encode;
use crate::header::{HEADER_OCTETS, Header, ProtocolDiscriminator};
use crate::ie::{CellIdentifier, NetworkCode, Reader};

/// STD-32 Table 4.5.3.6-28.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CellStatus {
    FullyOperational,
    Barred,
    NotUsed,
    Isolated,
}

impl CellStatus {
    const ALL: [Self; 4] = [
        Self::FullyOperational,
        Self::Barred,
        Self::NotUsed,
        Self::Isolated,
    ];

    /// The 2-bit code in bits 3–2 of the Cell Utilization octet.
    pub fn wire(self) -> u8 {
        Self::ALL
            .iter()
            .position(|&s| s == self)
            .expect("ALL holds every variant") as u8
    }
}

const CELL_STATUS_SHIFT: u32 = 1;
const CELL_STATUS_MASK: u8 = 0b11;
const OPTION_BIT: u8 = 0b1;
const RNC_OCTETS: usize = 3;
const OPERATOR_ID_OCTETS: usize = 2;

/// Cell Utilization IE value, 1 octet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellUtilization {
    pub cell_status: CellStatus,
    pub option_bit: bool,
    /// Bits 8–4, which STD-32 does not define here. Networks send zero.
    pub spare_bits: u8,
}

impl CellUtilization {
    pub fn octet(&self) -> Result<u8, L3Error> {
        let spare = encode::fits(
            "Cell Utilization spare bits",
            u32::from(self.spare_bits),
            CELL_UTILISATION_SPARE_MAX,
        )?;
        Ok(((spare as u8) << CELL_UTILISATION_SPARE_SHIFT)
            | (self.cell_status.wire() << CELL_STATUS_SHIFT)
            | u8::from(self.option_bit))
    }

    pub fn from_octet(octet: u8) -> Self {
        Self {
            cell_status: CellStatus::ALL
                [usize::from((octet >> CELL_STATUS_SHIFT) & CELL_STATUS_MASK)],
            option_bit: octet & OPTION_BIT != 0,
            spare_bits: octet >> CELL_UTILISATION_SPARE_SHIFT,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SystemInformation0 {
    pub cell_identifier: CellIdentifier,
    pub cell_utilization: CellUtilization,
    /// Regional Network Information entries, 24 bits each.
    pub regional_networks: Vec<u32>,
    /// Operator ID: service provider codes.
    pub operator_ids: Vec<u16>,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub padding: Vec<u8>,
}

impl SystemInformation0 {
    /// Parses the whole message, header included.
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut r = Reader::new(octets);
        r.take(HEADER_OCTETS)?;
        let cell_identifier = CellIdentifier::read(&mut r)?;
        let cell_utilization = CellUtilization::from_octet(r.u8()?);
        let networks = r.length_value()?;
        if !networks.len().is_multiple_of(RNC_OCTETS) {
            return Err(L3Error::NotEncodable {
                field: "regional network list length",
                value: networks.len() as u32,
            });
        }
        let regional_networks = networks
            .as_chunks::<RNC_OCTETS>()
            .0
            .iter()
            .map(|c| u32::from_be_bytes([0, c[0], c[1], c[2]]))
            .collect();
        let operators = r.length_value()?;
        if !operators.len().is_multiple_of(OPERATOR_ID_OCTETS) {
            return Err(L3Error::NotEncodable {
                field: "operator list length",
                value: operators.len() as u32,
            });
        }
        let operator_ids = operators
            .as_chunks::<OPERATOR_ID_OCTETS>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        Ok(Self {
            cell_identifier,
            cell_utilization,
            regional_networks,
            operator_ids,
            padding: r.rest().to_vec(),
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = self.params().encode()?;
        out.extend(&self.padding);
        if Self::parse(&out)? != *self {
            return Err(L3Error::NotEncodable {
                field: "System Information 0 field consistency",
                value: out.len() as u32,
            });
        }
        Ok(out)
    }

    /// The parameters that produce this message, dropping the BCCH's padding.
    pub fn params(&self) -> SystemInformation0Params {
        SystemInformation0Params {
            network: self.cell_identifier.network,
            local_lai: self.cell_identifier.local_lai,
            cell_id: self.cell_identifier.cell_id,
            cell_status: self.cell_utilization.cell_status,
            cell_utilization_option_bit: self.cell_utilization.option_bit,
            cell_utilization_spare: self.cell_utilization.spare_bits,
            regional_networks: self.regional_networks.clone(),
            operator_ids: self.operator_ids.clone(),
        }
    }
}

/// Parameters of the System Information Type 0 a cell broadcasts.
///
/// [`SystemInformation0`] reports what was received, including the trailing padding the BCCH
/// adds, so these are the fields a cell is configured with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemInformation0Params {
    pub network: NetworkCode,
    /// Interconnect location area of this cell.
    pub local_lai: u16,
    pub cell_id: u16,
    pub cell_status: CellStatus,
    /// Cell Utilization bit 1, "option" in STD-32. Networks set it.
    pub cell_utilization_option_bit: bool,
    /// Cell Utilization bits 8–4, which STD-32 does not define and the decoder does not read.
    /// Networks send zero.
    pub cell_utilization_spare: u8,
    /// Regional Network Information entries, 24 bits each.
    pub regional_networks: Vec<u32>,
    /// Operator ID: service provider codes.
    pub operator_ids: Vec<u16>,
}

/// Cell Utilization bits 8–4 sit above the status and option bits.
const CELL_UTILISATION_SPARE_SHIFT: u32 = 3;
const CELL_UTILISATION_SPARE_MAX: u32 = 0x1F;
const RNC_MAX: u32 = 0x00FF_FFFF;

impl SystemInformation0Params {
    /// The message octets, header first. The BCCH pads the result to a multiple of the segment
    /// payload, which is the trailing zero [`SystemInformation0::padding`] reports.
    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = Vec::new();
        out.extend_from_slice(
            &Header::downlink(
                ProtocolDiscriminator::RadioResource,
                crate::broadcast::RR_SYSTEM_INFORMATION_0,
            )
            .octets(),
        );
        out.extend_from_slice(
            &CellIdentifier {
                network: self.network,
                local_lai: self.local_lai,
                cell_id: self.cell_id,
            }
            .octets(),
        );
        out.push(
            CellUtilization {
                cell_status: self.cell_status,
                option_bit: self.cell_utilization_option_bit,
                spare_bits: self.cell_utilization_spare,
            }
            .octet()?,
        );
        let mut networks = Vec::with_capacity(RNC_OCTETS * self.regional_networks.len());
        for &rnc in &self.regional_networks {
            let value = encode::fits("Regional Network Code", rnc, RNC_MAX)?.to_be_bytes();
            networks.extend_from_slice(&value[1..]);
        }
        encode::push_length_value(&mut out, "Regional Network Information", &networks)?;
        let operators: Vec<u8> = self
            .operator_ids
            .iter()
            .flat_map(|id| id.to_be_bytes())
            .collect();
        encode::push_length_value(&mut out, "Operator ID", &operators)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An SI0 with the BCCH's one padding octet.
    const SI0: [u8; 18] = [
        0x06, 0x18, 0x00, 0xF1, 0x10, 0x00, 0x01, 0x00, 0x02, 0x01, 0x03, 0x00, 0x00, 0x03, 0x02,
        0x00, 0x04, 0x00,
    ];

    #[test]
    fn si0_rejects_incomplete_lists_and_preserves_all_cell_availability_bits_and_tail_bytes() {
        for raw in 0..=u8::MAX {
            assert_eq!(CellUtilization::from_octet(raw).octet().unwrap(), raw);
        }
        let mut networks = SI0.to_vec();
        networks[10] = 2;
        networks.remove(13);
        assert!(SystemInformation0::parse(&networks).is_err());
        let mut operators = SI0.to_vec();
        operators[14] = 1;
        operators.remove(16);
        assert!(SystemInformation0::parse(&operators).is_err());
        let mut raw = SI0.to_vec();
        raw.extend([0xAA, 0]);
        let parsed = SystemInformation0::parse(&raw).unwrap();
        assert_eq!(parsed.encode().unwrap(), raw);
        assert_eq!(parsed.padding, [0, 0xAA, 0]);
    }

    #[test]
    fn parameters_encode_to_the_expected_octets_and_decode_back() {
        let params = SystemInformation0Params {
            network: NetworkCode::from_digits(1, 1, 2).unwrap(),
            local_lai: 1,
            cell_id: 2,
            cell_status: CellStatus::FullyOperational,
            cell_utilization_option_bit: true,
            cell_utilization_spare: 0,
            regional_networks: vec![3],
            operator_ids: vec![4],
        };
        let encoded = params.encode().unwrap();
        assert_eq!(encoded, SI0[..SI0.len() - 1]);
        let si0 = SystemInformation0::parse(&encoded).unwrap();
        assert_eq!(si0.cell_identifier.network, params.network);
        assert_eq!(si0.cell_identifier.local_lai, params.local_lai);
        assert_eq!(si0.cell_identifier.cell_id, params.cell_id);
        assert_eq!(si0.cell_utilization.cell_status, params.cell_status);
        assert!(si0.cell_utilization.option_bit);
        assert_eq!(si0.regional_networks, params.regional_networks);
        assert_eq!(si0.operator_ids, params.operator_ids);
        assert!(si0.padding.is_empty());
    }

    #[test]
    fn a_barred_cell_sets_the_status_bits() {
        let params = SystemInformation0Params {
            network: NetworkCode::from_digits(316, 1, 2).unwrap(),
            local_lai: 1,
            cell_id: 2,
            cell_status: CellStatus::Barred,
            cell_utilization_option_bit: false,
            cell_utilization_spare: 0,
            regional_networks: Vec::new(),
            operator_ids: Vec::new(),
        };
        let encoded = params.encode().unwrap();
        assert_eq!(encoded[9], 0b0000_0010);
        let si0 = SystemInformation0::parse(&encoded).unwrap();
        assert_eq!(si0.cell_utilization.cell_status, CellStatus::Barred);
        assert!(!si0.cell_utilization.option_bit);
        assert!(si0.regional_networks.is_empty() && si0.operator_ids.is_empty());
    }

    #[test]
    fn a_regional_network_code_above_24_bits_is_rejected() {
        let params = SystemInformation0Params {
            network: NetworkCode::from_octets([0, 0, 0]),
            local_lai: 0,
            cell_id: 0,
            cell_status: CellStatus::FullyOperational,
            cell_utilization_option_bit: false,
            cell_utilization_spare: 0,
            regional_networks: vec![1 << 24],
            operator_ids: Vec::new(),
        };
        assert_eq!(
            params.encode(),
            Err(L3Error::NotEncodable {
                field: "Regional Network Code",
                value: 1 << 24
            })
        );
    }
}
