//! TS 23.040 §9.2.3.24.1, .3, .4 and .8 define concatenation and port-addressing headers.

use serde::Serialize;

use crate::{L3Error, ie::Reader};

const CONCATENATION_8: u8 = 0x00;
const PORTS_8: u8 = 0x04;
const PORTS_16: u8 = 0x05;
const CONCATENATION_16: u8 = 0x08;
const MIN_APPLICATION_PORT_8: u8 = 240;
const MAX_APPLICATION_PORT_16: u16 = 16999;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Element {
    Concatenation8 {
        reference: u8,
        total_parts: u8,
        part: u8,
    },
    Concatenation16 {
        reference: u16,
        total_parts: u8,
        part: u8,
    },
    Ports8 {
        destination: u8,
        originator: u8,
    },
    Ports16 {
        destination: u16,
        originator: u16,
    },
    Ignored {
        iei: u8,
        octets: Vec<u8>,
        reason: String,
    },
    Unknown {
        iei: u8,
        octets: Vec<u8>,
    },
}

impl Element {
    pub fn is_partial(&self) -> bool {
        matches!(self, Self::Ignored { .. } | Self::Unknown { .. })
    }
}

fn valid_part(total: u8, part: u8) -> bool {
    total != 0 && part != 0 && part <= total
}

fn ignored(iei: u8, octets: &[u8], reason: &str) -> Element {
    Element::Ignored {
        iei,
        octets: octets.to_vec(),
        reason: reason.into(),
    }
}

// TS 23.040 §9.2.3.24 requires skipping unsupported or invalid elements, not their text payload.
fn element(iei: u8, value: &[u8]) -> Element {
    match (iei, value) {
        (CONCATENATION_8, &[reference, total_parts, part]) if valid_part(total_parts, part) => {
            Element::Concatenation8 {
                reference,
                total_parts,
                part,
            }
        }
        (CONCATENATION_16, &[high, low, total_parts, part]) if valid_part(total_parts, part) => {
            Element::Concatenation16 {
                reference: u16::from_be_bytes([high, low]),
                total_parts,
                part,
            }
        }
        (CONCATENATION_8 | CONCATENATION_16, _) => {
            ignored(iei, value, "Invalid concatenation length or part numbering")
        }
        (PORTS_8, &[destination, originator])
            if destination >= MIN_APPLICATION_PORT_8 && originator >= MIN_APPLICATION_PORT_8 =>
        {
            Element::Ports8 {
                destination,
                originator,
            }
        }
        (PORTS_16, &[dh, dl, oh, ol]) => {
            let destination = u16::from_be_bytes([dh, dl]);
            let originator = u16::from_be_bytes([oh, ol]);
            if destination <= MAX_APPLICATION_PORT_16 && originator <= MAX_APPLICATION_PORT_16 {
                Element::Ports16 {
                    destination,
                    originator,
                }
            } else {
                ignored(iei, value, "Reserved 16-bit application port")
            }
        }
        (PORTS_8 | PORTS_16, _) => ignored(
            iei,
            value,
            "Invalid port-addressing length or reserved port",
        ),
        _ => Element::Unknown {
            iei,
            octets: value.to_vec(),
        },
    }
}

/// `raw` includes UDHL and exactly that many following header octets.
pub fn parse(raw: &[u8]) -> Result<Vec<Element>, L3Error> {
    let mut reader = Reader::new(raw);
    let body = reader.length_value()?;
    if !reader.rest().is_empty() || raw.len() > super::MAX_USER_OCTETS {
        return Err(L3Error::NotEncodable {
            field: "SMS UDH length",
            value: raw.len() as u32,
        });
    }
    let mut reader = Reader::new(body);
    let mut elements = Vec::new();
    while !reader.rest().is_empty() {
        let iei = reader.u8()?;
        elements.push(element(iei, reader.length_value()?));
    }
    Ok(elements)
}

/// Returns UDHL followed by the encoded elements. Ignored and unknown values retain their bytes.
pub fn encode(elements: &[Element]) -> Result<Vec<u8>, L3Error> {
    let mut out = vec![0];
    for item in elements {
        let (iei, value) = match item {
            Element::Concatenation8 {
                reference,
                total_parts,
                part,
            } => (CONCATENATION_8, vec![*reference, *total_parts, *part]),
            Element::Concatenation16 {
                reference,
                total_parts,
                part,
            } => {
                let mut value = reference.to_be_bytes().to_vec();
                value.extend([*total_parts, *part]);
                (CONCATENATION_16, value)
            }
            Element::Ports8 {
                destination,
                originator,
            } => (PORTS_8, vec![*destination, *originator]),
            Element::Ports16 {
                destination,
                originator,
            } => {
                let mut value = destination.to_be_bytes().to_vec();
                value.extend(originator.to_be_bytes());
                (PORTS_16, value)
            }
            Element::Ignored { iei, octets, .. } | Element::Unknown { iei, octets } => {
                (*iei, octets.clone())
            }
        };
        if !item.is_partial() && element(iei, &value).is_partial() {
            return Err(L3Error::NotEncodable {
                field: "SMS UDH element",
                value: u32::from(iei),
            });
        }
        out.push(iei);
        crate::encode::push_length_value(&mut out, "SMS UDH element", &value)?;
        if out.len() > super::MAX_USER_OCTETS {
            return Err(L3Error::ListTooLong {
                field: "SMS UDH",
                octets: out.len(),
                max: super::MAX_USER_OCTETS,
            });
        }
    }
    out[0] = (out.len() - 1) as u8;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concatenation_and_port_fields_match_specification_octet_order() {
        let eight = [9, 0, 3, 0x7A, 2, 1, 4, 2, 0xF0, 0xF1];
        let sixteen = [12, 8, 4, 0x12, 0x34, 3, 2, 5, 4, 0x0B, 0x84, 0x23, 0xF0];
        assert_eq!(
            parse(&eight).unwrap(),
            [
                Element::Concatenation8 {
                    reference: 0x7A,
                    total_parts: 2,
                    part: 1
                },
                Element::Ports8 {
                    destination: 240,
                    originator: 241
                }
            ]
        );
        assert_eq!(
            parse(&sixteen).unwrap(),
            [
                Element::Concatenation16 {
                    reference: 0x1234,
                    total_parts: 3,
                    part: 2
                },
                Element::Ports16 {
                    destination: 2948,
                    originator: 9200
                }
            ]
        );
        for raw in [&eight[..], &sixteen[..], &[0][..]] {
            assert_eq!(encode(&parse(raw).unwrap()).unwrap(), raw);
        }
    }

    #[test]
    fn ignored_and_unknown_elements_round_trip_without_losing_following_elements() {
        for raw in [
            vec![9, 0, 3, 1, 0, 1, 4, 2, 240, 241],
            vec![4, 0x70, 2, 0xAA, 0xBB],
            vec![4, 4, 2, 0, 1],
            vec![4, 0, 2, 1, 2],
        ] {
            let parsed = parse(&raw).unwrap();
            assert!(parsed[0].is_partial());
            assert_eq!(encode(&parsed).unwrap(), raw);
        }
        for raw in [&[][..], &[1, 0][..], &[4, 0, 3, 1, 2][..], &[0, 1][..]] {
            assert!(parse(raw).is_err());
        }
        assert!(
            encode(&[Element::Concatenation8 {
                reference: 0,
                total_parts: 0,
                part: 0
            }])
            .is_err()
        );
        assert!(
            encode(&[Element::Unknown {
                iei: 0x70,
                octets: vec![0; 138]
            }])
            .is_err()
        );
    }
}
