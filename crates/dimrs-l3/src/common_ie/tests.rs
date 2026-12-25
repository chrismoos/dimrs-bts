use super::*;
use crate::optional_ie::{OptionalIe, read_optional_ies};

fn fixtures() -> Vec<Vec<u8>> {
    vec![
        vec![0x11, 0x13, 0xF6, 0x10, 0, 50, 0, 48],
        vec![0x12, 1, 2, 3, 4, 5],
        vec![0x13, 0x13, 0xF6, 0x10, 0, 50],
        vec![0x15, 0x28, 0, 1],
        vec![0x16, 0x12, 0x34, 0x56],
        vec![0x17, 2, 4, 0x12],
        vec![0x18, 3],
        vec![0x19, 4, 0, 5, 0xFF, 0xFF],
        vec![0x1F, 1, 3],
    ]
}

#[test]
fn all_common_ies_decode_in_rr_with_fixed_and_variable_boundaries_in_wire_order() {
    let mut raw = fixtures().concat();
    raw.extend([0x55, 1, 0x72, 9, 0]);
    let mut reader = Reader::new(&raw);
    let fields = read_optional_ies(&mut reader).unwrap();
    assert_eq!(fields.len(), 11);
    for (field, raw) in fields.iter().zip(fixtures()) {
        let OptionalIe::Common(value) = field else {
            panic!("common IE")
        };
        assert_eq!(value.iei(), raw[0]);
        assert_eq!(value.encode().unwrap(), raw);
        assert!(!value.has_undecoded_elements());
        let mm = wire::parse(&raw).unwrap();
        assert_eq!(value.clone().into_mm(), mm[0]);
    }
    let OptionalIe::Common(CommonIe::FleetMemberId(fleet)) = &fields[1] else {
        panic!("fleet")
    };
    assert_eq!((fleet.fleet_member_id, fleet.extension), (0x010203, 0x0405));
    let OptionalIe::Common(CommonIe::MobileIdentity { identity }) = &fields[5] else {
        panic!("mobile identity")
    };
    assert_eq!(identity.tmsi(), Some(0x12));
    let OptionalIe::Common(CommonIe::ServiceProviderId { provider_codes }) = &fields[7] else {
        panic!("provider list")
    };
    assert_eq!(provider_codes, &[5, 0xFFFF]);
    assert_eq!(reader.rest(), &[0]);
    let mut encoded = Vec::new();
    for field in fields {
        field.push_to(&mut encoded).unwrap();
    }
    assert_eq!(encoded, raw[..raw.len() - 1]);
}

#[test]
fn common_parser_rejects_mm_specific_namespaces_and_multiple_ies() {
    for iei in 0..=u8::MAX {
        if !is_common(iei) {
            assert!(CommonIe::parse(&[iei, 0]).is_err());
        }
    }
    for raw in [
        vec![],
        vec![0x61, 0],
        vec![0xC1],
        vec![0xE2],
        vec![0x54, 1, 0],
        vec![0x18, 3, 0x18, 3],
    ] {
        assert!(CommonIe::parse(&raw).is_err());
    }
    for octets in [
        vec![],
        vec![0xC1],
        vec![0xE2],
        vec![0x61, 0],
        vec![0x18, 3],
        vec![0x18, 3, 0x18, 3],
    ] {
        assert!(CommonIe::Opaque { octets }.encode().is_err());
    }
}

#[test]
fn common_unknown_values_preserve_exact_ie_bytes_and_partial_status() {
    for raw in [
        vec![0x11, 0x13, 0xF6, 0xAA, 0, 50, 0, 48],
        vec![0x17, 4, 0xFD, 1, 2, 3],
        vec![0x18, 0x23],
        vec![0x1F, 0],
        vec![0x1F, 4, 3, 9, 0x80, 0],
        vec![0x1F, 3, 3, 9, 0x80],
    ] {
        let field = CommonIe::parse(&raw).unwrap();
        assert!(field.has_undecoded_elements());
        assert_eq!(field.encode().unwrap(), raw);
        let mut combined = raw.clone();
        combined.extend([0x55, 1]);
        let fields = read_optional_ies(&mut Reader::new(&combined)).unwrap();
        assert_eq!(fields.len(), 2);
        assert!(fields[0].has_undecoded_elements());
        assert!(matches!(
            &fields[1],
            OptionalIe::GroupCallModifier { modifier: 1 }
        ));
    }
}

#[test]
fn common_truncations_and_odd_provider_lengths_are_rejected() {
    for raw in fixtures() {
        for length in 0..raw.len() {
            assert!(CommonIe::parse(&raw[..length]).is_err());
        }
    }
    assert!(CommonIe::parse(&[0x19, 1, 0]).is_err());
    let invalid = CommonIe::GroupId {
        group_id: 0x1000000,
    };
    assert!(invalid.encode().is_err());
    let invalid = CommonIe::ServiceProviderId {
        provider_codes: vec![1; 128],
    };
    assert!(invalid.encode().is_err());
}
