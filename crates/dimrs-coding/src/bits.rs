//! Fixed-length bit buffer. Bit 0 is the first transmitted bit, and multi-bit fields read MSB
//! first, as in every STD-32 PDU figure.

use std::fmt;
use std::ops::Index;
use std::str::FromStr;

use crate::CodingError;

/// `N` bits, one per byte, each 0 or 1.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Bits<const N: usize>([u8; N]);

impl<const N: usize> Bits<N> {
    pub const LEN: usize = N;

    pub const fn zeros() -> Self {
        Self([0; N])
    }

    pub fn from_array(values: [u8; N]) -> Result<Self, CodingError> {
        if let Some((index, &value)) = values.iter().enumerate().find(|(_, v)| **v > 1) {
            return Err(CodingError::BitValue { index, value });
        }
        Ok(Self(values))
    }

    pub fn from_slice(values: &[u8]) -> Result<Self, CodingError> {
        let array: [u8; N] = values.try_into().map_err(|_| CodingError::BitLength {
            len: values.len(),
            expected: N,
        })?;
        Self::from_array(array)
    }

    pub fn from_fn(mut f: impl FnMut(usize) -> bool) -> Self {
        Self(std::array::from_fn(|i| u8::from(f(i))))
    }

    /// `N` bits of `value`, MSB first. Bits of `value` above `N` are ignored.
    pub fn from_uint(value: u128) -> Self {
        Self::from_fn(|i| (value >> (N - 1 - i)) & 1 == 1)
    }

    pub const fn as_array(&self) -> &[u8; N] {
        &self.0
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub fn set(&mut self, index: usize, bit: bool) {
        self.0[index] = u8::from(bit);
    }

    pub fn flip(&mut self, index: usize) {
        self.0[index] ^= 1;
    }

    /// Bits `start..start + len` as an unsigned integer, MSB first. `len` is at most 64.
    pub fn uint(&self, start: usize, len: usize) -> u64 {
        assert!(len <= u64::BITS as usize, "field of {len} bits exceeds u64");
        self.0[start..start + len]
            .iter()
            .fold(0, |acc, &b| (acc << 1) | u64::from(b))
    }

    /// Writes `len` bits of `value` at `start`, MSB first. Bits of `value` above `len` are
    /// ignored. `len` is at most 64.
    pub fn set_uint(&mut self, start: usize, len: usize, value: u64) {
        assert!(len <= u64::BITS as usize, "field of {len} bits exceeds u64");
        for (i, bit) in self.0[start..start + len].iter_mut().enumerate() {
            *bit = ((value >> (len - 1 - i)) & 1) as u8;
        }
    }

    pub fn prefix<const M: usize>(&self) -> Bits<M> {
        assert!(M <= N, "prefix of {M} bits from {N}");
        Bits(std::array::from_fn(|i| self.0[i]))
    }

    pub fn octets_into(&self, start: usize, out: &mut [u8]) {
        for (j, octet) in out.iter_mut().enumerate() {
            *octet = self.uint(start + 8 * j, 8) as u8;
        }
    }
}

impl<const N: usize> Default for Bits<N> {
    fn default() -> Self {
        Self::zeros()
    }
}

impl<const N: usize> Index<usize> for Bits<N> {
    type Output = u8;

    fn index(&self, index: usize) -> &u8 {
        &self.0[index]
    }
}

impl<const N: usize> AsRef<[u8]> for Bits<N> {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl<const N: usize> FromStr for Bits<N> {
    type Err = CodingError;

    fn from_str(s: &str) -> Result<Self, CodingError> {
        if s.len() != N {
            return Err(CodingError::BitLength {
                len: s.len(),
                expected: N,
            });
        }
        let mut out = [0u8; N];
        for (index, (slot, ch)) in out.iter_mut().zip(s.bytes()).enumerate() {
            *slot = match ch {
                b'0' => 0,
                b'1' => 1,
                value => return Err(CodingError::BitValue { index, value }),
            };
        }
        Ok(Self(out))
    }
}

impl<const N: usize> fmt::Display for Bits<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &b in &self.0 {
            f.write_str(if b == 1 { "1" } else { "0" })?;
        }
        Ok(())
    }
}

impl<const N: usize> fmt::Debug for Bits<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Bits<{N}>({self})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_display_round_trip() {
        let b: Bits<5> = "10110".parse().unwrap();
        assert_eq!(b.to_string(), "10110");
        assert_eq!(b.uint(0, 5), 0b10110);
        assert_eq!(b.uint(1, 3), 0b011);
    }

    #[test]
    fn parse_rejects_wrong_length_and_characters() {
        assert_eq!(
            "101".parse::<Bits<4>>(),
            Err(CodingError::BitLength {
                len: 3,
                expected: 4
            })
        );
        assert_eq!(
            "1021".parse::<Bits<4>>(),
            Err(CodingError::BitValue {
                index: 2,
                value: b'2'
            })
        );
    }

    #[test]
    fn from_uint_is_msb_first() {
        let b = Bits::<8>::from_uint(0x96);
        assert_eq!(b.to_string(), "10010110");
        let mut octets = [0u8; 1];
        b.octets_into(0, &mut octets);
        assert_eq!(octets, [0x96]);
    }

    #[test]
    fn set_uint_inverts_uint() {
        let mut b = Bits::<16>::zeros();
        b.set_uint(3, 9, 0b1_0110_0101);
        assert_eq!(b.uint(3, 9), 0b1_0110_0101);
        assert_eq!(b.to_string(), "0001011001010000");
    }

    #[test]
    fn from_array_rejects_non_binary_values() {
        assert_eq!(
            Bits::from_array([0, 1, 2]),
            Err(CodingError::BitValue { index: 2, value: 2 })
        );
    }
}
