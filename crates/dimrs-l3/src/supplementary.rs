//! GSM 04.80 §§3.6 and 4.5 define supplementary-service components and local codes.

mod ber;
mod codes;
pub mod message;
pub mod version;
pub use ber::EncodingIssue;
pub use codes::{ErrorCode, LocalInteger, OperationCode, ProblemCategory, RejectProblem};

use serde::Serialize;

use crate::L3Error;

const INVOKE: u8 = 0xA1;
const RETURN_RESULT: u8 = 0xA2;
const RETURN_ERROR: u8 = 0xA3;
const REJECT: u8 = 0xA4;
const INTEGER: u8 = 0x02;
const LINKED_ID: u8 = 0x80;
const NULL: u8 = 0x05;
const SEQUENCE: u8 = 0x30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ComponentKind {
    Invoke,
    ReturnResult,
    ReturnError,
    Reject,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReturnedResult {
    pub operation: OperationCode,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub parameters: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ComponentBody {
    Invoke {
        invoke_id: i8,
        linked_id: Option<i8>,
        operation: OperationCode,
        #[serde(serialize_with = "crate::hex::serialize")]
        parameters: Vec<u8>,
    },
    ReturnResult {
        invoke_id: i8,
        result: Option<ReturnedResult>,
        #[serde(serialize_with = "crate::hex::serialize")]
        unparsed_extensions: Vec<u8>,
    },
    ReturnError {
        invoke_id: i8,
        error: ErrorCode,
        #[serde(serialize_with = "crate::hex::serialize")]
        parameters: Vec<u8>,
    },
    Reject {
        invoke_id: Option<i8>,
        problem: RejectProblem,
        #[serde(serialize_with = "crate::hex::serialize")]
        unparsed_extensions: Vec<u8>,
    },
    Unknown {
        #[serde(serialize_with = "crate::hex::serialize")]
        identifier: Vec<u8>,
        #[serde(serialize_with = "crate::hex::serialize")]
        contents: Vec<u8>,
    },
    Malformed {
        component: ComponentKind,
        error: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Component {
    #[serde(flatten)]
    pub body: ComponentBody,
    pub encoding_issues: Vec<EncodingIssue>,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub octets: Vec<u8>,
}

impl Component {
    /// Operation-specific parameter encodings are retained verbatim without schema validation.
    pub fn new(body: ComponentBody) -> Result<Self, L3Error> {
        let (tag, contents) = encode_body(&body)?;
        let octets = ber::wrap(tag, &contents);
        let component = Self {
            body,
            encoding_issues: ber::encoding_issues(&octets),
            octets,
        };
        component.encode()?;
        Ok(component)
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let Some(tlv) = ber::read(&self.octets)
            .ok()
            .filter(|value| value.encoded.len() == self.octets.len())
        else {
            return Err(inconsistent(
                "supplementary component BER",
                self.octets.len(),
            ));
        };
        if parse_component(&tlv) != self.body
            || ber::encoding_issues(&self.octets) != self.encoding_issues
        {
            return Err(inconsistent(
                "supplementary component projections",
                self.octets.len(),
            ));
        }
        Ok(self.octets.clone())
    }

    pub fn has_undecoded_elements(&self) -> bool {
        if !self.encoding_issues.is_empty() {
            return true;
        }
        match &self.body {
            ComponentBody::ReturnResult {
                result: None,
                unparsed_extensions,
                ..
            } => !unparsed_extensions.is_empty(),
            ComponentBody::Reject {
                problem,
                unparsed_extensions,
                ..
            } => problem.gsm_name().is_none() || !unparsed_extensions.is_empty(),
            _ => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FacilityComponents {
    pub components: Vec<Component>,
    #[serde(serialize_with = "crate::hex::serialize")]
    pub unparsed_octets: Vec<u8>,
    pub parse_error: Option<String>,
}

impl FacilityComponents {
    pub fn parse(octets: &[u8]) -> Self {
        let mut remaining = octets;
        let mut components = Vec::new();
        let mut parse_error = None;
        while !remaining.is_empty() {
            match ber::read(remaining) {
                Ok(tlv) => {
                    components.push(Component {
                        body: parse_component(&tlv),
                        encoding_issues: ber::encoding_issues(tlv.encoded),
                        octets: tlv.encoded.to_vec(),
                    });
                    remaining = &remaining[tlv.encoded.len()..];
                }
                Err(error) => {
                    parse_error = Some(error.into());
                    break;
                }
            }
        }
        Self {
            components,
            unparsed_octets: remaining.to_vec(),
            parse_error,
        }
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.components.is_empty()
            || !self.unparsed_octets.is_empty()
            || self.parse_error.is_some()
            || self
                .components
                .iter()
                .any(Component::has_undecoded_elements)
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = Vec::new();
        for component in &self.components {
            out.extend(component.encode()?);
        }
        out.extend_from_slice(&self.unparsed_octets);
        if Self::parse(&out) != *self {
            return Err(inconsistent(
                "supplementary facility projections",
                out.len(),
            ));
        }
        Ok(out)
    }
}

fn inconsistent(field: &'static str, length: usize) -> L3Error {
    L3Error::NotEncodable {
        field,
        value: u32::try_from(length).unwrap_or(u32::MAX),
    }
}

fn component_id(remaining: &mut &[u8], tag: u8) -> Result<i8, &'static str> {
    let value = ber::expect(remaining, tag)?;
    // GSM 04.80 Table 3.8 fixes Component IDs to one ASN.1 INTEGER octet.
    let [octet] = value.contents else {
        return Err("Component ID is not one octet");
    };
    Ok(i8::from_be_bytes([*octet]))
}

fn operation(remaining: &mut &[u8]) -> Result<OperationCode, &'static str> {
    OperationCode::parse(ber::expect(remaining, INTEGER)?.contents)
}

fn parse_component(tlv: &ber::Tlv<'_>) -> ComponentBody {
    let kind = match tlv.identifier {
        [INVOKE] => ComponentKind::Invoke,
        [RETURN_RESULT] => ComponentKind::ReturnResult,
        [RETURN_ERROR] => ComponentKind::ReturnError,
        [REJECT] => ComponentKind::Reject,
        _ => {
            return ComponentBody::Unknown {
                identifier: tlv.identifier.to_vec(),
                contents: tlv.contents.to_vec(),
            };
        }
    };
    parse_body(kind, tlv.contents).unwrap_or_else(|error| ComponentBody::Malformed {
        component: kind,
        error: error.into(),
    })
}

fn parse_body(kind: ComponentKind, mut remaining: &[u8]) -> Result<ComponentBody, &'static str> {
    if kind == ComponentKind::Reject {
        let invoke_id = if remaining.first() == Some(&NULL) {
            if !ber::expect(&mut remaining, NULL)?.contents.is_empty() {
                return Err("Reject NULL ID has contents");
            }
            None
        } else {
            Some(component_id(&mut remaining, INTEGER)?)
        };
        let value = ber::take(&mut remaining)?;
        let [tag] = value.identifier else {
            return Err("Unsupported reject problem tag");
        };
        let category = ProblemCategory::from_wire(*tag).ok_or("Unsupported reject problem tag")?;
        let [code] = value.contents else {
            return Err("Reject problem is not one octet");
        };
        return Ok(ComponentBody::Reject {
            invoke_id,
            problem: RejectProblem::new(category, *code),
            unparsed_extensions: remaining.to_vec(),
        });
    }
    let invoke_id = component_id(&mut remaining, INTEGER)?;
    match kind {
        ComponentKind::Invoke => {
            let linked_id = if remaining.first() == Some(&LINKED_ID) {
                Some(component_id(&mut remaining, LINKED_ID)?)
            } else {
                None
            };
            let operation = operation(&mut remaining)?;
            Ok(ComponentBody::Invoke {
                invoke_id,
                linked_id,
                operation,
                parameters: remaining.to_vec(),
            })
        }
        ComponentKind::ReturnResult => {
            let result = if remaining.is_empty() {
                None
            } else {
                let mut content = ber::expect(&mut remaining, SEQUENCE)?.contents;
                let operation = operation(&mut content)?;
                Some(ReturnedResult {
                    operation,
                    parameters: content.to_vec(),
                })
            };
            Ok(ComponentBody::ReturnResult {
                invoke_id,
                result,
                unparsed_extensions: remaining.to_vec(),
            })
        }
        ComponentKind::ReturnError => {
            let error = ErrorCode::parse(ber::expect(&mut remaining, INTEGER)?.contents)?;
            Ok(ComponentBody::ReturnError {
                invoke_id,
                error,
                parameters: remaining.to_vec(),
            })
        }
        ComponentKind::Reject => unreachable!("reject parsed before common Invoke ID"),
    }
}

fn encode_body(body: &ComponentBody) -> Result<(u8, Vec<u8>), L3Error> {
    let mut out = Vec::new();
    let tag = match body {
        ComponentBody::Invoke {
            invoke_id,
            linked_id,
            operation,
            parameters,
        } => {
            out.extend(ber::wrap(INTEGER, &invoke_id.to_be_bytes()));
            if let Some(id) = linked_id {
                out.extend(ber::wrap(LINKED_ID, &id.to_be_bytes()));
            }
            out.extend(ber::wrap(INTEGER, operation.integer().octets()));
            out.extend_from_slice(parameters);
            INVOKE
        }
        ComponentBody::ReturnResult {
            invoke_id,
            result,
            unparsed_extensions,
        } => {
            out.extend(ber::wrap(INTEGER, &invoke_id.to_be_bytes()));
            if let Some(result) = result {
                let mut value = ber::wrap(INTEGER, result.operation.integer().octets());
                value.extend_from_slice(&result.parameters);
                out.extend(ber::wrap(SEQUENCE, &value));
            }
            out.extend_from_slice(unparsed_extensions);
            RETURN_RESULT
        }
        ComponentBody::ReturnError {
            invoke_id,
            error,
            parameters,
        } => {
            out.extend(ber::wrap(INTEGER, &invoke_id.to_be_bytes()));
            out.extend(ber::wrap(INTEGER, error.integer().octets()));
            out.extend_from_slice(parameters);
            RETURN_ERROR
        }
        ComponentBody::Reject {
            invoke_id,
            problem,
            unparsed_extensions,
        } => {
            out.extend(if let Some(id) = invoke_id {
                ber::wrap(INTEGER, &id.to_be_bytes())
            } else {
                ber::wrap(NULL, &[])
            });
            out.extend(ber::wrap(problem.category() as u8, &[problem.code()]));
            out.extend_from_slice(unparsed_extensions);
            REJECT
        }
        _ => {
            return Err(inconsistent(
                "unparsed supplementary component constructor",
                0,
            ));
        }
    };
    Ok((tag, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_literals_decode_ids_and_distinct_operation_and_error_names() {
        let invoke = [0xA1, 9, 2, 1, 7, 0x80, 1, 6, 2, 1, 10];
        let result = [0xA2, 3, 2, 1, 7];
        let error = [0xA3, 6, 2, 1, 7, 2, 1, 10];
        let reject = [0xA4, 5, 5, 0, 0x80, 1, 0];
        let mut raw = invoke.to_vec();
        raw.extend(result);
        raw.extend(error);
        raw.extend(reject);
        let parsed = FacilityComponents::parse(&raw);
        assert!(parsed.parse_error.is_none());
        assert_eq!(parsed.components.len(), 4);
        let ComponentBody::Invoke {
            invoke_id,
            linked_id,
            operation,
            parameters,
        } = &parsed.components[0].body
        else {
            panic!("Invoke")
        };
        assert_eq!(*invoke_id, 7);
        assert_eq!(*linked_id, Some(6));
        assert_eq!(operation.integer().value(), Some(10));
        assert_eq!(operation.gsm_name(), Some("register_ss"));
        assert!(parameters.is_empty());
        assert!(!parsed.components[1].has_undecoded_elements());
        let ComponentBody::ReturnError { error, .. } = &parsed.components[2].body else {
            panic!("Error")
        };
        assert_eq!(error.integer().value(), Some(10));
        assert_eq!(error.gsm_name(), Some("bearer_service_not_provisioned"));
        let ComponentBody::Reject {
            invoke_id, problem, ..
        } = &parsed.components[3].body
        else {
            panic!("Reject")
        };
        assert_eq!(*invoke_id, None);
        assert_eq!(problem.gsm_name(), Some("unrecognized_component"));
        assert!(!parsed.components[3].has_undecoded_elements());
        assert!(parsed.has_undecoded_elements());
        assert_eq!(parsed.encode().unwrap(), raw);
    }

    #[test]
    fn result_sequences_and_parameters_remain_exact_and_partial() {
        let raw = [0xA2, 10, 2, 1, 7, 0x30, 5, 2, 1, 10, 5, 0];
        let parsed = FacilityComponents::parse(&raw);
        let ComponentBody::ReturnResult {
            invoke_id,
            result: Some(result),
            ..
        } = &parsed.components[0].body
        else {
            panic!("Result")
        };
        assert_eq!(*invoke_id, 7);
        assert_eq!(result.operation.gsm_name(), Some("register_ss"));
        assert_eq!(result.parameters, [5, 0]);
        assert!(parsed.has_undecoded_elements());
        assert_eq!(parsed.encode().unwrap(), raw);
    }

    #[test]
    fn component_constructors_produce_specification_octets_and_preserve_signed_ids() {
        for byte in 0..=u8::MAX {
            let id = i8::from_be_bytes([byte]);
            let component = Component::new(ComponentBody::ReturnResult {
                invoke_id: id,
                result: None,
                unparsed_extensions: vec![],
            })
            .unwrap();
            assert_eq!(component.encode().unwrap(), [0xA2, 3, 2, 1, byte]);
            assert!(!component.has_undecoded_elements());
        }
        let invoke = Component::new(ComponentBody::Invoke {
            invoke_id: 7,
            linked_id: Some(6),
            operation: OperationCode::from_integer(10),
            parameters: vec![],
        })
        .unwrap();
        assert_eq!(
            invoke.encode().unwrap(),
            [0xA1, 9, 2, 1, 7, 0x80, 1, 6, 2, 1, 10]
        );
        let error = Component::new(ComponentBody::ReturnError {
            invoke_id: 7,
            error: ErrorCode::from_integer(34),
            parameters: vec![10, 1, 0],
        })
        .unwrap();
        assert_eq!(
            error.encode().unwrap(),
            [0xA3, 9, 2, 1, 7, 2, 1, 34, 10, 1, 0]
        );
        let reject = Component::new(ComponentBody::Reject {
            invoke_id: None,
            problem: RejectProblem::new(ProblemCategory::General, 0),
            unparsed_extensions: vec![],
        })
        .unwrap();
        assert_eq!(reject.encode().unwrap(), [0xA4, 5, 5, 0, 0x80, 1, 0]);
    }

    #[test]
    fn local_integer_boundaries_do_not_alias_unknown_or_negative_codes_to_gsm_names() {
        for value in [
            i64::MIN,
            -129,
            -128,
            -1,
            0,
            10,
            19,
            38,
            59,
            61,
            120,
            125,
            127,
            128,
            255,
            256,
            i64::MAX,
        ] {
            let code = OperationCode::from_integer(value);
            assert_eq!(code.integer().value(), Some(value));
            assert_eq!(ber::integer(code.integer().octets()).unwrap(), Some(value));
            if !(0..128).contains(&value) {
                assert!(code.gsm_name().is_none());
            }
            let component = Component::new(ComponentBody::Invoke {
                invoke_id: 1,
                linked_id: None,
                operation: code,
                parameters: vec![],
            })
            .unwrap();
            assert_eq!(
                FacilityComponents::parse(&component.octets)
                    .encode()
                    .unwrap(),
                component.octets
            );
        }
        assert_eq!(
            OperationCode::from_integer(59).gsm_name(),
            Some("process_unstructured_ss_request")
        );
        assert_eq!(ErrorCode::from_integer(72).gsm_name(), Some("ussd_busy"));
        assert_eq!(OperationCode::from_integer(72).gsm_name(), None);
        assert_eq!(ErrorCode::from_integer(59).gsm_name(), None);
        let mut raw = vec![0xA1, 14, 2, 1, 1, 2, 9, 1];
        raw.extend([0; 8]);
        let parsed = FacilityComponents::parse(&raw);
        let ComponentBody::Invoke { operation, .. } = &parsed.components[0].body else {
            panic!("wide integer")
        };
        assert_eq!(operation.integer().value(), None);
        assert_eq!(operation.integer().octets().len(), 9);
        assert!(parsed.has_undecoded_elements());
        assert_eq!(parsed.encode().unwrap(), raw);
    }

    #[test]
    fn reject_problem_names_are_scoped_by_category_and_reserved_values_remain_partial() {
        for (category, count) in [
            (ProblemCategory::General, 3),
            (ProblemCategory::Invoke, 8),
            (ProblemCategory::ReturnResult, 3),
            (ProblemCategory::ReturnError, 5),
        ] {
            for code in 0..=u8::MAX {
                let problem = RejectProblem::new(category, code);
                assert_eq!(problem.gsm_name().is_some(), usize::from(code) < count);
                let component = Component::new(ComponentBody::Reject {
                    invoke_id: Some(1),
                    problem,
                    unparsed_extensions: vec![],
                })
                .unwrap();
                assert_eq!(
                    component.has_undecoded_elements(),
                    usize::from(code) >= count
                );
                assert_eq!(
                    component.encode().unwrap(),
                    [0xA4, 6, 2, 1, 1, category as u8, 1, code]
                );
            }
        }
        assert_eq!(
            RejectProblem::new(ProblemCategory::Invoke, 1).gsm_name(),
            Some("unrecognized_operation")
        );
        assert_eq!(
            RejectProblem::new(ProblemCategory::ReturnError, 1).gsm_name(),
            Some("return_error_unexpected")
        );
    }

    #[test]
    fn ber_long_and_indefinite_lengths_replay_without_normalization() {
        for raw in [
            vec![0xA2, 0x81, 4, 2, 0x81, 1, 7],
            vec![0xA2, 0x82, 0, 3, 2, 1, 7],
            vec![0xA2, 0x80, 2, 1, 7, 0, 0],
            vec![0xA2, 0x80, 2, 1, 7, 0x30, 0x80, 2, 1, 10, 5, 0, 0, 0, 0, 0],
        ] {
            let parsed = FacilityComponents::parse(&raw);
            assert!(parsed.parse_error.is_none());
            assert!(matches!(
                parsed.components[0].body,
                ComponentBody::ReturnResult { .. }
            ));
            assert_eq!(parsed.encode().unwrap(), raw);
            let canonical = Component::new(parsed.components[0].body.clone()).unwrap();
            assert_eq!(canonical.body, parsed.components[0].body);
        }
    }

    #[test]
    fn malformed_components_do_not_hide_following_complete_components_or_scan_unframed_tails() {
        let raw = [0xA1, 3, 2, 1, 1, 0xA2, 3, 2, 1, 2];
        let parsed = FacilityComponents::parse(&raw);
        assert!(matches!(
            parsed.components[0].body,
            ComponentBody::Malformed {
                component: ComponentKind::Invoke,
                ..
            }
        ));
        assert!(matches!(
            parsed.components[1].body,
            ComponentBody::ReturnResult { invoke_id: 2, .. }
        ));
        assert_eq!(parsed.encode().unwrap(), raw);
        for raw in [
            vec![0xA1, 0xFF, 0xA2, 3, 2, 1, 2],
            vec![2, 0x80, 0, 0],
            vec![0, 0],
            vec![0xA1, 0x80, 2, 1, 1],
            vec![
                0xA2, 0x89, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
            ],
        ] {
            let parsed = FacilityComponents::parse(&raw);
            assert!(parsed.parse_error.is_some());
            assert!(parsed.components.is_empty());
            assert_eq!(parsed.unparsed_octets, raw);
            assert_eq!(parsed.encode().unwrap(), raw);
        }
    }

    #[test]
    fn all_two_octet_inputs_and_truncated_prefixes_reencode_without_panics_or_discarded_data() {
        for first in 0..=u8::MAX {
            for second in 0..=u8::MAX {
                let raw = [first, second];
                assert_eq!(FacilityComponents::parse(&raw).encode().unwrap(), raw);
            }
        }
        let raw = [0xA2, 0x80, 2, 1, 7, 0x30, 0x80, 2, 1, 10, 5, 0, 0, 0, 0, 0];
        for length in 0..=raw.len() {
            assert_eq!(
                FacilityComponents::parse(&raw[..length]).encode().unwrap(),
                raw[..length]
            );
        }
        let mut deep = Vec::new();
        for _ in 0..10000 {
            deep.extend([0xA5, 0x80]);
        }
        for _ in 0..10000 {
            deep.extend([0, 0]);
        }
        assert_eq!(FacilityComponents::parse(&deep).encode().unwrap(), deep);
    }

    #[test]
    fn encoder_rejects_changed_component_projections_and_forged_opaque_tails() {
        let mut parsed = FacilityComponents::parse(&[0xA2, 3, 2, 1, 7]);
        let ComponentBody::ReturnResult { invoke_id, .. } = &mut parsed.components[0].body else {
            panic!("result")
        };
        *invoke_id = 8;
        assert!(parsed.encode().is_err());
        let mut parsed = FacilityComponents::parse(&[0xA2, 3, 2, 1, 7]);
        parsed.unparsed_octets = vec![0xA2, 3, 2, 1, 8];
        assert!(parsed.encode().is_err());
    }
    #[test]
    fn invalid_field_widths_and_nonminimal_integers_stay_partial_without_guessed_values() {
        for raw in [
            vec![0xA1, 7, 2, 1, 1, 2, 2, 0, 10],
            vec![0xA1, 7, 2, 2, 0, 1, 2, 1, 10],
            vec![0xA4, 6, 5, 1, 1, 0x80, 1, 0],
            vec![0xA4, 6, 2, 1, 1, 0x84, 1, 0],
        ] {
            let parsed = FacilityComponents::parse(&raw);
            assert!(matches!(
                parsed.components[0].body,
                ComponentBody::Malformed { .. }
            ));
            assert!(parsed.has_undecoded_elements());
            assert_eq!(parsed.encode().unwrap(), raw);
        }
        let raw = [0xA7, 3, 2, 1, 1];
        let parsed = FacilityComponents::parse(&raw);
        assert!(matches!(
            parsed.components[0].body,
            ComponentBody::Unknown { .. }
        ));
        assert_eq!(parsed.encode().unwrap(), raw);
    }
    #[test]
    fn gsm_encoding_exceptions_are_reported_without_rejecting_or_normalizing_ber() {
        for raw in [vec![0xA2, 0x81, 3, 2, 1, 7], vec![0xA2, 4, 2, 0x81, 1, 7]] {
            let parsed = FacilityComponents::parse(&raw);
            assert!(
                parsed.components[0]
                    .encoding_issues
                    .contains(&EncodingIssue::NonminimalDefiniteLength)
            );
            assert!(parsed.has_undecoded_elements());
            assert_eq!(parsed.encode().unwrap(), raw);
        }
        let raw = [0xA1, 8, 2, 1, 7, 2, 1, 10, 0x24, 0];
        let parsed = FacilityComponents::parse(&raw);
        assert!(
            parsed.components[0]
                .encoding_issues
                .contains(&EncodingIssue::ConstructedOctetOrBitString)
        );
        assert_eq!(parsed.encode().unwrap(), raw);
        let raw = [0xA2, 0x80, 2, 1, 7, 0, 0];
        let parsed = FacilityComponents::parse(&raw);
        assert!(parsed.components[0].encoding_issues.is_empty());
        assert!(!parsed.has_undecoded_elements());
        let raw = [0xA1, 8, 2, 1, 7, 2, 1, 10, 0x30, 0];
        let parsed = FacilityComponents::parse(&raw);
        assert!(parsed.components[0].encoding_issues.is_empty());
    }
}
