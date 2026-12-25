//! GSM 04.08 §10.5.4.5 bearer capability octet 3 and speech-version extensions.

use serde::Serialize;

use crate::L3Error;

pub(crate) const IEI: u8 = 0x04;
const EXTENSION: u8 = 0x80;
const MAX_CONTENT_OCTETS: usize = 8;
const RADIO_CHANNEL_MASK: u8 = 0x60;
const RADIO_CHANNEL_SHIFT: u32 = 5;
const CODING_STANDARD_MASK: u8 = 0x10;
const CODING_STANDARD_SHIFT: u32 = 4;
const PACKET_MODE: u8 = 0x08;
const TRANSFER_CAPABILITY_MASK: u8 = 0x07;
const SPEECH: u8 = 0;
const UNRESTRICTED_DIGITAL: u8 = 1;
const AUDIO_3_KHZ_1: u8 = 2;
const FACSIMILE_GROUP_3: u8 = 3;
const STANDARDIZED_CODING: u8 = 0;
const OTHER_EXTENSION_CODING: u8 = 0x40;
const SPEECH_SPARE_MASK: u8 = 0x30;
const SPEECH_VERSION_MASK: u8 = 0x0F;

/// GSM 04.08 Table 10.72a. These are GSM descriptions, not iDEN codec assignments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
#[non_exhaustive]
pub enum GsmSpeechVersion {
    FullRateVersion1 = 0,
    HalfRateVersion1 = 1,
    FullRateVersion2 = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpeechVersionIndication {
    pub raw: u8,
    pub extension_complete: bool,
    pub other_extension_coding: bool,
    pub spare_bits: u8,
    pub version_code: u8,
    pub gsm_version: Option<GsmSpeechVersion>,
}

impl SpeechVersionIndication {
    fn from_octet(raw: u8) -> Self {
        let other_extension_coding = raw & OTHER_EXTENSION_CODING != 0;
        let version_code = raw & SPEECH_VERSION_MASK;
        Self {
            raw,
            extension_complete: raw & EXTENSION != 0,
            other_extension_coding,
            spare_bits: raw & SPEECH_SPARE_MASK,
            version_code,
            gsm_version: if other_extension_coding {
                None
            } else {
                match version_code {
                    0 => Some(GsmSpeechVersion::FullRateVersion1),
                    1 => Some(GsmSpeechVersion::HalfRateVersion1),
                    2 => Some(GsmSpeechVersion::FullRateVersion2),
                    _ => None,
                }
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SpeechExtensions {
    pub indications: Vec<SpeechVersionIndication>,
    pub extension_complete: bool,
    pub unparsed_octets: Vec<u8>,
}

impl SpeechExtensions {
    fn parse(octets: &[u8]) -> Self {
        let mut indications = Vec::new();
        let mut consumed = 0;
        for &raw in octets {
            let indication = SpeechVersionIndication::from_octet(raw);
            let complete = indication.extension_complete;
            indications.push(indication);
            consumed += 1;
            if complete {
                break;
            }
        }
        Self {
            extension_complete: indications
                .last()
                .is_some_and(|value| value.extension_complete),
            indications,
            unparsed_octets: octets[consumed..].to_vec(),
        }
    }

    fn has_undecoded_elements(&self) -> bool {
        !self.extension_complete
            || !self.unparsed_octets.is_empty()
            || self.indications.iter().any(|value| {
                value.other_extension_coding || value.spare_bits != 0 || value.gsm_version.is_none()
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferCapability {
    Speech,
    UnrestrictedDigital,
    Audio3Khz1,
    FacsimileGroup3,
    Other(u8),
}

/// US iDEN uses bearer octet 3 mask 0x60 for the interconnect VSELP preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum VselpPreference {
    #[serde(rename = "vselp_8000_only")]
    Vselp8000Only = 0,
    #[serde(rename = "vselp_4200_only")]
    Vselp4200Only = 1,
    #[serde(rename = "vselp_8000_preferred")]
    Vselp8000Preferred = 2,
    #[serde(rename = "vselp_4200_preferred")]
    Vselp4200Preferred = 3,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BearerCapability {
    pub radio_channel_requirement: u8,
    pub vselp_preference: Option<VselpPreference>,
    pub coding_standard: u8,
    pub packet_mode: bool,
    pub transfer_capability: TransferCapability,
    pub extension_complete: bool,
    pub octets: Vec<u8>,
    pub speech_extensions: Option<SpeechExtensions>,
}

impl BearerCapability {
    pub fn parse(octets: &[u8]) -> Result<Self, L3Error> {
        let Some(&first) = octets.first() else {
            return Err(L3Error::Truncated {
                at: 0,
                needed: 1,
                available: 0,
            });
        };
        let transfer_capability = match first & TRANSFER_CAPABILITY_MASK {
            SPEECH => TransferCapability::Speech,
            UNRESTRICTED_DIGITAL => TransferCapability::UnrestrictedDigital,
            AUDIO_3_KHZ_1 => TransferCapability::Audio3Khz1,
            FACSIMILE_GROUP_3 => TransferCapability::FacsimileGroup3,
            other => TransferCapability::Other(other),
        };
        let radio_channel_requirement = (first & RADIO_CHANNEL_MASK) >> RADIO_CHANNEL_SHIFT;
        let vselp_preference = if transfer_capability == TransferCapability::Speech
            && first & (CODING_STANDARD_MASK | PACKET_MODE) == 0
        {
            Some(match radio_channel_requirement {
                value if value == VselpPreference::Vselp8000Only as u8 => {
                    VselpPreference::Vselp8000Only
                }
                value if value == VselpPreference::Vselp4200Only as u8 => {
                    VselpPreference::Vselp4200Only
                }
                value if value == VselpPreference::Vselp8000Preferred as u8 => {
                    VselpPreference::Vselp8000Preferred
                }
                _ => VselpPreference::Vselp4200Preferred,
            })
        } else {
            None
        };
        Ok(Self {
            vselp_preference,
            radio_channel_requirement,
            coding_standard: (first & CODING_STANDARD_MASK) >> CODING_STANDARD_SHIFT,
            packet_mode: first & PACKET_MODE != 0,
            transfer_capability,
            extension_complete: first & EXTENSION != 0,
            octets: octets.to_vec(),
            speech_extensions: if first
                & (EXTENSION | CODING_STANDARD_MASK | PACKET_MODE | TRANSFER_CAPABILITY_MASK)
                == 0
            {
                Some(SpeechExtensions::parse(&octets[1..]))
            } else {
                None
            },
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        if Self::parse(&self.octets)? != *self {
            return Err(L3Error::NotEncodable {
                field: "bearer capability projections",
                value: self.octets.len() as u32,
            });
        }
        Ok(self.octets.clone())
    }

    pub fn has_undecoded_elements(&self) -> bool {
        self.octets.len() > MAX_CONTENT_OCTETS
            || self.coding_standard != STANDARDIZED_CODING
            || self.packet_mode
            || self.transfer_capability != TransferCapability::Speech
            || match &self.speech_extensions {
                Some(extensions) => extensions.has_undecoded_elements(),
                None => !self.extension_complete || self.octets.len() != 1,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iden_speech_preferences_keep_the_wire_value_and_name_the_codec() {
        for (octet, expected) in [
            (0x80, VselpPreference::Vselp8000Only),
            (0xA0, VselpPreference::Vselp4200Only),
            (0xC0, VselpPreference::Vselp8000Preferred),
            (0xE0, VselpPreference::Vselp4200Preferred),
        ] {
            let bearer = BearerCapability::parse(&[octet]).unwrap();
            assert_eq!(bearer.vselp_preference, Some(expected));
            assert_eq!(bearer.encode().unwrap(), [octet]);
        }
        for octet in [0x81, 0x88, 0x90] {
            assert!(
                BearerCapability::parse(&[octet])
                    .unwrap()
                    .vselp_preference
                    .is_none()
            );
        }
    }

    #[test]
    fn speech_capability_decodes_all_octet_three_bits() {
        let capability = BearerCapability::parse(&[0x80]).unwrap();
        assert_eq!(capability.radio_channel_requirement, 0);
        assert_eq!(capability.coding_standard, 0);
        assert!(!capability.packet_mode);
        assert_eq!(capability.transfer_capability, TransferCapability::Speech);
        assert!(capability.extension_complete);
        assert!(!capability.has_undecoded_elements());
    }

    #[test]
    fn extra_or_reserved_bearer_fields_are_retained_without_claiming_full_decode() {
        for octets in [
            vec![0],
            vec![0x60, 2],
            vec![0x80, 0xAA],
            vec![0x90],
            vec![0x88],
            vec![0x81],
        ] {
            let capability = BearerCapability::parse(&octets).unwrap();
            assert!(capability.has_undecoded_elements());
            assert_eq!(capability.octets, octets);
        }
        let capability = BearerCapability::parse(&[0xF3]).unwrap();
        assert_eq!(capability.radio_channel_requirement, 3);
        assert_eq!(capability.coding_standard, 1);
        assert_eq!(
            capability.transfer_capability,
            TransferCapability::FacsimileGroup3
        );
        assert!(BearerCapability::parse(&[]).is_err());
    }
    #[test]
    fn speech_extensions_preserve_preference_order_and_stop_at_the_extension_end_bit() {
        let raw = [0x20, 0x01, 0x00, 0x82];
        let capability = BearerCapability::parse(&raw).unwrap();
        let extensions = capability.speech_extensions.as_ref().unwrap();
        assert!(extensions.extension_complete);
        assert!(extensions.unparsed_octets.is_empty());
        assert_eq!(
            extensions
                .indications
                .iter()
                .map(|value| value.gsm_version)
                .collect::<Vec<_>>(),
            [
                Some(GsmSpeechVersion::HalfRateVersion1),
                Some(GsmSpeechVersion::FullRateVersion1),
                Some(GsmSpeechVersion::FullRateVersion2),
            ]
        );
        assert!(!capability.has_undecoded_elements());
        assert_eq!(capability.encode().unwrap(), raw);
        let extra = BearerCapability::parse(&[0x20, 0x80, 0x82]).unwrap();
        let extensions = extra.speech_extensions.as_ref().unwrap();
        assert_eq!(extensions.indications.len(), 1);
        assert_eq!(extensions.unparsed_octets, [0x82]);
        assert!(extra.has_undecoded_elements());
    }

    #[test]
    fn speech_extension_octets_retain_every_coding_spare_and_reserved_version_value() {
        for raw in 0..=u8::MAX {
            let capability = BearerCapability::parse(&[0x20, raw]).unwrap();
            let extensions = capability.speech_extensions.as_ref().unwrap();
            let indication = &extensions.indications[0];
            assert_eq!(indication.raw, raw);
            assert_eq!(indication.extension_complete, raw & 0x80 != 0);
            assert_eq!(indication.other_extension_coding, raw & 0x40 != 0);
            assert_eq!(indication.spare_bits, raw & 0x30);
            assert_eq!(indication.version_code, raw & 0x0F);
            assert_eq!(
                indication.gsm_version.is_some(),
                raw & 0x40 == 0 && raw & 0x0F <= 2
            );
            assert_eq!(
                capability.has_undecoded_elements(),
                !matches!(raw, 0x80..=0x82)
            );
            assert_eq!(capability.encode().unwrap(), [0x20, raw]);
        }
        for first in 0..=u8::MAX {
            let capability = BearerCapability::parse(&[first, 0x80]).unwrap();
            assert_eq!(capability.speech_extensions.is_some(), first & 0x9F == 0);
            assert_eq!(capability.encode().unwrap(), [first, 0x80]);
        }
        for raw in [
            vec![0x20],
            vec![0x20, 0],
            vec![0x20, 0xC0],
            vec![0x20, 0x83],
            vec![0x20, 0xB0],
            vec![0x20, 0x80, 0],
            vec![0xA0, 0x80],
            vec![0x30, 0x80],
            vec![0x28, 0x80],
            vec![0x21, 0x80],
            vec![0x20, 0, 0, 0, 0, 0, 0, 0, 0x80],
        ] {
            let capability = BearerCapability::parse(&raw).unwrap();
            assert!(capability.has_undecoded_elements());
            assert_eq!(capability.encode().unwrap(), raw);
        }
    }

    #[test]
    fn bearer_encoders_reject_inconsistent_base_and_speech_projections() {
        use crate::call_control::{CallControl, CallControlIe, CallControlKind};
        use crate::dcch::{Setup, SetupIe};
        let mut capability = BearerCapability::parse(&[0x20, 0x82]).unwrap();
        capability.speech_extensions.as_mut().unwrap().indications[0].gsm_version =
            Some(GsmSpeechVersion::HalfRateVersion1);
        assert!(capability.encode().is_err());
        assert!(
            CallControl {
                kind: CallControlKind::CallConfirmed,
                ies: vec![CallControlIe::BearerCapability(capability.clone())]
            }
            .encode(0, false)
            .is_err()
        );
        assert!(
            Setup {
                ies: vec![SetupIe::BearerCapability(capability)]
            }
            .encode(0)
            .is_err()
        );
        let mut capability = BearerCapability::parse(&[0x80]).unwrap();
        capability.radio_channel_requirement = 1;
        assert!(capability.encode().is_err());
    }

    #[test]
    fn bearer_speech_extensions_reencode_through_setup_and_other_call_messages() {
        use crate::{DcchL3Body, DcchL3Message};
        for bytes in [vec![0x20, 0x01, 0x82], vec![0], vec![0x20, 0xC0, 0xF1]] {
            for ti in 0..=15 {
                for sequence in [false, true] {
                    for message_type in [5, 8] {
                        let mut raw = vec![
                            ti << 4 | 3,
                            message_type | if sequence { 0x40 } else { 0 },
                            4,
                            bytes.len() as u8,
                        ];
                        raw.extend_from_slice(&bytes);
                        let parsed = DcchL3Message::parse(&raw).unwrap();
                        let encoded = match parsed.body {
                            DcchL3Body::Setup(setup) => {
                                setup.encode_with_sequence(ti, sequence).unwrap()
                            }
                            DcchL3Body::CallControl(call) => call.encode(ti, sequence).unwrap(),
                            _ => panic!("call message expected"),
                        };
                        assert_eq!(encoded, raw);
                    }
                }
            }
        }
    }
}
