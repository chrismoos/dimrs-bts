use super::*;
use crate::{DcchL3Body, DcchL3Message};

#[test]
fn classmark_encodes_all_bytes_and_rejects_inconsistent_fields() {
    for raw in 0..=u8::MAX {
        assert_eq!(MobileClassmark::from_octet(raw).octet().unwrap(), raw);
    }
    for field in ["revision", "power", "reserved", "projection"] {
        let mut value = MobileClassmark::from_octet(3);
        match field {
            "revision" => value.revision_level = 8,
            "power" => value.rf_power_capability = 8,
            "reserved" => value.reserved_bits = 1,
            _ => value.max_tx_milliwatts = None,
        }
        assert!(value.octet().is_err());
    }
}

#[test]
fn detach_reencodes_all_classmarks_and_identity_encodings_without_interpreting_extensions() {
    let identities = [
        vec![0xF4, 0x70, 0, 0, 1],
        vec![0x04, 1],
        vec![0xA4, 0x80, 1],
        vec![0xF5, 0x12, 0x34, 0x56],
        MobileIdentity::Imsi("316010123450001".into())
            .encode()
            .unwrap(),
        MobileIdentity::Imei("123456789012345".into())
            .encode()
            .unwrap(),
    ];
    for classmark in 0..=u8::MAX {
        for identity in &identities {
            for sequence in [false, true] {
                for tail in [vec![], vec![0, 0x17, 5, 0xF4, 1, 2, 3, 4]] {
                    let mut raw = vec![
                        5,
                        if sequence { 0x41 } else { 1 },
                        classmark,
                        identity.len() as u8,
                    ];
                    raw.extend(identity);
                    raw.extend(&tail);
                    let parsed = ImsiDetachIndication::parse_with_trailing(&raw).unwrap();
                    assert_eq!(parsed.classmark.octet().unwrap(), classmark);
                    assert_eq!(parsed.trailing, tail);
                    assert_eq!(
                        parsed.has_undecoded_elements(),
                        classmark > 5 || !tail.is_empty()
                    );
                    assert_eq!(parsed.encode(sequence).unwrap(), raw);
                    assert_eq!(ImsiDetachIndication::parse(&raw).is_ok(), tail.is_empty());
                    let message = DcchL3Message::parse(&raw).unwrap();
                    assert!(matches!(message.body, DcchL3Body::ImsiDetachIndication(_)));
                    assert_eq!(message.encode_mm(sequence).unwrap().unwrap(), raw);
                }
            }
        }
    }
}

#[test]
fn detach_checks_namespace_truncation_and_header_reencoding() {
    let raw = [5, 1, 3, 5, 0xF4, 0x70, 0, 0, 1];
    for length in 0..raw.len() {
        assert!(ImsiDetachIndication::parse_with_trailing(&raw[..length]).is_err());
    }
    for kind in [0x81, 0xC1, 2] {
        let mut invalid = raw;
        invalid[1] = kind;
        assert!(ImsiDetachIndication::parse_with_trailing(&invalid).is_err());
    }
    let mut invalid = raw;
    invalid[0] = 6;
    assert!(ImsiDetachIndication::parse_with_trailing(&invalid).is_err());
    for skip in 0..16 {
        for sequence in [false, true] {
            let mut value = raw;
            value[0] = (skip << 4) | 5;
            if sequence {
                value[1] |= 0x40;
            }
            let message = DcchL3Message::parse(&value).unwrap();
            assert_eq!(message.encode_mm(sequence).unwrap().unwrap(), value);
        }
    }
}
