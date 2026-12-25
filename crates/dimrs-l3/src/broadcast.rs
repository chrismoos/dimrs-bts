use serde::Serialize;

use crate::L3Error;
use crate::header::{Header, ProtocolDiscriminator};
use crate::optional_ie::OptionalIe;
use crate::system_information_0::SystemInformation0;
use crate::system_information_1::SystemInformation1;
use crate::tcch_system_information::TcchSystemInformation;

/// RR $6 System Information Type 0.
pub const RR_SYSTEM_INFORMATION_0: u8 = 0x18;
/// RR $6 System Information Type 1.
pub const RR_SYSTEM_INFORMATION_1: u8 = 0x19;
/// RR $6 type $1F, the TCCH system information on US iDEN.
pub const RR_TCCH_SYSTEM_INFORMATION: u8 = 0x1F;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "message", rename_all = "snake_case")]
pub enum BroadcastMessage {
    SystemInformation0(SystemInformation0),
    SystemInformation1(SystemInformation1),
    TcchSystemInformation(TcchSystemInformation),
    Other { header: Header },
}

impl BroadcastMessage {
    pub fn undecoded_fields(&self) -> Vec<&'static str> {
        match self {
            Self::SystemInformation0(si) => {
                let mut fields = vec!["Cell availability option bit is undocumented"];
                if si.cell_utilization.spare_bits != 0 {
                    fields.push("Cell availability spare bits are nonzero");
                }
                if si.padding.iter().any(|value| *value != 0) {
                    fields.push("Nonzero bytes follow System Information 0 fields");
                }
                fields
            }
            Self::SystemInformation1(si) => {
                let mut fields = vec!["Cell-basic and cell-access option fields are undocumented"];
                if !si.option.is_empty() {
                    fields.push("System Information 1 option value is undocumented");
                }
                if si
                    .optional_ies
                    .iter()
                    .any(|ie| matches!(ie, OptionalIe::OpaqueTail { .. }))
                {
                    fields.push("Optional IE length is unresolved. Remaining bytes are retained without interpretation");
                }
                if si.optional_ies.iter().any(|ie| {
                    !matches!(ie, OptionalIe::OpaqueTail { .. }) && ie.has_undecoded_elements()
                }) {
                    fields.push("Unsupported optional broadcast fields retain raw values");
                }
                if si.trailing.iter().any(|value| *value != 0) {
                    fields.push("Nonzero bytes follow the optional information element terminator");
                }
                fields
            }
            Self::TcchSystemInformation(_) => {
                vec!["US TCCH system information contains undocumented fields"]
            }
            Self::Other { .. } => vec!["Unsupported broadcast message body"],
        }
    }

    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let header = Header::parse(octets)?;
        if header.pd != ProtocolDiscriminator::RadioResource || octets[1] != header.message_type {
            return Ok(Self::Other { header });
        }
        Ok(match header.message_type {
            RR_SYSTEM_INFORMATION_0 => Self::SystemInformation0(SystemInformation0::parse(octets)?),
            RR_SYSTEM_INFORMATION_1 => Self::SystemInformation1(SystemInformation1::parse(octets)?),
            RR_TCCH_SYSTEM_INFORMATION => {
                Self::TcchSystemInformation(TcchSystemInformation::parse(octets)?)
            }
            _ => Self::Other { header },
        })
    }
}
