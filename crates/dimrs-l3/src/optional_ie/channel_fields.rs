//! STD-32 Tables 4.5.3.6-33–36 define channel assignment and description fields.

use dimrs_l2::Channel;

use crate::L3Error;
use crate::ie::{CHANNEL_IE_OCTETS, ChannelAssignment, ChannelDescriptor, ChannelType, Reader};

const MAX_CHANNELS: usize = u8::MAX as usize / CHANNEL_IE_OCTETS;

fn channel_is_defined(channel: Option<Channel>) -> bool {
    channel.is_some_and(|channel| channel.interleave != 0 && channel.offset < channel.interleave)
}

pub(super) fn assignment_has_undecoded_elements(value: &ChannelAssignment) -> bool {
    !channel_is_defined(value.channel)
}

pub(super) fn description_has_undecoded_elements(value: &ChannelDescriptor) -> bool {
    matches!(value.channel_type, ChannelType::Other(_)) || !channel_is_defined(value.channel)
}

pub(super) fn read_list(value: &[u8]) -> Result<Vec<ChannelDescriptor>, L3Error> {
    if !value.len().is_multiple_of(CHANNEL_IE_OCTETS) {
        return Err(L3Error::NotEncodable {
            field: "channel description list length",
            value: value.len() as u32,
        });
    }
    let mut reader = Reader::new(value);
    let mut channels = Vec::new();
    while !reader.rest().is_empty() {
        channels.push(ChannelDescriptor::read(&mut reader)?);
    }
    Ok(channels)
}

pub(super) fn encode_list(channels: &[ChannelDescriptor]) -> Result<Vec<u8>, L3Error> {
    if channels.len() > MAX_CHANNELS {
        return Err(L3Error::NotEncodable {
            field: "channel description count",
            value: u32::try_from(channels.len()).unwrap_or(u32::MAX),
        });
    }
    let mut out = Vec::with_capacity(channels.len() * CHANNEL_IE_OCTETS);
    for channel in channels {
        out.extend(channel.octets()?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optional_ie::{OptionalIe, read_optional_ies};

    fn encoded(value: &OptionalIe) -> Vec<u8> {
        let mut out = Vec::new();
        value.push_to(&mut out).unwrap();
        out
    }

    #[test]
    fn tagged_channel_fields_have_fixed_or_three_octet_list_entries_and_preserve_order() {
        let raw = [
            0x50, 0xA3, 0x14, 0x61, 0x64, 0x43, 0x14, 0x61, 0x65, 6, 0x13, 0x14, 0x10, 0x93, 0x14,
            0x23, 0x72, 9, 0,
        ];
        let mut reader = Reader::new(&raw);
        let values = read_optional_ies(&mut reader).unwrap();
        assert_eq!(values.len(), 4);
        let OptionalIe::ChannelAssignment(assignment) = &values[0] else {
            panic!("assignment")
        };
        assert_eq!(
            (
                assignment.time_alignment,
                assignment.carrier,
                assignment.channel_identifier
            ),
            (10, 788, 0x61)
        );
        assert_eq!(
            assignment.channel,
            Some(Channel {
                interleave: 12,
                offset: 1
            })
        );
        let OptionalIe::ChannelDescription(description) = &values[1] else {
            panic!("description")
        };
        assert_eq!(
            (
                description.channel_type,
                description.carrier,
                description.channel_identifier
            ),
            (ChannelType::Dcch, 788, 0x61)
        );
        let OptionalIe::ChannelDescriptionList { channels } = &values[2] else {
            panic!("list")
        };
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].channel_type, ChannelType::Pcch);
        assert_eq!(channels[1].channel_type, ChannelType::TchMultiUser);
        assert_eq!(
            channels[1].channel,
            Some(Channel {
                interleave: 6,
                offset: 3
            })
        );
        assert!(values.iter().all(|value| !value.has_undecoded_elements()));
        assert_eq!(
            values.iter().flat_map(encoded).collect::<Vec<_>>(),
            raw[..raw.len() - 1]
        );
        assert_eq!(reader.rest(), &[0]);
    }

    #[test]
    fn channel_fields_retain_unknown_types_identifiers_and_invalid_offsets_as_partial() {
        for raw in [
            vec![0x50, 3, 0x14, 0x0F],
            vec![0x50, 3, 0x14, 0xFF],
            vec![0x64, 0xF3, 0x14, 0x61],
            vec![0x64, 0x43, 0x14, 0x0F],
            vec![0x65, 6, 0x43, 0x14, 0x61, 0xF3, 0x14, 0x61],
        ] {
            let values = read_optional_ies(&mut Reader::new(&raw)).unwrap();
            assert!(values[0].has_undecoded_elements());
            assert_eq!(encoded(&values[0]), raw);
        }
        for kind in [0x50, 0x64] {
            for length in 0..3 {
                let mut raw = vec![kind];
                raw.extend(vec![0; length]);
                assert!(read_optional_ies(&mut Reader::new(&raw)).is_err());
            }
        }
        for raw in [
            vec![0x65],
            vec![0x65, 3, 0, 0],
            vec![0x65, 1, 0],
            vec![0x65, 2, 0, 0],
        ] {
            assert!(read_optional_ies(&mut Reader::new(&raw)).is_err());
        }
    }

    #[test]
    fn channel_lists_are_bounded_and_shared_encoders_reject_inconsistent_projections() {
        let description = ChannelDescriptor::read(&mut Reader::new(&[0x43, 0x14, 0x61])).unwrap();
        for count in [0, 1, 85, 86] {
            let value = OptionalIe::ChannelDescriptionList {
                channels: vec![description; count],
            };
            let mut raw = Vec::new();
            if count > 85 {
                assert!(value.push_to(&mut raw).is_err());
            } else {
                value.push_to(&mut raw).unwrap();
                assert_eq!(read_optional_ies(&mut Reader::new(&raw)).unwrap(), [value]);
            }
        }
        let mut assignment =
            ChannelAssignment::read(&mut Reader::new(&[0xA3, 0x14, 0x61])).unwrap();
        assignment.channel = None;
        assert!(assignment.octets().is_err());
        assignment = ChannelAssignment::read(&mut Reader::new(&[0xA3, 0x14, 0x61])).unwrap();
        assignment.time_alignment = 16;
        assert!(assignment.octets().is_err());
        assignment.time_alignment = 0;
        assignment.carrier = 0x1000;
        assert!(assignment.octets().is_err());
        let mut inconsistent = description;
        inconsistent.channel_type = ChannelType::Other(4);
        assert!(inconsistent.octets().is_err());
    }

    #[test]
    fn all_assignment_header_bytes_and_identifier_codes_round_trip_without_masking() {
        for first in 0..=u8::MAX {
            for identifier in 0..=u8::MAX {
                let raw = [first, 0x5A, identifier];
                let assignment = ChannelAssignment::read(&mut Reader::new(&raw)).unwrap();
                assert_eq!(assignment.octets().unwrap(), raw);
                let description = ChannelDescriptor::read(&mut Reader::new(&raw)).unwrap();
                assert_eq!(description.octets().unwrap(), raw);
            }
        }
    }
}
