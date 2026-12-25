//! GSM 04.08 §10.5.4.22 and Tables 9.56–9.57/9.70–9.70a associate repeat markers with following field pairs.

use serde::Serialize;

const IEI_MASK: u8 = 0xF0;
const IEI: u8 = 0xD0;
const VALUE_MASK: u8 = 0x0F;
const CIRCULAR: u8 = 1;
const SEQUENTIAL: u8 = 3;
pub(crate) const LOW_COMPATIBILITY_IEI: u8 = 0x7C;
pub(crate) const HIGH_COMPATIBILITY_IEI: u8 = 0x7D;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatSelection {
    Circular,
    Sequential,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RepeatIndicator {
    value: u8,
    selection: Option<RepeatSelection>,
}

impl RepeatIndicator {
    pub fn from_wire(octet: u8) -> Option<Self> {
        if octet & IEI_MASK != IEI {
            return None;
        }
        let value = octet & VALUE_MASK;
        Some(Self {
            value,
            selection: match value {
                CIRCULAR => Some(RepeatSelection::Circular),
                SEQUENTIAL => Some(RepeatSelection::Sequential),
                _ => None,
            },
        })
    }

    pub fn wire(self) -> u8 {
        IEI | self.value
    }
    pub fn selection(self) -> Option<RepeatSelection> {
        self.selection
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeatedFieldKind {
    BearerCapability,
    LowLayerCompatibility,
    HighLayerCompatibility,
}

/// Indexes address the decoded message's IE list and are zero-based.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RepeatAssociation {
    pub indicator_index: usize,
    pub field: RepeatedFieldKind,
    pub first_index: usize,
    pub second_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RepeatDiagnostics {
    pub associations: Vec<RepeatAssociation>,
    pub has_undecoded_elements: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RepeatElement {
    Indicator(RepeatIndicator),
    Field(RepeatedFieldKind),
    Other,
}

pub(crate) fn analyze(elements: &[RepeatElement]) -> RepeatDiagnostics {
    let mut diagnostics = RepeatDiagnostics {
        associations: Vec::new(),
        has_undecoded_elements: false,
    };
    for (index, element) in elements.iter().enumerate() {
        let RepeatElement::Indicator(indicator) = element else {
            continue;
        };
        if indicator.selection().is_none() {
            diagnostics.has_undecoded_elements = true;
        }
        let Some(RepeatElement::Field(field)) = elements.get(index + 1) else {
            diagnostics.has_undecoded_elements = true;
            continue;
        };
        if elements.get(index + 2) != Some(&RepeatElement::Field(*field)) {
            diagnostics.has_undecoded_elements = true;
            continue;
        }
        diagnostics.associations.push(RepeatAssociation {
            indicator_index: index,
            field: *field,
            first_index: index + 1,
            second_index: index + 2,
        });
    }
    let bearer = diagnostics
        .associations
        .iter()
        .find(|association| association.field == RepeatedFieldKind::BearerCapability);
    for field in [
        RepeatedFieldKind::BearerCapability,
        RepeatedFieldKind::LowLayerCompatibility,
        RepeatedFieldKind::HighLayerCompatibility,
    ] {
        let count = elements
            .iter()
            .filter(|element| **element == RepeatElement::Field(field))
            .count();
        let associations: Vec<_> = diagnostics
            .associations
            .iter()
            .filter(|association| association.field == field)
            .collect();
        if count > 2 || associations.len() > 1 || (count == 2 && associations.len() != 1) {
            diagnostics.has_undecoded_elements = true;
        }
        if field != RepeatedFieldKind::BearerCapability {
            if bearer.is_some() && count != 0 && associations.is_empty() {
                diagnostics.has_undecoded_elements = true;
            }
            for association in associations {
                if bearer.is_none_or(|bearer| {
                    elements[bearer.indicator_index] != elements[association.indicator_index]
                }) {
                    diagnostics.has_undecoded_elements = true;
                }
            }
        }
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_defined_repeat_values_receive_selection_meanings() {
        for octet in u8::MIN..=u8::MAX {
            let indicator = RepeatIndicator::from_wire(octet);
            assert_eq!(indicator.is_some(), octet & IEI_MASK == IEI);
            if let Some(indicator) = indicator {
                assert_eq!(indicator.wire(), octet);
                assert_eq!(
                    indicator.selection().is_some(),
                    matches!(octet & VALUE_MASK, CIRCULAR | SEQUENTIAL)
                );
            }
        }
    }

    #[test]
    fn associations_require_paired_fields_and_matching_bearer_selection() {
        use RepeatedFieldKind::{BearerCapability, HighLayerCompatibility, LowLayerCompatibility};
        let circular = RepeatElement::Indicator(RepeatIndicator::from_wire(0xD1).unwrap());
        let sequential = RepeatElement::Indicator(RepeatIndicator::from_wire(0xD3).unwrap());
        let bearer = RepeatElement::Field(BearerCapability);
        let low = RepeatElement::Field(LowLayerCompatibility);
        let high = RepeatElement::Field(HighLayerCompatibility);
        let valid = analyze(&[
            circular,
            bearer,
            bearer,
            RepeatElement::Other,
            circular,
            low,
            low,
            circular,
            high,
            high,
        ]);
        assert!(!valid.has_undecoded_elements);
        assert_eq!(
            valid
                .associations
                .iter()
                .map(|association| (
                    association.indicator_index,
                    association.first_index,
                    association.second_index
                ))
                .collect::<Vec<_>>(),
            [(0, 1, 2), (4, 5, 6), (7, 8, 9)]
        );
        for elements in [
            vec![circular],
            vec![circular, bearer],
            vec![bearer, bearer],
            vec![circular, bearer, bearer, bearer],
            vec![circular, low, low],
            vec![circular, bearer, bearer, sequential, low, low],
            vec![circular, bearer, bearer, low],
            vec![circular, RepeatElement::Other, bearer, bearer],
        ] {
            assert!(analyze(&elements).has_undecoded_elements, "{elements:?}");
        }
    }
}
