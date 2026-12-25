use super::*;

fn encode(fields: &[OptionalIe]) -> Vec<u8> {
    let mut out = Vec::new();
    for field in fields {
        field.push_to(&mut out).unwrap();
    }
    out
}

#[test]
fn all_high_bit_options_are_one_octet_without_inheriting_mm_meanings() {
    for iei in 0x80..=u8::MAX {
        let raw = [iei, 0x72, 9];
        let fields = read_optional_ies(&mut Reader::new(&raw)).unwrap();
        assert_eq!(
            fields,
            [
                OptionalIe::Unknown {
                    iei,
                    value: Vec::new()
                },
                OptionalIe::ServiceAreaId { value: 9 }
            ]
        );
        assert!(fields[0].has_undecoded_elements());
        assert_eq!(encode(&fields), raw);
        assert!(
            OptionalIe::Unknown {
                iei,
                value: vec![1]
            }
            .push_to(&mut Vec::new())
            .is_err()
        );
    }
}

#[test]
fn unknown_low_bit_tlv_payloads_keep_embedded_tags_opaque() {
    let raw = [0x42, 4, 0xC1, 0x6F, 0x72, 9, 0x72, 8];
    let fields = read_optional_ies(&mut Reader::new(&raw)).unwrap();
    assert_eq!(
        fields,
        [
            OptionalIe::Unknown {
                iei: 0x42,
                value: vec![0xC1, 0x6F, 0x72, 9]
            },
            OptionalIe::ServiceAreaId { value: 8 }
        ]
    );
    assert_eq!(encode(&fields), raw);
}

#[test]
fn unresolved_random_reference_never_turns_reference_bytes_into_a_clock_or_following_fields() {
    for tail in [
        vec![0x6F],
        vec![0x6F, 0x12, 0x34, 0x72, 9],
        vec![0x6F, 0x12, 0x34, 0x56, 0x72, 9],
        vec![0x6F, 0, 0x6D, 0xA1, 0x1C, 0x31, 5, 0x72, 8, 0, 0xFF],
    ] {
        let mut raw = vec![0x72, 9];
        raw.extend(&tail);
        let mut reader = Reader::new(&raw);
        let fields = read_optional_ies(&mut reader).unwrap();
        assert_eq!(
            fields,
            [
                OptionalIe::ServiceAreaId { value: 9 },
                OptionalIe::OpaqueTail { octets: tail }
            ]
        );
        assert!(fields[1].has_undecoded_elements());
        assert!(reader.rest().is_empty());
        assert_eq!(encode(&fields), raw);
    }
    let raw = [0, 0x6F, 1, 2, 3];
    let mut reader = Reader::new(&raw);
    assert!(read_optional_ies(&mut reader).unwrap().is_empty());
    assert_eq!(reader.rest(), raw);
    assert!(
        OptionalIe::Unknown {
            iei: 0x6F,
            value: vec![1, 2, 3]
        }
        .push_to(&mut Vec::new())
        .is_err()
    );
    for octets in [vec![], vec![0x72, 9], vec![0xC1]] {
        assert!(
            OptionalIe::OpaqueTail { octets }
                .push_to(&mut Vec::new())
                .is_err()
        );
    }
}

#[test]
fn opaque_optional_tail_must_remain_final_in_an_encoded_broadcast() {
    let mut raw = vec![6, 0x19, 0, 0, 0, 0];
    raw.extend([0; 6]);
    raw.extend([0; 10]);
    let mut params = crate::SystemInformation1::parse(&raw).unwrap().params();
    params.optional_ies = vec![OptionalIe::OpaqueTail {
        octets: vec![0x6F, 0, 0x6D, 0xA1, 0x1C, 0x31, 5],
    }];
    let encoded = params.encode().unwrap();
    let parsed = crate::SystemInformation1::parse(&encoded).unwrap();
    assert_eq!(parsed.encode().unwrap(), encoded);
    assert!(matches!(
        &parsed.optional_ies[0],
        OptionalIe::OpaqueTail { .. }
    ));
    params
        .optional_ies
        .push(OptionalIe::ServiceAreaId { value: 9 });
    assert!(params.encode().is_err());
}
