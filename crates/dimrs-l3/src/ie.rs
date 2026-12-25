//! Information element formats and shared values (STD-32 §4.5.3.6).
//!
//! | Format | Layout |
//! |---|---|
//! | Mandatory fixed | value only, at a fixed place |
//! | Mandatory variable | length octet LI, then LI octets |
//! | Optional fixed (type 3) | IEI, then a fixed number of octets |
//! | Optional variable (type 4) | IEI, LI, then LI octets |

use serde::Serialize;

use dimrs_l2::{Channel, ChannelIdTable};

use crate::L3Error;
use crate::encode;
use crate::octet_string::OctetString;

/// Cursor over message octets. Every read fails with [`L3Error::Truncated`] past the end.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    octets: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    pub fn new(octets: &'a [u8]) -> Self {
        Self {
            octets,
            position: 0,
        }
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn rest(&self) -> &'a [u8] {
        &self.octets[self.position..]
    }

    pub fn peek(&self) -> Option<u8> {
        self.octets.get(self.position).copied()
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], L3Error> {
        let available = self.octets.len() - self.position;
        if n > available {
            return Err(L3Error::Truncated {
                at: self.position,
                needed: n,
                available,
            });
        }
        let out = &self.octets[self.position..self.position + n];
        self.position += n;
        Ok(out)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], L3Error> {
        Ok(self.take(N)?.try_into().expect("take returned N octets"))
    }

    pub fn u8(&mut self) -> Result<u8, L3Error> {
        Ok(self.array::<1>()?[0])
    }

    pub fn u16(&mut self) -> Result<u16, L3Error> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub fn u24(&mut self) -> Result<u32, L3Error> {
        let [a, b, c] = self.array()?;
        Ok(u32::from_be_bytes([0, a, b, c]))
    }

    pub fn length_value(&mut self) -> Result<&'a [u8], L3Error> {
        let li = self.u8()?;
        self.take(usize::from(li))
    }
}

const NIBBLE_MASK: u8 = 0x0F;
const NIBBLE_BITS: u32 = 4;
const BCD_FILLER: u8 = 0xF;
const HEX_RADIX: u32 = 16;
const DECIMAL_DIGIT_MAX: u8 = 9;

pub(crate) fn high_nibble(octet: u8) -> u8 {
    octet >> NIBBLE_BITS
}

pub(crate) fn low_nibble(octet: u8) -> u8 {
    octet & NIBBLE_MASK
}

/// A 12-bit carrier number from a low nibble (bits 11–8) and an octet (bits 7–0).
pub(crate) fn carrier(high_bits: u8, low_octet: u8) -> u16 {
    (u16::from(low_nibble(high_bits)) << 8) | u16::from(low_octet)
}

fn digit(nibble: u8) -> char {
    char::from_digit(u32::from(nibble), HEX_RADIX)
        .expect("a nibble is a hex digit")
        .to_ascii_uppercase()
}

/// MCC and NDC, BCD with digit 1 in the low nibble of each octet (STD-32 Table 4.5.3.6-11).
/// Octet 0 holds MCC digits 2 and 1, octet 1 MCC digit 3 in its low nibble (high nibble $F
/// filler), octet 2 NDC digits 2 and 1, with $F in the high nibble for a one-digit NDC.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NetworkCode {
    pub octets: [u8; NetworkCode::OCTETS],
}

impl NetworkCode {
    pub const OCTETS: usize = 3;

    pub fn from_octets(octets: [u8; Self::OCTETS]) -> Self {
        Self { octets }
    }

    /// The BCD octets of a three-digit MCC and a one- or two-digit NDC. Nibbles above 9 are not
    /// expressible this way, so a network using them needs [`Self::from_octets`].
    pub fn from_digits(mcc: u16, ndc: u16, ndc_digits: u8) -> Result<Self, L3Error> {
        let mcc = encode::fits("MCC", u32::from(mcc), 999)?;
        let (d1, d2, d3) = (mcc / 100, (mcc / 10) % 10, mcc % 10);
        let ndc = u32::from(ndc);
        let third = match ndc_digits {
            1 => encode::nibbles(u32::from(BCD_FILLER), encode::fits("NDC", ndc, 9)?),
            2 => encode::nibbles(encode::fits("NDC", ndc, 99)? % 10, ndc / 10),
            digits => {
                return Err(L3Error::NotEncodable {
                    field: "NDC digits",
                    value: u32::from(digits),
                });
            }
        };
        Ok(Self {
            octets: [
                encode::nibbles(d2, d1),
                encode::nibbles(u32::from(BCD_FILLER), d3),
                third,
            ],
        })
    }

    pub fn has_undecoded_elements(&self) -> bool {
        let [first, second, third] = self.octets;
        low_nibble(first) > DECIMAL_DIGIT_MAX
            || high_nibble(first) > DECIMAL_DIGIT_MAX
            || low_nibble(second) > DECIMAL_DIGIT_MAX
            || high_nibble(second) != BCD_FILLER
            || low_nibble(third) > DECIMAL_DIGIT_MAX
            || (high_nibble(third) > DECIMAL_DIGIT_MAX && high_nibble(third) != BCD_FILLER)
    }

    pub fn mcc(&self) -> String {
        let o = self.octets;
        [low_nibble(o[0]), high_nibble(o[0]), low_nibble(o[1])]
            .map(digit)
            .iter()
            .collect()
    }

    pub fn ndc(&self) -> String {
        let o = self.octets[2];
        let mut ndc = String::new();
        ndc.push(digit(low_nibble(o)));
        if high_nibble(o) != BCD_FILLER {
            ndc.push(digit(high_nibble(o)));
        }
        ndc
    }
}

impl Serialize for NetworkCode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("NetworkCode", 2)?;
        s.serialize_field("mcc", &self.mcc())?;
        s.serialize_field("ndc", &self.ndc())?;
        s.end()
    }
}

/// Cell Identifier IE value (STD-32 Table 4.5.3.6-11): network code, local location area,
/// cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CellIdentifier {
    pub network: NetworkCode,
    pub local_lai: u16,
    pub cell_id: u16,
}

impl CellIdentifier {
    pub const OCTETS: usize = NetworkCode::OCTETS + 4;

    pub fn read(r: &mut Reader<'_>) -> Result<Self, L3Error> {
        Ok(Self {
            network: NetworkCode::from_octets(r.array()?),
            local_lai: r.u16()?,
            cell_id: r.u16()?,
        })
    }

    /// The IE value octets, the inverse of [`Self::read`].
    pub fn octets(&self) -> [u8; Self::OCTETS] {
        let n = self.network.octets;
        let lai = self.local_lai.to_be_bytes();
        let cell = self.cell_id.to_be_bytes();
        [n[0], n[1], n[2], lai[0], lai[1], cell[0], cell[1]]
    }
}

/// Channel type nibble of a Channel Descriptor (STD-32 Table 4.5.3.6-34).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelType {
    /// $1.
    Pcch,
    /// $4.
    Dcch,
    /// $8, TCH + ACCH single user (the SDB $9 channels).
    TchSingleUser,
    /// $9, TCH + ACCH multi-user (the SDB $8 channels).
    TchMultiUser,
    /// Values STD-32 marks "option".
    Other(u8),
}

const CHANNEL_TYPE_PCCH: u8 = 0x1;
const CHANNEL_TYPE_DCCH: u8 = 0x4;
const CHANNEL_TYPE_TCH_SINGLE_USER: u8 = 0x8;
const CHANNEL_TYPE_TCH_MULTI_USER: u8 = 0x9;

impl ChannelType {
    pub fn from_nibble(nibble: u8) -> Self {
        match nibble {
            CHANNEL_TYPE_PCCH => Self::Pcch,
            CHANNEL_TYPE_DCCH => Self::Dcch,
            CHANNEL_TYPE_TCH_SINGLE_USER => Self::TchSingleUser,
            CHANNEL_TYPE_TCH_MULTI_USER => Self::TchMultiUser,
            other => Self::Other(other),
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Self::Pcch => CHANNEL_TYPE_PCCH,
            Self::Dcch => CHANNEL_TYPE_DCCH,
            Self::TchSingleUser => CHANNEL_TYPE_TCH_SINGLE_USER,
            Self::TchMultiUser => CHANNEL_TYPE_TCH_MULTI_USER,
            Self::Other(v) => v,
        }
    }
}

/// Channel Descriptor IE value, 3 octets (STD-32 Table 4.5.3.6-34): channel type and carrier
/// bits 11–8, carrier bits 7–0, channel identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelDescriptor {
    pub channel_type: ChannelType,
    pub carrier: u16,
    pub channel_identifier: u8,
    /// The identifier read with [`ChannelIdTable::UsIden`].
    pub channel: Option<Channel>,
}

impl ChannelDescriptor {
    pub fn octets(&self) -> Result<[u8; CHANNEL_IE_OCTETS], L3Error> {
        let octets = ChannelDescriptorParams {
            channel_type: self.channel_type,
            carrier: self.carrier,
            channel_identifier: self.channel_identifier,
        }
        .octets()?;
        if Self::read(&mut Reader::new(&octets))? != *self {
            return Err(L3Error::NotEncodable {
                field: "channel descriptor projections",
                value: u32::from(self.channel_identifier),
            });
        }
        Ok(octets)
    }

    pub fn read(r: &mut Reader<'_>) -> Result<Self, L3Error> {
        let [first, carrier_low, channel_identifier] = r.array()?;
        Ok(Self {
            channel_type: ChannelType::from_nibble(high_nibble(first)),
            carrier: carrier(first, carrier_low),
            channel_identifier,
            channel: ChannelIdTable::UsIden.decode(channel_identifier),
        })
    }
}

pub const CHANNEL_IE_OCTETS: usize = 3;

/// The fields an encoder needs for a Channel Descriptor. [`ChannelDescriptor`] also reports the
/// channel the identifier selects, which is derived rather than sent on air.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelDescriptorParams {
    pub channel_type: ChannelType,
    pub carrier: u16,
    pub channel_identifier: u8,
}

impl ChannelDescriptorParams {
    pub fn octets(&self) -> Result<[u8; CHANNEL_IE_OCTETS], L3Error> {
        let (high, low) = encode::carrier_halves("channel descriptor carrier", self.carrier)?;
        Ok([
            encode::nibbles(
                encode::fits(
                    "channel type",
                    u32::from(self.channel_type.wire()),
                    encode::NIBBLE_MAX,
                )?,
                high,
            ),
            low,
            self.channel_identifier,
        ])
    }
}

/// Channel Assignment IE value, 3 octets (STD-32 Table 4.5.3.6-33): time alignment and carrier
/// bits 11–8, carrier bits 7–0, channel identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelAssignment {
    /// Steps of 62.5 µs.
    pub time_alignment: u8,
    pub carrier: u16,
    pub channel_identifier: u8,
    /// The identifier read with [`ChannelIdTable::UsIden`].
    pub channel: Option<Channel>,
}

impl ChannelAssignment {
    pub fn octets(&self) -> Result<[u8; CHANNEL_IE_OCTETS], L3Error> {
        let octets = ChannelAssignmentParams {
            time_alignment: self.time_alignment,
            carrier: self.carrier,
            channel_identifier: self.channel_identifier,
        }
        .octets()?;
        if Self::read(&mut Reader::new(&octets))? != *self {
            return Err(L3Error::NotEncodable {
                field: "channel assignment projections",
                value: u32::from(self.channel_identifier),
            });
        }
        Ok(octets)
    }

    pub fn read(r: &mut Reader<'_>) -> Result<Self, L3Error> {
        let [first, carrier_low, channel_identifier] = r.array()?;
        Ok(Self {
            time_alignment: high_nibble(first),
            carrier: carrier(first, carrier_low),
            channel_identifier,
            channel: ChannelIdTable::UsIden.decode(channel_identifier),
        })
    }
}

/// The fields an encoder needs for a Channel Assignment, the Channel Descriptor's layout with a
/// time alignment in place of the channel type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ChannelAssignmentParams {
    /// Steps of 62.5 µs.
    pub time_alignment: u8,
    pub carrier: u16,
    pub channel_identifier: u8,
}

impl ChannelAssignmentParams {
    pub fn octets(&self) -> Result<[u8; CHANNEL_IE_OCTETS], L3Error> {
        let (high, low) = encode::carrier_halves("channel assignment carrier", self.carrier)?;
        Ok([
            encode::nibbles(
                encode::fits(
                    "time alignment",
                    u32::from(self.time_alignment),
                    encode::NIBBLE_MAX,
                )?,
                high,
            ),
            low,
            self.channel_identifier,
        ])
    }
}

/// Mobile Identity IE value (GSM 04.08 style): the low 3 bits of octet 1 are the type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileIdentity {
    Tmsi(u32),
    Other {
        identity_type: u8,
        octets: OctetString<MOBILE_IDENTITY_MAX_OCTETS>,
    },
}

/// Longest Mobile Identity value kept. Longer values are cut.
pub const MOBILE_IDENTITY_MAX_OCTETS: usize = 9;

const IDENTITY_TYPE_MASK: u8 = 0x07;
const TMSI_OCTETS: usize = 4;
/// First octet of a TMSI Mobile Identity: identity type 4 with the $F filler in bits 8–5, as
/// every Page Request on air uses.
pub const TMSI_IDENTITY_OCTET: u8 = 0xF4;

impl MobileIdentity {
    pub fn from_value(value: &[u8]) -> Self {
        match crate::registration::MobileIdentity::parse(value)
            .ok()
            .and_then(|identity| identity.tmsi())
        {
            Some(tmsi) if value.len() == 1 + TMSI_OCTETS => Self::Tmsi(tmsi),
            _ => Self::Other {
                identity_type: value.first().map_or(0, |o| o & IDENTITY_TYPE_MASK),
                octets: OctetString::new(value),
            },
        }
    }

    /// The IE value octets, the inverse of [`Self::from_value`]. A TMSI gets
    /// [`TMSI_IDENTITY_OCTET`], since the filler nibble is not part of the decoded value.
    pub fn value(&self) -> OctetString<MOBILE_IDENTITY_MAX_OCTETS> {
        match self {
            Self::Tmsi(tmsi) => {
                let mut octets = [TMSI_IDENTITY_OCTET; 1 + TMSI_OCTETS];
                octets[1..].copy_from_slice(&tmsi.to_be_bytes());
                OctetString::new(&octets)
            }
            Self::Other { octets, .. } => *octets,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_descriptors_reencode_unknown_types_and_every_raw_identifier() {
        let baseline = [0x81, 0x59, 0x31];
        for position in 0..baseline.len() {
            for value in 0..=u8::MAX {
                let mut raw = baseline;
                raw[position] = value;
                let parsed = ChannelDescriptor::read(&mut Reader::new(&raw)).unwrap();
                assert_eq!(parsed.octets().unwrap(), raw);
            }
        }
        let mut parsed = ChannelDescriptor::read(&mut Reader::new(&baseline)).unwrap();
        parsed.channel = None;
        assert!(parsed.octets().is_err());
    }

    #[test]
    fn network_code_reads_one_and_two_digit_ndc() {
        let n = NetworkCode::from_octets([0x13, 0xF6, 0x10]);
        assert_eq!((n.mcc(), n.ndc()), ("316".to_string(), "01".to_string()));
        let n = NetworkCode::from_octets([0x13, 0xF8, 0xF9]);
        assert_eq!((n.mcc(), n.ndc()), ("318".to_string(), "9".to_string()));
    }

    #[test]
    fn channel_descriptor_reads_type_carrier_and_us_channel() {
        let d = ChannelDescriptor::read(&mut Reader::new(&[0x81, 0x59, 0x31])).unwrap();
        assert_eq!(d.channel_type, ChannelType::TchSingleUser);
        assert_eq!(d.carrier, 345);
        assert_eq!(
            d.channel,
            Some(Channel {
                interleave: 6,
                offset: 1
            })
        );
    }

    #[test]
    fn reader_reports_truncation_with_position() {
        let mut r = Reader::new(&[0x02, 0xAA]);
        assert_eq!(
            r.length_value(),
            Err(L3Error::Truncated {
                at: 1,
                needed: 2,
                available: 1
            })
        );
    }

    #[test]
    fn network_code_from_digits_keeps_a_leading_zero_ndc() {
        assert_eq!(
            NetworkCode::from_digits(318, 95, 2).unwrap().octets,
            [0x13, 0xF8, 0x59]
        );
        assert_eq!(
            NetworkCode::from_digits(316, 1, 2).unwrap().octets,
            [0x13, 0xF6, 0x10]
        );
        assert_eq!(
            NetworkCode::from_digits(318, 9, 1).unwrap().octets,
            [0x13, 0xF8, 0xF9]
        );
        assert!(NetworkCode::from_digits(1000, 1, 1).is_err());
        assert!(NetworkCode::from_digits(318, 95, 3).is_err());
    }

    #[test]
    fn channel_ie_octets_invert_read() {
        let octets = [0x81, 0x59, 0x31];
        let read = ChannelDescriptor::read(&mut Reader::new(&octets)).unwrap();
        let params = ChannelDescriptorParams {
            channel_type: read.channel_type,
            carrier: read.carrier,
            channel_identifier: read.channel_identifier,
        };
        assert_eq!(params.octets().unwrap(), octets);
        let octets = [0x21, 0x59, 0x25];
        let read = ChannelAssignment::read(&mut Reader::new(&octets)).unwrap();
        let params = ChannelAssignmentParams {
            time_alignment: read.time_alignment,
            carrier: read.carrier,
            channel_identifier: read.channel_identifier,
        };
        assert_eq!(params.octets().unwrap(), octets);
        assert!(
            ChannelAssignmentParams {
                carrier: 4096,
                ..params
            }
            .octets()
            .is_err()
        );
    }

    #[test]
    fn tmsi_identity() {
        assert_eq!(
            MobileIdentity::from_value(&[0xF4, 0xAB, 0xCD, 0xEF, 0x12]),
            MobileIdentity::Tmsi(0xABCD_EF12)
        );
        assert!(matches!(
            MobileIdentity::from_value(&[0x09, 0x10]),
            MobileIdentity::Other {
                identity_type: 1,
                ..
            }
        ));
    }

    #[test]
    fn identity_value_inverts_from_value() {
        for value in [
            vec![0xF4, 0xAB, 0xCD, 0xEF, 0x12],
            vec![0x09, 0x10, 0x11],
            vec![],
        ] {
            let id = MobileIdentity::from_value(&value);
            assert_eq!(id.value().as_slice(), &value[..]);
            assert_eq!(MobileIdentity::from_value(id.value().as_slice()), id);
        }
    }
}
