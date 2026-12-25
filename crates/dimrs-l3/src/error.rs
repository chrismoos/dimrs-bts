#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, serde::Serialize)]
pub enum L3Error {
    #[error("message truncated: field at octet {at} needs {needed} octets, {available} left")]
    Truncated {
        at: usize,
        needed: usize,
        available: usize,
    },
    /// A parameter outside the range its field can hold, or not a multiple of the field's step.
    #[error("{field} cannot encode {value}")]
    NotEncodable { field: &'static str, value: u32 },
    #[error("{field} of {octets} octets exceeds the {max} the length octet can announce")]
    ListTooLong {
        field: &'static str,
        octets: usize,
        max: usize,
    },
}
