//! Field coding helpers shared by the message encoders.
//!
//! STD-32 codes most Layer 3 parameters as a nibble or an octet times a unit (30 ms, 10 h, 2,
//! 4, 24) or plus an offset (MAX_TX − 1, CINR dB − 14). A parameter the field cannot hold is a
//! configuration error, so every helper returns [`L3Error::NotEncodable`] with the value rather
//! than truncating it.

use crate::L3Error;

pub(crate) const NIBBLE_MAX: u32 = 0x0F;
pub(crate) const OCTET_MAX: u32 = 0xFF;
pub(crate) const CARRIER_MAX: u32 = 0x0FFF;
pub(crate) const LENGTH_MAX: usize = 0xFF;

pub(crate) fn fits(field: &'static str, value: u32, max: u32) -> Result<u32, L3Error> {
    if value > max {
        return Err(L3Error::NotEncodable { field, value });
    }
    Ok(value)
}

/// `value / unit`, or an error when `value` is not a multiple of `unit` or the quotient does not
/// fit a field holding up to `max`.
pub(crate) fn in_units(
    field: &'static str,
    value: u32,
    unit: u32,
    max: u32,
) -> Result<u32, L3Error> {
    let coded = value / unit;
    if !value.is_multiple_of(unit) || coded > max {
        return Err(L3Error::NotEncodable { field, value });
    }
    Ok(coded)
}

/// `value − offset`, or an error when `value` is below `offset` or the difference does not fit a
/// field holding up to `max`.
pub(crate) fn less_offset(
    field: &'static str,
    value: u32,
    offset: u32,
    max: u32,
) -> Result<u32, L3Error> {
    match value.checked_sub(offset) {
        Some(coded) if coded <= max => Ok(coded),
        _ => Err(L3Error::NotEncodable { field, value }),
    }
}

pub(crate) fn nibbles(high: u32, low: u32) -> u8 {
    debug_assert!(high <= NIBBLE_MAX && low <= NIBBLE_MAX);
    ((high as u8) << 4) | (low as u8)
}

/// A 12-bit carrier number as its low-nibble and octet halves (bits 11–8, bits 7–0).
pub(crate) fn carrier_halves(field: &'static str, carrier: u16) -> Result<(u32, u8), L3Error> {
    let carrier = fits(field, u32::from(carrier), CARRIER_MAX)?;
    Ok((carrier >> 8, carrier as u8))
}

pub(crate) fn push_length_value(
    out: &mut Vec<u8>,
    field: &'static str,
    value: &[u8],
) -> Result<(), L3Error> {
    if value.len() > LENGTH_MAX {
        return Err(L3Error::ListTooLong {
            field,
            octets: value.len(),
            max: LENGTH_MAX,
        });
    }
    out.push(value.len() as u8);
    out.extend_from_slice(value);
    Ok(())
}

/// Two BCD digits with digit 1 in the low nibble, the order STD-32 Table 4.5.3.6-43 uses for
/// the Local Time hour and minute.
pub(crate) fn bcd_low_first(field: &'static str, value: u8) -> Result<u8, L3Error> {
    let value = fits(field, u32::from(value), 99)?;
    Ok(nibbles(value % 10, value / 10))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_and_offsets_reject_unrepresentable_values() {
        assert_eq!(in_units("f", 390, 30, OCTET_MAX), Ok(13));
        assert_eq!(
            in_units("f", 395, 30, OCTET_MAX),
            Err(L3Error::NotEncodable {
                field: "f",
                value: 395
            })
        );
        assert_eq!(in_units("f", 7650, 30, OCTET_MAX), Ok(255));
        assert_eq!(
            in_units("f", 7680, 30, OCTET_MAX),
            Err(L3Error::NotEncodable {
                field: "f",
                value: 7680
            })
        );
        assert_eq!(less_offset("f", 22, 14, NIBBLE_MAX), Ok(8));
        assert_eq!(
            less_offset("f", 13, 14, NIBBLE_MAX),
            Err(L3Error::NotEncodable {
                field: "f",
                value: 13
            })
        );
    }

    #[test]
    fn bcd_puts_the_tens_digit_in_the_low_nibble() {
        assert_eq!(bcd_low_first("f", 12), Ok(0x21));
        assert_eq!(bcd_low_first("f", 47), Ok(0x74));
        assert_eq!(bcd_low_first("f", 0), Ok(0x00));
    }
}
