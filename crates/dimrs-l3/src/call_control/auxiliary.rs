//! GSM 04.08 §10.5.4.4 and Tables 10.70–10.71 define hold and multiparty state pairs.

use serde::Serialize;

use crate::{L3Error, ie::Reader};

pub(crate) const IEI: u8 = 0x24;
const EXTENSION: u8 = 0x80;
const SPARE_MASK: u8 = 0x70;
const STATE_MASK: u8 = 0x03;
const HOLD_SHIFT: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum HoldAuxiliaryState {
    Idle = 0,
    HoldRequest = 1,
    CallHeld = 2,
    RetrieveRequest = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum MultipartyAuxiliaryState {
    Idle = 0,
    MultipartyRequest = 1,
    CallInMultiparty = 2,
    SplitRequest = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AuxiliaryStates {
    octet: u8,
    extension_complete: bool,
    spare_bits: u8,
    hold: HoldAuxiliaryState,
    multiparty: MultipartyAuxiliaryState,
    #[serde(serialize_with = "crate::hex::serialize")]
    unparsed_extensions: Vec<u8>,
}

impl AuxiliaryStates {
    pub fn new(hold: HoldAuxiliaryState, multiparty: MultipartyAuxiliaryState) -> Self {
        Self::from_octet(EXTENSION | (hold as u8) << HOLD_SHIFT | multiparty as u8)
    }

    pub fn from_octet(octet: u8) -> Self {
        let hold = match (octet >> HOLD_SHIFT) & STATE_MASK {
            0 => HoldAuxiliaryState::Idle,
            1 => HoldAuxiliaryState::HoldRequest,
            2 => HoldAuxiliaryState::CallHeld,
            _ => HoldAuxiliaryState::RetrieveRequest,
        };
        let multiparty = match octet & STATE_MASK {
            0 => MultipartyAuxiliaryState::Idle,
            1 => MultipartyAuxiliaryState::MultipartyRequest,
            2 => MultipartyAuxiliaryState::CallInMultiparty,
            _ => MultipartyAuxiliaryState::SplitRequest,
        };
        Self {
            octet,
            extension_complete: octet & EXTENSION != 0,
            spare_bits: octet & SPARE_MASK,
            hold,
            multiparty,
            unparsed_extensions: Vec::new(),
        }
    }

    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let mut reader = Reader::new(octets);
        let mut states = Self::from_octet(reader.u8()?);
        states.unparsed_extensions = reader.rest().to_vec();
        Ok(states)
    }

    pub fn hold(&self) -> HoldAuxiliaryState {
        self.hold
    }

    pub fn multiparty(&self) -> MultipartyAuxiliaryState {
        self.multiparty
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.extension_complete || self.spare_bits != 0 || !self.unparsed_extensions.is_empty()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![self.octet];
        out.extend_from_slice(&self.unparsed_extensions);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_octet_preserves_state_bits_and_incomplete_extensions() {
        for octet in u8::MIN..=u8::MAX {
            let states = AuxiliaryStates::parse(&[octet]).unwrap();
            assert_eq!(states.encode(), [octet]);
            assert_eq!(states.hold() as u8, (octet >> HOLD_SHIFT) & STATE_MASK);
            assert_eq!(states.multiparty() as u8, octet & STATE_MASK);
            assert_eq!(
                states.has_undecoded_elements(),
                octet & (EXTENSION | SPARE_MASK) != EXTENSION
            );
            assert_eq!(
                AuxiliaryStates::new(states.hold(), states.multiparty()).encode(),
                [EXTENSION | octet & 0x0F]
            );
            let extended = AuxiliaryStates::parse(&[octet, 0, 0x95]).unwrap();
            assert!(extended.has_undecoded_elements());
            assert_eq!(extended.encode(), [octet, 0, 0x95]);
        }
        assert!(AuxiliaryStates::parse(&[]).is_err());
    }
}
