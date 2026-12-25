use super::*;

#[test]
fn individual_headers_preserve_every_spare_nibble_and_binary_value_octet() {
    for spare in 0..=NIBBLE_MASK {
        let header = spare << NIBBLE_BITS | ID_INDIVIDUAL;
        for value in [0, 1, 0x123456, ID_MAX] {
            let mut octets = vec![header];
            octets.extend(&value.to_be_bytes()[1..]);
            let identity = MobileIdentity::parse(&octets).unwrap();
            assert_eq!(identity.individual_id(), Some(value));
            assert_eq!(identity.encode().unwrap(), octets);
            assert_eq!(
                matches!(identity, MobileIdentity::Individual(_)),
                spare == 0
            );
            for us_format in [false, true] {
                let request = DispatchRequest {
                    us_format,
                    classmark1: 5,
                    classmark: MobileClassmark::from_octet(5),
                    identity: identity.clone(),
                    options: Vec::new(),
                };
                for sequence in [false, true] {
                    let raw = request.encode(sequence).unwrap();
                    assert_eq!(DispatchRequest::parse(&raw).unwrap(), request);
                    let raw = encode_identity_response(&identity, sequence).unwrap();
                    assert_eq!(identity_response(&raw).unwrap(), identity);
                }
            }
            let mut optional = vec![IE_MOBILE_IDENTITY, octets.len() as u8];
            optional.extend(&octets);
            optional.extend([IE_GROUP_ID, 1, 2, 3]);
            let parsed = crate::mm_optional::parse(&optional).unwrap();
            assert!(
                matches!(&parsed[0], crate::mm_optional::MmOptionalIe::MobileIdentity(decoded) if decoded == &identity)
            );
            assert!(!parsed[0].has_undecoded_elements());
            assert_eq!(
                parsed
                    .iter()
                    .flat_map(|element| element.encode().unwrap())
                    .collect::<Vec<_>>(),
                optional
            );
            let accept = RegistrationControl::LocationUpdateAccept {
                network: NetworkCode::from_octets([0x13, 0xF6, 0x10]),
                location_area: 50,
                identity: Some(identity.clone()),
                trailing: Vec::new(),
            };
            let raw = accept.encode(LOCATION_UPDATE_ACCEPT).unwrap();
            assert_eq!(RegistrationControl::parse(&raw).unwrap(), accept);
        }
    }
}

#[test]
fn individual_encoding_rejects_invalid_bit_lengths_and_contradictory_fields() {
    for spare in 0..=NIBBLE_MASK {
        let header = spare << NIBBLE_BITS | ID_INDIVIDUAL;
        assert!(MobileIdentity::parse(&[header | ID_ODD, 1, 2, 3]).is_err());
        for count in [0, 1, 2, 4] {
            let mut raw = vec![header];
            raw.extend(vec![0; count]);
            assert!(MobileIdentity::parse(&raw).is_err());
        }
    }
    for (individual_id, octets) in [
        (2, vec![0xF5, 0, 0, 1]),
        (1, vec![0xFD, 0, 0, 1]),
        (1, vec![0xF5, 0, 1]),
        (1, vec![5, 0, 0, 1]),
        (ID_MAX + 1, vec![0xF5, 0, 0, 1]),
    ] {
        assert!(
            MobileIdentity::IndividualEncoded {
                individual_id,
                octets
            }
            .encode()
            .is_err()
        );
    }
    assert!(MobileIdentity::Individual(ID_MAX + 1).encode().is_err());
}
