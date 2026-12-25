//! Fixed-capacity octet string, so short message bodies parse without allocating.

use serde::{Serialize, Serializer};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct OctetString<const N: usize> {
    octets: [u8; N],
    len: usize,
}

impl<const N: usize> OctetString<N> {
    pub fn new(octets: &[u8]) -> Self {
        let len = octets.len().min(N);
        let mut out = [0; N];
        out[..len].copy_from_slice(&octets[..len]);
        Self { octets: out, len }
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.octets[..self.len]
    }
}

impl<const N: usize> AsRef<[u8]> for OctetString<N> {
    fn as_ref(&self) -> &[u8] {
        self.as_slice()
    }
}

impl<const N: usize> std::fmt::Debug for OctetString<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", crate::hex::to_hex(self.as_slice()))
    }
}

impl<const N: usize> Serialize for OctetString<N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        crate::hex::serialize(&self.as_slice(), serializer)
    }
}
