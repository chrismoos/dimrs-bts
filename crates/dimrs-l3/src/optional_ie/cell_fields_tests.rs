use super::*;

const BASIC: [u8; CELL_BASIC_OCTETS] = [0xD3, 0xA4, 0x60, 0x70, 0x43, 0x14];
const ACCESS: [u8; CELL_ACCESS_OCTETS] = [0x7D, 0x12, 0x09, 0x40, 0x9C, 0x0C, 0, 1, 1, 0x42];

fn encoded(value: &OptionalIe) -> Result<Vec<u8>, L3Error> {
    let mut out = Vec::new();
    value.push_to(&mut out)?;
    Ok(out)
}

#[test]
fn tagged_cell_parameters_use_fixed_lengths_and_retain_undefined_fields_and_next_ie() {
    let mut raw = vec![0x61];
    raw.extend(BASIC);
    raw.push(0x60);
    raw.extend(ACCESS);
    raw.extend([0x72, 9, 0]);
    let mut reader = Reader::new(&raw);
    let parsed = read_optional_ies(&mut reader).unwrap();
    assert_eq!(parsed.len(), 3);
    let OptionalIe::CellBasic(basic) = &parsed[0] else {
        panic!("basic")
    };
    assert_eq!(
        (basic.color_code, basic.pcch_carrier, basic.dtx_period),
        (4, 788, 4)
    );
    assert_eq!(
        (
            basic.ms_fail_window,
            basic.ms_fail_threshold,
            basic.serving_window
        ),
        (12, 0, 28)
    );
    assert_eq!(basic.option_octet, 0xD3);
    let OptionalIe::CellAccess(access) = &parsed[1] else {
        panic!("access")
    };
    assert_eq!(
        (
            access.max_tx,
            access.fixed_wait_time_ms,
            access.initial_rtx_time_ms,
            access.max_rtx_time_ms
        ),
        (8, 390, 60, 1920)
    );
    assert_eq!(
        (access.pa_nsub, access.act, access.att, access.re),
        (9, true, true, false)
    );
    assert_eq!(
        (
            access.t3206_h,
            access.t3212_h,
            access.t3130_s,
            access.t3132_s
        ),
        (1, 10, 20, 12)
    );
    assert!(access.access_class_option_bit());
    assert_eq!(access.barred_classes().collect::<Vec<_>>(), [11]);
    assert_eq!(access.barred_access_classes, 0x0C00);
    assert_eq!(access.octets().unwrap(), ACCESS);
    assert!(parsed[0].has_undecoded_elements());
    assert!(parsed[1].has_undecoded_elements());
    assert_eq!(
        parsed
            .iter()
            .flat_map(|value| encoded(value).unwrap())
            .collect::<Vec<_>>(),
        raw[..raw.len() - 1]
    );
    assert_eq!(reader.rest(), &[0]);
}

#[test]
fn every_cell_parameter_value_octet_round_trips_without_changing_spare_or_option_bits() {
    for position in 0..CELL_BASIC_OCTETS {
        for octet in 0..=u8::MAX {
            let mut value = BASIC;
            value[position] = octet;
            let parsed = CellBasicParameters::from_octets(value);
            assert_eq!(parsed.octets().unwrap(), value);
            let field = OptionalIe::CellBasic(parsed);
            let wire = encoded(&field).unwrap();
            assert_eq!(read_optional_ies(&mut Reader::new(&wire)).unwrap(), [field]);
        }
    }
    for position in 0..CELL_ACCESS_OCTETS {
        for octet in 0..=u8::MAX {
            let mut value = ACCESS;
            value[position] = octet;
            let parsed = CellAccessParameters::from_octets(value);
            assert_eq!(parsed.octets().unwrap(), value);
            let field = OptionalIe::CellAccess(parsed);
            let wire = encoded(&field).unwrap();
            assert_eq!(read_optional_ies(&mut Reader::new(&wire)).unwrap(), [field]);
        }
    }
}

#[test]
fn cell_parameter_truncations_and_unencodable_units_are_rejected() {
    for (iei, value) in [(0x60, ACCESS.as_slice()), (0x61, BASIC.as_slice())] {
        for length in 0..value.len() {
            let mut raw = vec![iei];
            raw.extend(&value[..length]);
            assert!(read_optional_ies(&mut Reader::new(&raw)).is_err());
        }
    }
    let mut basic = CellBasicParameters::from_octets(BASIC);
    basic.ms_fail_window = 3;
    assert!(encoded(&OptionalIe::CellBasic(basic)).is_err());
    let mut access = CellAccessParameters::from_octets(ACCESS);
    access.fixed_wait_time_ms = 1;
    assert!(access.octets().is_err());
    access = CellAccessParameters::from_octets(ACCESS);
    access.t3130_s = 0;
    assert!(access.octets().is_err());
    access = CellAccessParameters::from_octets(ACCESS);
    access.pa_nsub = 16;
    assert!(access.octets().is_err());
}

#[test]
fn option_bit_in_access_class_slot_ten_is_not_reported_as_a_barred_class() {
    for mask in [
        0,
        1 << 9,
        1 << 10,
        1 << 11,
        (1 << 9) | (1 << 10) | (1 << 11),
        u16::MAX,
    ] {
        let mut raw = ACCESS;
        raw[5..7].copy_from_slice(&mask.to_be_bytes());
        let parsed = CellAccessParameters::from_octets(raw);
        assert!(!parsed.barred_classes().any(|class| class == 10));
        assert_eq!(parsed.access_class_option_bit(), mask & (1 << 10) != 0);
        assert_eq!(parsed.octets().unwrap(), raw);
    }
}
