//! STD-32 Table 4.5.3.6-55 defines low-nibble timing advance in 62.5 microseconds.
//! The high nibble is spare, and zero is outside the specified range 1 through 15.

use serde::Serialize;

use crate::ie::{high_nibble, low_nibble};
use crate::{L3Error, encode};

const NIBBLE_MAX: u32 = 0x0F;
const ADVANCE_UNIT_NS: u32 = 62_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct TimingAlignment {
    pub value: u8,
    pub spare_bits: u8,
}

impl TimingAlignment {
    pub fn from_octet(octet: u8) -> Self {
        Self {
            value: low_nibble(octet),
            spare_bits: high_nibble(octet),
        }
    }

    pub fn advance_ns(&self) -> Option<u32> {
        if self.value == 0 || u32::from(self.value) > NIBBLE_MAX {
            return None;
        }
        Some(u32::from(self.value) * ADVANCE_UNIT_NS)
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.advance_ns().is_none()
    }

    pub fn octet(&self) -> Result<u8, L3Error> {
        Ok(encode::nibbles(
            encode::fits(
                "timing alignment spare bits",
                u32::from(self.spare_bits),
                NIBBLE_MAX,
            )?,
            encode::fits("timing alignment value", u32::from(self.value), NIBBLE_MAX)?,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ie::Reader;
    use crate::optional_ie::{OptionalIe, read_optional_ies};

    #[test]
    fn all_timing_alignment_bytes_preserve_spares_and_zero_is_unspecified() {
        for octet in 0..=u8::MAX {
            let value = TimingAlignment::from_octet(octet);
            assert_eq!(value.octet().unwrap(), octet);
            assert_eq!(value.has_undecoded_elements(), octet & 15 == 0);
            let raw = [0x74, octet, 0x75, 0xF1, 0x71, 0x63, 0x72, 9];
            let fields = read_optional_ies(&mut Reader::new(&raw)).unwrap();
            assert_eq!(fields.len(), 4);
            assert_eq!(fields[0], OptionalIe::TimingAlignment(value));
            assert_eq!(fields[1], OptionalIe::MobileStationStatus { status: 0xF1 });
            assert_eq!(fields[2], OptionalIe::RadioResourceCause { value: 0x63 });
            assert!(fields[2].has_undecoded_elements());
            assert!(!fields[1].has_undecoded_elements());
            let mut out = Vec::new();
            for field in fields {
                field.push_to(&mut out).unwrap();
            }
            assert_eq!(out, raw);
        }
        assert_eq!(TimingAlignment::from_octet(0xA1).advance_ns(), Some(62_500));
        assert_eq!(
            TimingAlignment::from_octet(0xFF).advance_ns(),
            Some(937_500)
        );
        for value in [
            TimingAlignment {
                value: 16,
                spare_bits: 0,
            },
            TimingAlignment {
                value: 1,
                spare_bits: 16,
            },
        ] {
            assert!(value.octet().is_err());
        }
    }

    #[test]
    fn fixed_rr_values_are_not_length_prefixed_and_truncations_fail() {
        for iei in [0x71, 0x74, 0x75] {
            assert!(read_optional_ies(&mut Reader::new(&[iei])).is_err());
            for byte in 0..=u8::MAX {
                let raw = [iei, byte];
                let fields = read_optional_ies(&mut Reader::new(&raw)).unwrap();
                let mut out = Vec::new();
                fields[0].push_to(&mut out).unwrap();
                assert_eq!(out, raw);
            }
        }
    }

    #[test]
    fn conflicting_request_reference_lengths_retain_the_whole_tail() {
        for tail in [
            vec![0x70],
            vec![0x70, 0],
            vec![0x70, 0, 0x6D, 0xA1, 0x1C, 0x31, 5],
            vec![0x70, 2, 0x80, 0, 0x75, 5],
        ] {
            let mut reader = Reader::new(&tail);
            let fields = read_optional_ies(&mut reader).unwrap();
            assert_eq!(
                fields,
                [OptionalIe::OpaqueTail {
                    octets: tail.clone()
                }]
            );
            assert!(reader.rest().is_empty());
            assert!(fields[0].has_undecoded_elements());
            let mut out = Vec::new();
            fields[0].push_to(&mut out).unwrap();
            assert_eq!(out, tail);
        }
        assert!(
            OptionalIe::Unknown {
                iei: 0x70,
                value: vec![0, 0]
            }
            .push_to(&mut Vec::new())
            .is_err()
        );
    }
}
