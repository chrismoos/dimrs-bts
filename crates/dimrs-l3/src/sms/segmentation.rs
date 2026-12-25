use super::*;

const CONCATENATION_HEADER_OCTETS: usize = 7;
const CONCATENATION_16_IE: u8 = 0x08;
const CONCATENATION_16_LENGTH: u8 = 4;
const MAX_PARTS: usize = u8::MAX as usize;

pub fn deliver_segments(
    sender: &str,
    text: &str,
    reference: u16,
    timestamp: [u8; 7],
) -> Result<Vec<Vec<u8>>, L3Error> {
    if text
        .chars()
        .any(|character| u32::from(character) > u32::from(u16::MAX))
    {
        return Err(invalid("SMS character outside UCS2", 0));
    }
    if text.is_empty() {
        return Err(invalid("SMS empty text", 0));
    }
    let ascii = text.is_ascii();
    let octets = if ascii {
        text.len()
    } else {
        text.encode_utf16().count() * 2
    };
    let multipart = octets > MAX_USER_OCTETS;
    let capacity = if multipart {
        MAX_USER_OCTETS - CONCATENATION_HEADER_OCTETS
    } else {
        MAX_USER_OCTETS
    };
    let mut parts = vec![String::new()];
    let mut length = 0;
    for character in text.chars() {
        let count = if ascii { 1 } else { character.len_utf16() * 2 };
        if length + count > capacity {
            parts.push(String::new());
            length = 0;
        }
        parts.last_mut().expect("one part").push(character);
        length += count;
    }
    if parts.len() > MAX_PARTS {
        return Err(invalid("SMS part count", parts.len()));
    }
    let address = encode_address(sender)?;
    let total = parts.len() as u8;
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let mut user_data = if multipart {
                let [high, low] = reference.to_be_bytes();
                vec![
                    (CONCATENATION_HEADER_OCTETS - 1) as u8,
                    CONCATENATION_16_IE,
                    CONCATENATION_16_LENGTH,
                    high,
                    low,
                    total,
                    (index + 1) as u8,
                ]
            } else {
                Vec::new()
            };
            if ascii {
                user_data.extend(part.as_bytes());
            } else {
                user_data.extend(part.encode_utf16().flat_map(u16::to_be_bytes));
            }
            let mut tpdu = vec![
                TP_NO_MORE_MESSAGES | if multipart { UDHI } else { 0 },
                digits(sender)?.len() as u8,
            ];
            tpdu.extend(&address);
            tpdu.extend([
                IDEN_DEFAULT_PID,
                if ascii { IDEN_ASCII_DCS } else { DCS_UCS2 },
            ]);
            tpdu.extend(timestamp);
            tpdu.push(user_data.len() as u8);
            tpdu.extend(user_data);
            parse_tpdu(&tpdu)?;
            let mut rp = vec![
                RP_DATA_NETWORK,
                (reference as u8).wrapping_add(index as u8),
                address.len() as u8,
            ];
            rp.extend(&address);
            rp.push(0);
            rp.push(tpdu.len() as u8);
            rp.extend(tpdu);
            cp_data(PD, &rp)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multipart_unicode_preserves_text_and_obeys_octet_limits() {
        for text in ["hello".into(), "x".repeat(400), "世界Ω".repeat(100)] {
            let parts = deliver_segments("1000", &text, 123, [0; 7]).unwrap();
            let mut joined = String::new();
            for (index, bytes) in parts.iter().enumerate() {
                let CpMessage::Data {
                    rp: RpMessage::Data { tpdu, .. },
                    ..
                } = parse(bytes).unwrap()
                else {
                    panic!("SMS-DELIVER");
                };
                joined.push_str(tpdu.text.as_deref().unwrap());
                assert!(tpdu.user_data.len() <= MAX_USER_OCTETS);
                if parts.len() > 1 {
                    assert!(
                        matches!(tpdu.header_elements[0], udh::Element::Concatenation16 { reference:123, total_parts, part } if usize::from(total_parts)==parts.len() && usize::from(part)==index+1)
                    );
                }
            }
            assert_eq!(joined, text);
        }
    }
}
