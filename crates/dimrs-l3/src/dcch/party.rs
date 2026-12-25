//! GSM 04.08 §§10.5.4.7 and 10.5.4.9 define party number headers and presentation defaults.

use serde::Serialize;

use crate::{L3Error, ie::Reader};

const EXTENSION: u8 = 0x80;
const TYPE_SHIFT: u32 = 4;
const TYPE_MASK: u8 = 0x07;
const PLAN_MASK: u8 = 0x0F;
const PRESENTATION_SHIFT: u32 = 5;
const PRESENTATION_MASK: u8 = 0x03;
const SCREENING_MASK: u8 = 0x03;
const SPARE_MASK: u8 = 0x1C;
const NUMBER_TYPES: [u8; 5] = [0, 1, 2, 3, 4];
const NUMBER_PLANS: [u8; 6] = [0, 1, 3, 4, 8, 9];
const NETWORK_SPECIFIC: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartyKind {
    Calling,
    Called,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Presentation {
    Allowed,
    Restricted,
    Unavailable,
    Reserved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Screening {
    UserProvided,
    UserVerifiedPassed,
    UserVerifiedFailed,
    NetworkProvided,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PartyMetadata {
    pub type_of_number: u8,
    pub numbering_plan: u8,
    pub presentation: Option<Presentation>,
    pub screening: Option<Screening>,
    pub explicit_presentation: bool,
    pub extension_complete: bool,
    pub spare_bits: u8,
}

impl PartyMetadata {
    pub fn parse(raw: &[u8], kind: PartyKind) -> Result<Self, L3Error> {
        let mut reader = Reader::new(raw);
        let first = reader.u8()?;
        let explicit_presentation = kind == PartyKind::Calling && first & EXTENSION == 0;
        let extra = if explicit_presentation {
            Some(reader.u8()?)
        } else {
            None
        };
        if !reader.rest().is_empty() {
            return Err(L3Error::NotEncodable {
                field: "party header length",
                value: raw.len() as u32,
            });
        }
        Ok(Self {
            type_of_number: (first >> TYPE_SHIFT) & TYPE_MASK,
            numbering_plan: first & PLAN_MASK,
            presentation: (kind == PartyKind::Calling).then(|| {
                match extra.map_or(0, |octet| (octet >> PRESENTATION_SHIFT) & PRESENTATION_MASK) {
                    0 => Presentation::Allowed,
                    1 => Presentation::Restricted,
                    2 => Presentation::Unavailable,
                    _ => Presentation::Reserved,
                }
            }),
            screening: (kind == PartyKind::Calling).then(|| {
                match extra.map_or(0, |octet| octet & SCREENING_MASK) {
                    0 => Screening::UserProvided,
                    1 => Screening::UserVerifiedPassed,
                    2 => Screening::UserVerifiedFailed,
                    _ => Screening::NetworkProvided,
                }
            }),
            explicit_presentation,
            extension_complete: extra
                .map_or(first & EXTENSION != 0, |octet| octet & EXTENSION != 0),
            spare_bits: extra.map_or(0, |octet| octet & SPARE_MASK),
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        !self.extension_complete
            || self.spare_bits != 0
            || !NUMBER_TYPES.contains(&self.type_of_number)
            || self.type_of_number == NETWORK_SPECIFIC
            || !NUMBER_PLANS.contains(&self.numbering_plan)
            || self.presentation == Some(Presentation::Reserved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calling_headers_decode_explicit_and_default_presentation_and_screening() {
        let default = PartyMetadata::parse(&[0x91], PartyKind::Calling).unwrap();
        assert_eq!((default.type_of_number, default.numbering_plan), (1, 1));
        assert_eq!(default.presentation, Some(Presentation::Allowed));
        assert_eq!(default.screening, Some(Screening::UserProvided));
        assert!(!default.explicit_presentation);
        assert!(!default.has_undecoded_elements());
        for (raw, presentation, screening) in [
            (0x83, Presentation::Allowed, Screening::NetworkProvided),
            (
                0xA1,
                Presentation::Restricted,
                Screening::UserVerifiedPassed,
            ),
            (
                0xC2,
                Presentation::Unavailable,
                Screening::UserVerifiedFailed,
            ),
        ] {
            let parsed = PartyMetadata::parse(&[0x01, raw], PartyKind::Calling).unwrap();
            assert_eq!(parsed.presentation, Some(presentation));
            assert_eq!(parsed.screening, Some(screening));
            assert!(parsed.explicit_presentation);
            assert!(!parsed.has_undecoded_elements());
        }
        assert_eq!(
            PartyMetadata::parse(&[0x81], PartyKind::Called)
                .unwrap()
                .presentation,
            None
        );
    }

    #[test]
    fn undefined_header_fields_are_partial_and_truncated_headers_are_errors() {
        for (raw, kind) in [
            (vec![0x01], PartyKind::Called),
            (vec![0x01, 3], PartyKind::Calling),
            (vec![0x01, 0xE3], PartyKind::Calling),
            (vec![0x01, 0x87], PartyKind::Calling),
            (vec![0xF1], PartyKind::Called),
            (vec![0x82], PartyKind::Called),
        ] {
            assert!(
                PartyMetadata::parse(&raw, kind)
                    .unwrap()
                    .has_undecoded_elements()
            );
        }
        for raw in [vec![], vec![1], vec![0x81, 0x83]] {
            assert!(PartyMetadata::parse(&raw, PartyKind::Calling).is_err());
        }
    }
}
