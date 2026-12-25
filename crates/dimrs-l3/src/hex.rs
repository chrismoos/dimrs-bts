//! Octet strings serialize as uppercase hex.

use serde::Serializer;

pub(crate) fn to_hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02X}")).collect()
}

pub(crate) fn serialize<S: Serializer, T: AsRef<[u8]>>(
    octets: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&to_hex(octets.as_ref()))
}
