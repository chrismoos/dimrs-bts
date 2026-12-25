//! ITU-T X.690 §§8.1.2–8.1.5 and 8.3 define BER identifiers, lengths and integers.

const HIGH_TAG: u8 = 0x1F;
const CONSTRUCTED: u8 = 0x20;
const CONTINUATION: u8 = 0x80;
const VALUE_MASK: u8 = 0x7F;
const RESERVED_LENGTH: u8 = 0xFF;
const LENGTH_BASE: usize = 256;
const CONSTRUCTED_BIT_STRING: u8 = 0x23;
const CONSTRUCTED_OCTET_STRING: u8 = 0x24;

/// GSM 09.02 §14.1.1 restricts BER lengths and string encodings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum EncodingIssue {
    NonminimalDefiniteLength,
    ConstructedOctetOrBitString,
    InvalidNestedBer,
}

pub(super) struct Tlv<'a> {
    pub identifier: &'a [u8],
    pub contents: &'a [u8],
    pub encoded: &'a [u8],
}

struct Header {
    identifier_len: usize,
    header_len: usize,
    length: Option<usize>,
    end: bool,
    minimal_length: bool,
}

fn header(raw: &[u8]) -> Result<Header, &'static str> {
    let first = *raw.first().ok_or("Missing BER identifier")?;
    let mut identifier_len = 1;
    if first & HIGH_TAG == HIGH_TAG {
        let first_number = *raw.get(identifier_len).ok_or("Truncated BER high tag")?;
        if first_number & VALUE_MASK == 0 {
            return Err("Invalid BER high tag");
        }
        loop {
            let next = *raw.get(identifier_len).ok_or("Truncated BER high tag")?;
            identifier_len += 1;
            if next & CONTINUATION == 0 {
                break;
            }
        }
        if identifier_len == 2 && first_number < HIGH_TAG {
            return Err("Nonminimal BER high tag");
        }
    }
    let length_octet = *raw.get(identifier_len).ok_or("Missing BER length")?;
    let mut header_len = identifier_len + 1;
    let mut minimal_length = true;
    let length = if length_octet < CONTINUATION {
        Some(usize::from(length_octet))
    } else if length_octet == CONTINUATION {
        if first & CONSTRUCTED == 0 {
            return Err("Primitive BER indefinite length");
        }
        None
    } else {
        if length_octet == RESERVED_LENGTH {
            return Err("Reserved BER length");
        }
        let count = usize::from(length_octet & VALUE_MASK);
        let bytes = raw
            .get(header_len..header_len + count)
            .ok_or("Truncated BER length")?;
        header_len += count;
        let mut length = 0usize;
        for &byte in bytes {
            length = length
                .checked_mul(LENGTH_BASE)
                .and_then(|value| value.checked_add(usize::from(byte)))
                .ok_or("BER length overflow")?;
        }
        minimal_length = length >= usize::from(CONTINUATION) && bytes.first() != Some(&0);
        Some(length)
    };
    let end = raw.starts_with(&[0, 0]);
    if first == 0 && !end {
        return Err("Invalid BER end-of-contents");
    }
    Ok(Header {
        identifier_len,
        header_len,
        length,
        end,
        minimal_length,
    })
}

pub(super) fn read(raw: &[u8]) -> Result<Tlv<'_>, &'static str> {
    let outer = header(raw)?;
    if outer.end {
        return Err("Unexpected BER end-of-contents");
    }
    if let Some(length) = outer.length {
        let end = outer
            .header_len
            .checked_add(length)
            .ok_or("BER length overflow")?;
        let contents = raw
            .get(outer.header_len..end)
            .ok_or("Truncated BER contents")?;
        return Ok(Tlv {
            identifier: &raw[..outer.identifier_len],
            contents,
            encoded: &raw[..end],
        });
    }
    let mut cursor = outer.header_len;
    let mut depth = 1usize;
    // An iterative scan keeps nested indefinite values bounded by input length without recursion.
    loop {
        let child = header(raw.get(cursor..).ok_or("Missing BER end-of-contents")?)?;
        if child.end {
            depth -= 1;
            if depth == 0 {
                return Ok(Tlv {
                    identifier: &raw[..outer.identifier_len],
                    contents: &raw[outer.header_len..cursor],
                    encoded: &raw[..cursor + child.header_len],
                });
            }
        } else if child.length.is_none() {
            depth += 1;
        }
        cursor = cursor
            .checked_add(child.header_len)
            .and_then(|value| value.checked_add(child.length.unwrap_or(0)))
            .ok_or("BER length overflow")?;
        if cursor > raw.len() {
            return Err("Truncated BER contents");
        }
    }
}

pub(super) fn take<'a>(remaining: &mut &'a [u8]) -> Result<Tlv<'a>, &'static str> {
    let tlv = read(remaining)?;
    *remaining = &remaining[tlv.encoded.len()..];
    Ok(tlv)
}

pub(super) fn expect<'a>(remaining: &mut &'a [u8], tag: u8) -> Result<Tlv<'a>, &'static str> {
    let tlv = take(remaining)?;
    if tlv.identifier != [tag] {
        return Err("Unexpected supplementary-service field tag");
    }
    Ok(tlv)
}

pub(super) fn wrap(tag: u8, contents: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    if contents.len() < usize::from(CONTINUATION) {
        out.push(contents.len() as u8);
    } else {
        let bytes = contents.len().to_be_bytes();
        let start = bytes
            .iter()
            .position(|byte| *byte != 0)
            .unwrap_or(bytes.len() - 1);
        let length = &bytes[start..];
        out.push(CONTINUATION | length.len() as u8);
        out.extend_from_slice(length);
    }
    out.extend_from_slice(contents);
    out
}

pub(super) fn integer(raw: &[u8]) -> Result<Option<i64>, &'static str> {
    if raw.is_empty() {
        return Err("Empty BER integer");
    }
    if raw.len() > 1
        && ((raw[0] == 0 && raw[1] & CONTINUATION == 0)
            || (raw[0] == u8::MAX && raw[1] & CONTINUATION != 0))
    {
        return Err("Nonminimal BER integer");
    }
    let mut bytes = [if raw[0] & CONTINUATION == 0 {
        0
    } else {
        u8::MAX
    }; size_of::<i64>()];
    if raw.len() > bytes.len() {
        return Ok(None);
    }
    let start = bytes.len() - raw.len();
    bytes[start..].copy_from_slice(raw);
    Ok(Some(i64::from_be_bytes(bytes)))
}

pub(super) fn integer_octets(value: i64) -> Vec<u8> {
    let bytes = value.to_be_bytes();
    let mut start = 0;
    while start + 1 < bytes.len()
        && ((bytes[start] == 0 && bytes[start + 1] & CONTINUATION == 0)
            || (bytes[start] == u8::MAX && bytes[start + 1] & CONTINUATION != 0))
    {
        start += 1;
    }
    bytes[start..].to_vec()
}

pub(super) fn encoding_issues(raw: &[u8]) -> Vec<EncodingIssue> {
    struct Frame {
        end: Option<usize>,
        limit: usize,
    }
    let mut frames = vec![Frame {
        end: Some(raw.len()),
        limit: raw.len(),
    }];
    let mut cursor = 0usize;
    let mut issues = Vec::new();
    while let Some(frame) = frames.last() {
        if frame.end == Some(cursor) {
            frames.pop();
            continue;
        }
        let limit = frame.limit;
        let Some(remaining) = raw.get(cursor..limit) else {
            issues.push(EncodingIssue::InvalidNestedBer);
            break;
        };
        let Ok(value) = header(remaining) else {
            issues.push(EncodingIssue::InvalidNestedBer);
            break;
        };
        if value.end {
            if frame.end.is_some() {
                issues.push(EncodingIssue::InvalidNestedBer);
                break;
            }
            cursor += value.header_len;
            frames.pop();
            continue;
        }
        if !value.minimal_length && !issues.contains(&EncodingIssue::NonminimalDefiniteLength) {
            issues.push(EncodingIssue::NonminimalDefiniteLength);
        }
        if matches!(
            remaining[0],
            CONSTRUCTED_BIT_STRING | CONSTRUCTED_OCTET_STRING
        ) && !issues.contains(&EncodingIssue::ConstructedOctetOrBitString)
        {
            issues.push(EncodingIssue::ConstructedOctetOrBitString);
        }
        let content_start = cursor + value.header_len;
        let end = if let Some(length) = value.length {
            let Some(end) = content_start
                .checked_add(length)
                .filter(|end| *end <= limit)
            else {
                issues.push(EncodingIssue::InvalidNestedBer);
                break;
            };
            Some(end)
        } else {
            None
        };
        if remaining[0] & CONSTRUCTED != 0 {
            frames.push(Frame {
                end,
                limit: end.unwrap_or(limit),
            });
            cursor = content_start;
        } else {
            let Some(end) = end else {
                issues.push(EncodingIssue::InvalidNestedBer);
                break;
            };
            cursor = end;
        }
    }
    issues
}
