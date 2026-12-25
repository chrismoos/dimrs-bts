//! GSM 04.80 §4.5 assigns operation and error local values in separate namespaces.

use serde::Serialize;

use super::ber;

const OPERATIONS: &[(i64, &str)] = &[
    (10, "register_ss"),
    (11, "erase_ss"),
    (12, "activate_ss"),
    (13, "deactivate_ss"),
    (14, "interrogate_ss"),
    (16, "notify_ss"),
    (17, "register_password"),
    (18, "get_password"),
    (19, "process_unstructured_ss_data"),
    (38, "forward_check_ss_indication"),
    (59, "process_unstructured_ss_request"),
    (60, "unstructured_ss_request"),
    (61, "unstructured_ss_notify"),
    (120, "forward_cug_info"),
    (121, "split_mpty"),
    (122, "retrieve_mpty"),
    (123, "hold_mpty"),
    (124, "build_mpty"),
    (125, "forward_charge_advice"),
];
const ERRORS: &[(i64, &str)] = &[
    (1, "unknown_subscriber"),
    (9, "illegal_subscriber"),
    (10, "bearer_service_not_provisioned"),
    (11, "teleservice_not_provisioned"),
    (12, "illegal_equipment"),
    (13, "call_barred"),
    (16, "illegal_ss_operation"),
    (17, "ss_error_status"),
    (18, "ss_not_available"),
    (19, "ss_subscription_violation"),
    (20, "ss_incompatibility"),
    (21, "facility_not_supported"),
    (27, "absent_subscriber"),
    (34, "system_failure"),
    (35, "data_missing"),
    (36, "unexpected_data_value"),
    (37, "pw_registration_failure"),
    (38, "negative_pw_check"),
    (43, "number_of_pw_attempts_violation"),
    (71, "unknown_alphabet"),
    (72, "ussd_busy"),
    (126, "max_number_of_mpty_participants_exceeded"),
    (127, "resources_not_available"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocalInteger {
    #[serde(serialize_with = "crate::hex::serialize")]
    octets: Vec<u8>,
    #[serde(serialize_with = "serialize_integer")]
    value: Option<i64>,
}

impl LocalInteger {
    fn parse(octets: &[u8]) -> Result<Self, &'static str> {
        Ok(Self {
            octets: octets.to_vec(),
            value: ber::integer(octets)?,
        })
    }

    pub fn value(&self) -> Option<i64> {
        self.value
    }
    pub fn octets(&self) -> &[u8] {
        &self.octets
    }
}

// Protobuf Struct stores numbers as doubles, so integer values use decimal strings.
fn serialize_integer<S: serde::Serializer>(
    value: &Option<i64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value.map(|number| number.to_string()).serialize(serializer)
}

fn name(value: Option<i64>, names: &'static [(i64, &'static str)]) -> Option<&'static str> {
    names
        .iter()
        .find_map(|(code, name)| (Some(*code) == value).then_some(*name))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OperationCode {
    #[serde(flatten)]
    integer: LocalInteger,
    gsm_name: Option<&'static str>,
}

impl OperationCode {
    pub fn from_integer(value: i64) -> Self {
        Self::parse(&ber::integer_octets(value)).expect("i64 has a minimal BER integer encoding")
    }
    pub(super) fn parse(octets: &[u8]) -> Result<Self, &'static str> {
        let integer = LocalInteger::parse(octets)?;
        Ok(Self {
            gsm_name: name(integer.value, OPERATIONS),
            integer,
        })
    }
    pub fn integer(&self) -> &LocalInteger {
        &self.integer
    }
    pub fn gsm_name(&self) -> Option<&'static str> {
        self.gsm_name
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ErrorCode {
    #[serde(flatten)]
    integer: LocalInteger,
    gsm_name: Option<&'static str>,
}

impl ErrorCode {
    pub fn from_integer(value: i64) -> Self {
        Self::parse(&ber::integer_octets(value)).expect("i64 has a minimal BER integer encoding")
    }
    pub(super) fn parse(octets: &[u8]) -> Result<Self, &'static str> {
        let integer = LocalInteger::parse(octets)?;
        Ok(Self {
            gsm_name: name(integer.value, ERRORS),
            integer,
        })
    }
    pub fn integer(&self) -> &LocalInteger {
        &self.integer
    }
    pub fn gsm_name(&self) -> Option<&'static str> {
        self.gsm_name
    }
}

/// GSM 04.80 Tables 3.13–3.17.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
#[non_exhaustive]
pub enum ProblemCategory {
    General = 0x80,
    Invoke = 0x81,
    ReturnResult = 0x82,
    ReturnError = 0x83,
}

impl ProblemCategory {
    pub(super) fn from_wire(value: u8) -> Option<Self> {
        Some(match value {
            0x80 => Self::General,
            0x81 => Self::Invoke,
            0x82 => Self::ReturnResult,
            0x83 => Self::ReturnError,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RejectProblem {
    category: ProblemCategory,
    code: u8,
    gsm_name: Option<&'static str>,
}

impl RejectProblem {
    pub fn new(category: ProblemCategory, code: u8) -> Self {
        let names: &[&str] = match category {
            ProblemCategory::General => &[
                "unrecognized_component",
                "mistyped_component",
                "badly_structured_component",
            ],
            ProblemCategory::Invoke => &[
                "duplicate_invoke_id",
                "unrecognized_operation",
                "mistyped_parameter",
                "resource_limitation",
                "initiating_release",
                "unrecognized_linked_id",
                "linked_response_unexpected",
                "unexpected_linked_operation",
            ],
            ProblemCategory::ReturnResult => &[
                "unrecognized_invoke_id",
                "return_result_unexpected",
                "mistyped_parameter",
            ],
            ProblemCategory::ReturnError => &[
                "unrecognized_invoke_id",
                "return_error_unexpected",
                "unrecognized_error",
                "unexpected_error",
                "mistyped_parameter",
            ],
        };
        Self {
            category,
            code,
            gsm_name: names.get(usize::from(code)).copied(),
        }
    }
    pub fn category(&self) -> ProblemCategory {
        self.category
    }
    pub fn code(&self) -> u8 {
        self.code
    }
    pub fn gsm_name(&self) -> Option<&'static str> {
        self.gsm_name
    }
}
