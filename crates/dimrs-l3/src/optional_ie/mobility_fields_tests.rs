use super::*;

fn encode(value: &OptionalIe) -> Result<Vec<u8>, L3Error> {
    let mut out = Vec::new();
    value.push_to(&mut out)?;
    Ok(out)
}

#[test]
fn reselection_and_reconnection_read_the_high_nibble_and_preserve_spare_bits() {
    let raw = [0x63, 0x2A, 0x86, 0x67, 0x3B, 0x86];
    let values = read_optional_ies(&mut Reader::new(&raw)).unwrap();
    assert_eq!(
        values,
        [
            OptionalIe::CellReselection(CellReselectionParameters {
                measurement_period: 2,
                spare_bits: 10,
                cinr_threshold_db: 22,
                cinr_hysteresis_db: 6
            }),
            OptionalIe::CellReconnection(CellReconnectionParameters {
                cinr_low_db: 17,
                spare_bits: 11,
                cinr_threshold_db: 22,
                cinr_hysteresis_db: 6
            })
        ]
    );
    assert!(values.iter().all(|value| !value.has_undecoded_elements()));
    assert_eq!(
        values
            .iter()
            .flat_map(|value| encode(value).unwrap())
            .collect::<Vec<_>>(),
        raw
    );
}

#[test]
fn every_mobility_parameter_octet_pair_round_trips_without_normalizing_received_data() {
    for first in 0..=u8::MAX {
        for second in 0..=u8::MAX {
            for kind in [0x62, 0x63, 0x67] {
                let raw = [kind, first, second];
                let value = read_optional_ies(&mut Reader::new(&raw)).unwrap().remove(0);
                assert_eq!(encode(&value).unwrap(), raw);
                assert_eq!(
                    value.has_undecoded_elements(),
                    kind == 0x62 && first >> 4 > 5
                );
            }
        }
    }
}

#[test]
fn mobility_encoders_reject_values_that_do_not_fit_their_coded_nibbles() {
    let mut reselection = CellReselectionParameters {
        measurement_period: 2,
        spare_bits: 0,
        cinr_threshold_db: 22,
        cinr_hysteresis_db: 6,
    };
    reselection.measurement_period = 16;
    assert!(encode(&OptionalIe::CellReselection(reselection)).is_err());
    reselection.measurement_period = 2;
    reselection.spare_bits = 16;
    assert!(encode(&OptionalIe::CellReselection(reselection)).is_err());
    for low in [13, 30, u8::MAX] {
        let value = CellReconnectionParameters {
            cinr_low_db: low,
            spare_bits: 0,
            cinr_threshold_db: 22,
            cinr_hysteresis_db: 6,
        };
        assert!(encode(&OptionalIe::CellReconnection(value)).is_err());
    }
    let value = CellReconnectionParameters {
        cinr_low_db: 17,
        spare_bits: 16,
        cinr_threshold_db: 22,
        cinr_hysteresis_db: 6,
    };
    assert!(encode(&OptionalIe::CellReconnection(value)).is_err());
}

#[test]
fn system_information_five_marks_undefined_handover_candidate_counts_partial() {
    for candidates in 0..=15 {
        let body = [candidates << 4 | 3, 0x86, 2, 0, 0];
        let message = crate::radio_resource::RadioResourceMessage::parse(
            crate::radio_resource::SYSTEM_INFORMATION_5,
            &body,
        )
        .unwrap()
        .unwrap();
        assert_eq!(message.has_undecoded_elements(), candidates > 5);
        assert_eq!(message.encode(0).unwrap()[2..], body);
    }
}
