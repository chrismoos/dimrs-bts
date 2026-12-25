//! STD-32 Tables 4.5.2.1-3 and 4.5.3.6-34 define the Assignment Command channel.

use serde::Serialize;

use super::AssignmentCommand;
use crate::ie::ChannelDescriptor;

#[derive(Serialize)]
pub(super) struct AssignmentCommandDetails {
    channel_type: u8,
    carrier: u16,
    channel_identifier: u8,
    #[serde(serialize_with = "crate::hex::serialize")]
    option: Vec<u8>,
    channel_descriptor: Option<ChannelDescriptor>,
}

impl From<AssignmentCommand> for AssignmentCommandDetails {
    fn from(value: AssignmentCommand) -> Self {
        let channel_descriptor = value.channel_descriptor().ok();
        Self {
            channel_type: value.channel_type,
            carrier: value.carrier,
            channel_identifier: value.channel_identifier,
            option: value.option,
            channel_descriptor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DcchL3Body, DcchL3Message};

    #[test]
    fn assignment_channels_are_projected_but_untagged_options_stay_opaque() {
        for (header, identifier, option, partial) in [
            (0x43, 0x61, vec![], false),
            (0xF3, 0x61, vec![], true),
            (0x43, 0x0F, vec![], true),
            (0x43, 0x61, vec![0x72, 9], true),
        ] {
            let mut raw = vec![6, 0x2E, header, 0x14, identifier];
            raw.extend(&option);
            let parsed = DcchL3Message::parse(&raw).unwrap();
            let DcchL3Body::AssignmentCommand(command) = parsed.body else {
                panic!("assignment")
            };
            assert_eq!(command.has_undecoded_elements(), partial);
            assert_eq!(command.encode().unwrap(), raw);
            let descriptor = command.channel_descriptor().unwrap();
            assert_eq!(descriptor.carrier, 788);
            assert_eq!(descriptor.channel_identifier, identifier);
            let details = serde_json::to_value(&command).unwrap();
            assert_eq!(details["channel_type"], header >> 4);
            assert_eq!(details["channel_descriptor"]["carrier"], 788);
            assert!(details.get("optional_fields").is_none());
            assert_eq!(command.option, option);
        }
        let command = AssignmentCommand {
            channel_type: 16,
            carrier: 788,
            channel_identifier: 0x61,
            option: vec![],
        };
        assert!(command.has_undecoded_elements());
        assert!(command.channel_descriptor().is_err());
        assert!(command.encode().is_err());
    }
}
