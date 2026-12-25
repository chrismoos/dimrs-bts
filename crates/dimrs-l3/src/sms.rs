//! SMS CP/RP framing and SMS-DELIVER/SUBMIT TPDUs (TS 24.011 §7 and TS 23.040 §9.2).

pub mod coding;
mod segmentation;
pub use segmentation::deliver_segments;
pub mod status_report;
pub mod udh;

use serde::Serialize;

use crate::L3Error;
use crate::ie::Reader;

pub const PD: u8 = 0x09;
pub const CP_DATA: u8 = 0x01;
pub const CP_ACK: u8 = 0x04;
pub const CP_ERROR: u8 = 0x10;
pub const RP_DATA_MS: u8 = 0;
pub const RP_DATA_NETWORK: u8 = 1;
pub const RP_ACK_MS: u8 = 2;
pub const RP_ACK_NETWORK: u8 = 3;
pub const RP_ERROR_MS: u8 = 4;
pub const RP_ERROR_NETWORK: u8 = 5;
pub const RP_SMMA: u8 = 6;
// TS 24.011 Table 8.4 defines the RP-ERROR cause octet.
pub const RP_CAUSE_UNASSIGNED_NUMBER: u8 = 1;
pub const RP_CAUSE_FACILITY_NOT_IMPLEMENTED: u8 = 69;
pub const RP_CAUSE_SEMANTIC_ERROR: u8 = 95;
pub const MAX_USER_OCTETS: usize = 140;
pub const MAX_SEPTETS: usize = 160;
const PROTOCOL_DISCRIMINATOR_MASK: u8 = 0x0F;
const ADDRESS_TYPE_MASK: u8 = 0x70;
const ADDRESS_TYPE_INTERNATIONAL: u8 = 0x10;
const BCD_NIBBLE_BITS: u32 = 4;
const BCD_DIGIT_MASK: u8 = 0x0F;
const BCD_FILLER: u8 = 0x0F;
const RP_CAUSE_MASK: u8 = 0x7F;
const TI_FLAG: u8 = 0x80;
const RP_REPORT_IE: u8 = 0x41;
const GSM_ESCAPE: u8 = 0x1B;
const DCS_UCS2: u8 = 0x08;
// Motorola iO270 Software Developer Guide §2.3.2.50.1.3–4 requires these for text SMS.
const IDEN_DEFAULT_PID: u8 = 0x1F;
const IDEN_ASCII_DCS: u8 = 0xF7;
const UDHI: u8 = 0x40;
const MTI_MASK: u8 = 0x03;
const TP_DELIVER: u8 = 0;
const TP_SUBMIT: u8 = 1;
const TP_NO_MORE_MESSAGES: u8 = 0x04;
const MAX_RP_OCTETS: usize = 248;
const ADDRESS_INTERNATIONAL: u8 = 0x91;
const ADDRESS_NATIONAL: u8 = 0x81;
const ALPHABET: &str = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞ\u{001b}ÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Address {
    pub type_of_address: u8,
    pub number: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Tpdu {
    pub first_octet: u8,
    pub message_reference: Option<u8>,
    pub address: Address,
    pub protocol_identifier: u8,
    pub data_coding_scheme: u8,
    pub coding: coding::Coding,
    pub timestamp: Option<[u8; 7]>,
    pub validity_period: Vec<u8>,
    pub user_data_length: u8,
    pub user_data: Vec<u8>,
    pub user_data_header: Vec<u8>,
    pub header_elements: Vec<udh::Element>,
    pub text: Option<String>,
}

impl Tpdu {
    pub fn has_undecoded_elements(&self) -> bool {
        self.coding.is_partial() || self.header_elements.iter().any(udh::Element::is_partial)
    }

    pub fn encode(&self) -> Result<Vec<u8>, L3Error> {
        let mut out = vec![self.first_octet];
        match self.first_octet & MTI_MASK {
            TP_SUBMIT => out.push(
                self.message_reference
                    .ok_or(invalid("SMS submit reference", 0))?,
            ),
            TP_DELIVER => {}
            value => return Err(invalid("SMS TPDU type", usize::from(value))),
        }
        let count = digits(&self.address.number)?.len();
        out.push(count as u8);
        let mut address = encode_address(&self.address.number)?;
        address[0] = self.address.type_of_address;
        out.extend(address);
        out.extend([self.protocol_identifier, self.data_coding_scheme]);
        if let Some(timestamp) = self.timestamp {
            out.extend(timestamp);
        }
        out.extend(&self.validity_period);
        out.push(self.user_data_length);
        out.extend(&self.user_data);
        if parse_tpdu(&out)? != *self {
            return Err(invalid("SMS TPDU field layout", out.len()));
        }
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RpMessage {
    Data {
        message_type: u8,
        reference: u8,
        originator: Option<Address>,
        destination: Option<Address>,
        tpdu: Box<Tpdu>,
    },
    StatusReport {
        message_type: u8,
        reference: u8,
        originator: Option<Address>,
        destination: Option<Address>,
        report: Box<status_report::StatusReport>,
    },
    Ack {
        message_type: u8,
        reference: u8,
        report: Vec<u8>,
    },
    Error {
        message_type: u8,
        reference: u8,
        cause: u8,
        diagnostic: Vec<u8>,
        report: Vec<u8>,
    },
    MemoryAvailable {
        reference: u8,
    },
}

impl RpMessage {
    pub fn reference(&self) -> u8 {
        match self {
            Self::Data { reference, .. }
            | Self::StatusReport { reference, .. }
            | Self::Ack { reference, .. }
            | Self::Error { reference, .. }
            | Self::MemoryAvailable { reference } => *reference,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CpMessage {
    Data { transaction: u8, rp: RpMessage },
    Ack { transaction: u8 },
    Error { transaction: u8, cause: u8 },
}

fn invalid(field: &'static str, value: usize) -> L3Error {
    L3Error::NotEncodable {
        field,
        value: value as u32,
    }
}

fn finished(r: &Reader<'_>) -> Result<(), L3Error> {
    if r.rest().is_empty() {
        Ok(())
    } else {
        Err(invalid("SMS trailing octets", r.rest().len()))
    }
}

fn digits(value: &str) -> Result<Vec<u8>, L3Error> {
    let value = value.strip_prefix('+').unwrap_or(value);
    if value.is_empty() || value.len() > 20 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid("SMS numeric address", value.len()));
    }
    Ok(value.bytes().map(|b| b - b'0').collect())
}

fn encode_address(value: &str) -> Result<Vec<u8>, L3Error> {
    let d = digits(value)?;
    let mut out = vec![if value.starts_with('+') {
        ADDRESS_INTERNATIONAL
    } else {
        ADDRESS_NATIONAL
    }];
    for pair in d.chunks(2) {
        out.push(pair[0] | (pair.get(1).copied().unwrap_or(BCD_FILLER) << BCD_NIBBLE_BITS));
    }
    Ok(out)
}

fn address(value: &[u8], digit_count: Option<usize>) -> Result<Option<Address>, L3Error> {
    if value.is_empty() {
        return Ok(None);
    }
    let mut number = if value[0] & ADDRESS_TYPE_MASK == ADDRESS_TYPE_INTERNATIONAL {
        "+".into()
    } else {
        String::new()
    };
    let mut n = 0;
    for &octet in &value[1..] {
        for d in [octet & BCD_DIGIT_MASK, octet >> BCD_NIBBLE_BITS] {
            if digit_count.is_some_and(|count| n >= count) {
                break;
            }
            if d == BCD_FILLER && digit_count.is_none() {
                break;
            }
            if d > 9 {
                return Err(invalid("SMS BCD digit", usize::from(d)));
            }
            number.push(char::from(b'0' + d));
            n += 1;
        }
    }
    if digit_count.is_some_and(|count| n != count) {
        return Err(invalid("SMS address digits", n));
    }
    Ok(Some(Address {
        type_of_address: value[0],
        number,
    }))
}

fn extension(code: u8) -> Option<char> {
    match code {
        0x0A => Some('\u{000c}'),
        0x14 => Some('^'),
        0x28 => Some('{'),
        0x29 => Some('}'),
        0x2F => Some('\\'),
        0x3C => Some('['),
        0x3D => Some('~'),
        0x3E => Some(']'),
        0x40 => Some('|'),
        0x65 => Some('€'),
        _ => None,
    }
}

pub fn encode_text(text: &str) -> Result<(u8, u8, Vec<u8>), L3Error> {
    let alphabet: Vec<_> = ALPHABET.chars().collect();
    let mut septets = Vec::new();
    let mut gsm = true;
    for c in text.chars() {
        if let Some(i) = alphabet.iter().position(|&a| a == c && c != '\u{001b}') {
            septets.push(i as u8)
        } else if let Some(i) = (0..=127).find(|&i| extension(i) == Some(c)) {
            septets.extend([GSM_ESCAPE, i])
        } else {
            gsm = false;
            break;
        }
    }
    if gsm {
        if septets.is_empty() || septets.len() > MAX_SEPTETS {
            return Err(invalid("SMS septet count", septets.len()));
        }
        let mut out = vec![0; (septets.len() * 7).div_ceil(8)];
        for (i, s) in septets.iter().enumerate() {
            for bit in 0..7 {
                if s & (1 << bit) != 0 {
                    let at = i * 7 + bit;
                    out[at / 8] |= 1 << (at % 8);
                }
            }
        }
        return Ok((0, septets.len() as u8, out));
    }
    let mut out = Vec::new();
    for c in text.chars() {
        if u32::from(c) > u32::from(u16::MAX) {
            return Err(invalid("SMS UCS2 character", u32::from(c) as usize));
        }
        out.extend((c as u16).to_be_bytes());
    }
    if out.is_empty() || out.len() > MAX_USER_OCTETS {
        return Err(invalid("SMS user data octets", out.len()));
    }
    Ok((DCS_UCS2, out.len() as u8, out))
}

fn text(dcs: u8, udl: usize, data: &[u8], header_octets: usize) -> Result<Option<String>, L3Error> {
    let coding = coding::Coding::from_octet(dcs);
    if coding.compressed || coding.reserved {
        return Ok(None);
    }
    if coding.alphabet == coding::Alphabet::IdenAscii {
        let bytes = &data[header_octets..];
        return Ok(Some(bytes.iter().map(|&byte| char::from(byte)).collect()));
    }
    if coding.alphabet == coding::Alphabet::Gsm7 {
        let skip = (header_octets * 8).div_ceil(7);
        if skip > udl || (udl * 7).div_ceil(8) > data.len() {
            return Err(invalid("SMS user data length", udl));
        }
        let chars: Vec<_> = ALPHABET.chars().collect();
        let mut out = String::new();
        let mut escaped = false;
        for i in skip..udl {
            let mut s = 0;
            for bit in 0..7 {
                let at = i * 7 + bit;
                s |= ((data[at / 8] >> (at % 8)) & 1) << bit;
            }
            if escaped {
                out.push(extension(s).ok_or(invalid("SMS alphabet extension", usize::from(s)))?);
                escaped = false;
            } else if s == GSM_ESCAPE {
                escaped = true;
            } else {
                out.push(chars[usize::from(s)]);
            }
        }
        if escaped {
            return Err(invalid("SMS terminal escape", udl));
        }
        return Ok(Some(out));
    }
    if coding.alphabet == coding::Alphabet::Ucs2 {
        let bytes = &data[header_octets..];
        if !bytes.len().is_multiple_of(2) {
            return Err(invalid("SMS UCS2 octets", bytes.len()));
        }
        let units: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes(*p))
            .collect();
        return String::from_utf16(&units)
            .map(Some)
            .map_err(|_| invalid("SMS UCS2 encoding", bytes.len()));
    }
    Ok(None)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct UserData {
    pub length: u8,
    pub coding: coding::Coding,
    pub octets: Vec<u8>,
    pub header: Vec<u8>,
    pub elements: Vec<udh::Element>,
    pub text: Option<String>,
}

fn read_user_data(
    r: &mut Reader<'_>,
    first_octet: u8,
    data_coding_scheme: u8,
) -> Result<UserData, L3Error> {
    let user_data_length = r.u8()?;
    let coding = coding::Coding::from_octet(data_coding_scheme);
    let n = if coding.uses_septet_length() {
        (usize::from(user_data_length) * 7).div_ceil(8)
    } else {
        usize::from(user_data_length)
    };
    if n > MAX_USER_OCTETS {
        return Err(invalid("SMS user data octets", n));
    }
    let user_data = r.take(n)?.to_vec();
    let header_octets = if first_octet & UDHI != 0 {
        let n = usize::from(*user_data.first().ok_or(invalid("SMS empty UDH", 0))?) + 1;
        if n > user_data.len() {
            return Err(invalid("SMS UDH length", n));
        }
        n
    } else {
        0
    };
    let user_data_header = user_data[..header_octets].to_vec();
    let header_elements = if user_data_header.is_empty() {
        Vec::new()
    } else {
        udh::parse(&user_data_header)?
    };
    let text = if header_elements
        .iter()
        .any(|element| matches!(element, udh::Element::Unknown { .. }))
    {
        None
    } else {
        text(
            data_coding_scheme,
            usize::from(user_data_length),
            &user_data,
            header_octets,
        )?
    };
    Ok(UserData {
        length: user_data_length,
        coding,
        octets: user_data,
        header: user_data_header,
        elements: header_elements,
        text,
    })
}

pub fn parse_tpdu(raw: &[u8]) -> Result<Tpdu, L3Error> {
    let mut r = Reader::new(raw);
    let first_octet = r.u8()?;
    let mti = first_octet & MTI_MASK;
    let message_reference = if mti == TP_SUBMIT {
        Some(r.u8()?)
    } else if mti == TP_DELIVER {
        None
    } else {
        return Err(invalid("SMS TPDU type", usize::from(mti)));
    };
    let count = usize::from(r.u8()?);
    let a = r.take(1 + count.div_ceil(2))?;
    let address = address(a, Some(count))?.ok_or(invalid("SMS empty address", count))?;
    let protocol_identifier = r.u8()?;
    let data_coding_scheme = r.u8()?;
    let timestamp = if mti == TP_DELIVER {
        Some(r.array()?)
    } else {
        None
    };
    let validity_period = if mti == TP_SUBMIT {
        let n = match (first_octet >> 3) & 3 {
            0 => 0,
            2 => 1,
            _ => 7,
        };
        r.take(n)?.to_vec()
    } else {
        Vec::new()
    };
    let data = read_user_data(&mut r, first_octet, data_coding_scheme)?;
    finished(&r)?;
    Ok(Tpdu {
        first_octet,
        message_reference,
        address,
        protocol_identifier,
        data_coding_scheme,
        coding: data.coding,
        timestamp,
        validity_period,
        user_data_length: data.length,
        user_data: data.octets,
        user_data_header: data.header,
        header_elements: data.elements,
        text: data.text,
    })
}

pub fn parse_rp(raw: &[u8]) -> Result<RpMessage, L3Error> {
    let mut r = Reader::new(raw);
    let mt = r.u8()?;
    let reference = r.u8()?;
    let message = match mt {
        RP_DATA_MS | RP_DATA_NETWORK => {
            let originator = address(r.length_value()?, None)?;
            let destination = address(r.length_value()?, None)?;
            let tpdu = r.length_value()?;
            if mt == RP_DATA_NETWORK
                && tpdu
                    .first()
                    .is_some_and(|first| first & MTI_MASK == status_report::TP_STATUS_REPORT)
            {
                RpMessage::StatusReport {
                    message_type: mt,
                    reference,
                    originator,
                    destination,
                    report: Box::new(status_report::StatusReport::parse(tpdu)?),
                }
            } else {
                RpMessage::Data {
                    message_type: mt,
                    reference,
                    originator,
                    destination,
                    tpdu: Box::new(parse_tpdu(tpdu)?),
                }
            }
        }
        RP_ACK_MS | RP_ACK_NETWORK => {
            let report = if r.rest().is_empty() {
                Vec::new()
            } else {
                if r.u8()? != RP_REPORT_IE {
                    return Err(invalid("SMS report IE", 0));
                }
                r.length_value()?.to_vec()
            };
            RpMessage::Ack {
                message_type: mt,
                reference,
                report,
            }
        }
        RP_ERROR_MS | RP_ERROR_NETWORK => {
            let cause = r.length_value()?;
            let first = *cause.first().ok_or(invalid("SMS missing RP cause", 0))?;
            let report = if r.rest().is_empty() {
                Vec::new()
            } else {
                if r.u8()? != RP_REPORT_IE {
                    return Err(invalid("SMS report IE", 0));
                }
                r.length_value()?.to_vec()
            };
            RpMessage::Error {
                message_type: mt,
                reference,
                cause: first & RP_CAUSE_MASK,
                diagnostic: cause[1..].to_vec(),
                report,
            }
        }
        RP_SMMA => RpMessage::MemoryAvailable { reference },
        _ => return Err(invalid("SMS RP message type", usize::from(mt))),
    };
    finished(&r)?;
    Ok(message)
}

pub fn parse(raw: &[u8]) -> Result<CpMessage, L3Error> {
    let mut r = Reader::new(raw);
    let transaction = r.u8()?;
    if transaction & PROTOCOL_DISCRIMINATOR_MASK != PD {
        return Err(invalid(
            "SMS protocol discriminator",
            usize::from(transaction),
        ));
    }
    let message = match r.u8()? {
        CP_DATA => CpMessage::Data {
            transaction,
            rp: parse_rp(r.length_value()?)?,
        },
        CP_ACK => CpMessage::Ack { transaction },
        CP_ERROR => CpMessage::Error {
            transaction,
            cause: r.u8()?,
        },
        mt => return Err(invalid("SMS CP message type", usize::from(mt))),
    };
    finished(&r)?;
    Ok(message)
}

pub fn cp_data(transaction: u8, rp: &[u8]) -> Result<Vec<u8>, L3Error> {
    if transaction & PROTOCOL_DISCRIMINATOR_MASK != PD || rp.len() > MAX_RP_OCTETS {
        return Err(invalid("SMS CP user data", rp.len()));
    }
    let mut out = vec![transaction, CP_DATA, rp.len() as u8];
    out.extend(rp);
    Ok(out)
}

pub fn acknowledgement(transaction: u8) -> Vec<u8> {
    vec![transaction ^ TI_FLAG, CP_ACK]
}

pub fn deliver(
    sender: &str,
    text: &str,
    reference: u8,
    timestamp: [u8; 7],
) -> Result<Vec<u8>, L3Error> {
    let a = encode_address(sender)?;
    if text.is_empty() || !text.is_ascii() || text.len() > MAX_USER_OCTETS {
        return Err(invalid(
            "iDEN SMS text must contain 1–140 ASCII characters",
            text.len(),
        ));
    }
    let tpdu = Tpdu {
        first_octet: TP_NO_MORE_MESSAGES,
        message_reference: None,
        address: Address {
            type_of_address: a[0],
            number: sender.into(),
        },
        protocol_identifier: IDEN_DEFAULT_PID,
        data_coding_scheme: IDEN_ASCII_DCS,
        coding: coding::Coding::from_octet(IDEN_ASCII_DCS),
        timestamp: Some(timestamp),
        validity_period: Vec::new(),
        user_data_length: text.len() as u8,
        user_data: text.as_bytes().to_vec(),
        user_data_header: Vec::new(),
        header_elements: Vec::new(),
        text: Some(text.into()),
    }
    .encode()?;
    let mut rp = vec![RP_DATA_NETWORK, reference, a.len() as u8];
    rp.extend(a);
    rp.push(0);
    rp.push(tpdu.len() as u8);
    rp.extend(tpdu);
    cp_data(PD, &rp)
}

pub fn deliver_status_report(
    sender: &str,
    reference: u8,
    report: &status_report::StatusReport,
) -> Result<Vec<u8>, L3Error> {
    let originator = encode_address(sender)?;
    let tpdu = report.encode()?;
    let mut rp = vec![RP_DATA_NETWORK, reference];
    crate::encode::push_length_value(&mut rp, "SMS service center", &originator)?;
    rp.push(0);
    crate::encode::push_length_value(&mut rp, "SMS status report", &tpdu)?;
    cp_data(PD, &rp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iden_deliver_uses_motorola_pid_and_ascii_dcs_and_validates_every_length() {
        assert_eq!(
            encode_text("hello").unwrap(),
            (0, 5, vec![0xE8, 0x32, 0x9B, 0xFD, 0x06])
        );
        for value in ["hello", "{}", "SDR"] {
            let raw = deliver("+12025550100", value, 7, [0x62, 0x01, 0x51, 0, 0, 0, 0]).unwrap();
            let CpMessage::Data {
                rp: RpMessage::Data {
                    tpdu, reference, ..
                },
                ..
            } = parse(&raw).unwrap()
            else {
                panic!("SMS data")
            };
            assert_eq!(tpdu.text.as_deref(), Some(value));
            assert_eq!(tpdu.protocol_identifier, IDEN_DEFAULT_PID);
            assert_eq!(tpdu.data_coding_scheme, IDEN_ASCII_DCS);
            assert_eq!(tpdu.user_data, value.as_bytes());
            assert_eq!(reference, 7);
            assert_eq!(tpdu.address.number, "+12025550100");
            for length in 0..raw.len() {
                assert!(parse(&raw[..length]).is_err(), "truncation {length}");
            }
        }
        assert!(deliver("1000", &"a".repeat(140), 0, [0; 7]).is_ok());
        assert!(deliver("1000", &"a".repeat(141), 0, [0; 7]).is_err());
        assert!(deliver("1000", "é", 0, [0; 7]).is_err());
        assert!(deliver("1000", &"日".repeat(71), 0, [0; 7]).is_err());
    }

    #[test]
    fn relay_acknowledgements_errors_and_memory_notifications_are_typed() {
        assert_eq!(
            parse(&[0x89, 1, 2, 2, 7]).unwrap(),
            CpMessage::Data {
                transaction: 0x89,
                rp: RpMessage::Ack {
                    message_type: 2,
                    reference: 7,
                    report: vec![]
                }
            }
        );
        assert!(matches!(
            parse(&[0x89, 1, 4, 4, 7, 1, 22]).unwrap(),
            CpMessage::Data {
                rp: RpMessage::Error { cause: 22, .. },
                ..
            }
        ));
        assert!(matches!(
            parse(&[0x09, 1, 2, 6, 9]).unwrap(),
            CpMessage::Data {
                rp: RpMessage::MemoryAvailable { reference: 9 },
                ..
            }
        ));
        assert_eq!(acknowledgement(0x89), [0x09, 4]);
    }

    #[test]
    fn delivery_has_unpacked_ascii_and_a_rejection_keeps_its_cause() {
        let encoded = deliver("1000", "SDR", 1, [0x62, 0x01, 0x51, 0x50, 0x05, 0x81, 0]).unwrap();
        assert_eq!(
            encoded,
            [
                0x09, 0x01, 0x1A, 0x01, 0x01, 0x03, 0x81, 0x01, 0x00, 0x00, 0x12, 0x04, 0x04, 0x81,
                0x01, 0x00, 0x1F, 0xF7, 0x62, 0x01, 0x51, 0x50, 0x05, 0x81, 0x00, 0x03, 0x53, 0x44,
                0x52
            ]
        );
        assert!(matches!(
            parse(&[0x89, 0x01, 0x04, 0x04, 0x01, 0x01, 0x63]).unwrap(),
            CpMessage::Data {
                rp: RpMessage::Error {
                    cause: 99,
                    reference: 1,
                    ..
                },
                ..
            }
        ));
    }
    fn data_tpdu(first_octet: u8, dcs: u8, length: u8, data: &[u8]) -> Vec<u8> {
        let mut raw = vec![first_octet];
        if first_octet & MTI_MASK == TP_SUBMIT {
            raw.push(7);
        }
        raw.extend([4, ADDRESS_NATIONAL, 0x01, 0x20, IDEN_DEFAULT_PID, dcs]);
        if first_octet & MTI_MASK == TP_DELIVER {
            raw.extend([0; 7]);
        } else {
            let length = match (first_octet >> 3) & 3 {
                0 => 0,
                2 => 1,
                _ => 7,
            };
            raw.extend(vec![0; length]);
        }
        raw.push(length);
        raw.extend(data);
        raw
    }

    #[test]
    fn coding_groups_decode_text_and_preserve_submit_validity_periods() {
        for first in [0x04, 0x01, 0x09, 0x11, 0x19] {
            for dcs in [0x00, 0x10, 0x40, 0x50, 0xC8, 0xD8, 0xF0, 0xF3] {
                let raw = data_tpdu(first, dcs, 5, &[0xE8, 0x32, 0x9B, 0xFD, 0x06]);
                let parsed = parse_tpdu(&raw).unwrap();
                assert_eq!(parsed.text.as_deref(), Some("hello"));
                assert_eq!(parsed.encode().unwrap(), raw);
                assert!(!parsed.has_undecoded_elements());
            }
            for dcs in [0x08, 0x18, 0x48, 0x58, 0xE8] {
                let raw = data_tpdu(first, dcs, 2, &[0x65, 0xE5]);
                let parsed = parse_tpdu(&raw).unwrap();
                assert_eq!(parsed.text.as_deref(), Some("日"));
                assert_eq!(parsed.encode().unwrap(), raw);
            }
            for dcs in [0x04, 0x14, 0x44, 0x54, 0xF4, 0xF6, 0x20, 0x28, 0x60, 0x68] {
                let raw = data_tpdu(first, dcs, 8, &[0xFF; 8]);
                let parsed = parse_tpdu(&raw).unwrap();
                assert_eq!(parsed.text, None);
                assert_eq!(parsed.user_data, [0xFF; 8]);
                assert_eq!(parsed.encode().unwrap(), raw);
                assert_eq!(parsed.has_undecoded_elements(), parsed.coding.compressed);
                for length in 0..raw.len() {
                    assert!(parse_tpdu(&raw[..length]).is_err());
                }
            }
        }
    }

    #[test]
    fn compressed_headers_remain_uncompressed_and_inconsistent_encodes_are_rejected() {
        let raw = deliver_tpdu_with_header(0x20, 8, &[5, 0, 3, 0x7A, 2, 1, 0xFF, 0xFF]);
        let parsed = parse_tpdu(&raw).unwrap();
        assert_eq!(
            parsed.header_elements,
            [udh::Element::Concatenation8 {
                reference: 0x7A,
                total_parts: 2,
                part: 1,
            }]
        );
        assert_eq!(parsed.text, None);
        assert!(parsed.has_undecoded_elements());
        assert_eq!(parsed.encode().unwrap(), raw);
        for dcs in [0x0C, 0x80, 0xE4, 0xFC] {
            let raw = data_tpdu(4, dcs, 8, &[0; 7]);
            let parsed = parse_tpdu(&raw).unwrap();
            assert_eq!(parsed.text, None);
            assert!(parsed.has_undecoded_elements());
            assert_eq!(parsed.encode().unwrap(), raw);
        }
        let raw = data_tpdu(0x11, 0, 1, &[0x41]);
        let parsed = parse_tpdu(&raw).unwrap();
        let mut invalid = parsed.clone();
        invalid.message_reference = None;
        assert!(invalid.encode().is_err());
        let mut invalid = parsed.clone();
        invalid.validity_period.clear();
        assert!(invalid.encode().is_err());
        let mut invalid = parsed.clone();
        invalid.timestamp = Some([0; 7]);
        assert!(invalid.encode().is_err());
        let mut invalid = parsed.clone();
        invalid.text = Some("wrong projection".into());
        assert!(invalid.encode().is_err());
        let mut invalid = parsed;
        invalid.coding.raw = 8;
        assert!(invalid.encode().is_err());
    }

    fn deliver_tpdu_with_header(dcs: u8, udl: u8, data: &[u8]) -> Vec<u8> {
        let mut raw = vec![
            TP_NO_MORE_MESSAGES | UDHI,
            1,
            ADDRESS_NATIONAL,
            0xF1,
            IDEN_DEFAULT_PID,
            dcs,
        ];
        raw.extend([0; 7]);
        raw.push(udl);
        raw.extend(data);
        raw
    }

    #[test]
    fn concatenation_headers_preserve_gsm_septet_fill_and_ucs2_octet_alignment() {
        let seven_bit = [5, 0, 3, 0x7A, 2, 1, 0xD0, 0x65, 0x36, 0xFB, 0x0D];
        let parsed = parse_tpdu(&deliver_tpdu_with_header(0, 12, &seven_bit)).unwrap();
        assert_eq!(parsed.text.as_deref(), Some("hello"));
        assert_eq!(
            parsed.header_elements,
            [udh::Element::Concatenation8 {
                reference: 0x7A,
                total_parts: 2,
                part: 1
            }]
        );
        assert_eq!(parsed.user_data_header, seven_bit[..6]);
        let ucs2 = [6, 8, 4, 0x12, 0x34, 2, 1, 0x65, 0xE5];
        let parsed = parse_tpdu(&deliver_tpdu_with_header(DCS_UCS2, 9, &ucs2)).unwrap();
        assert_eq!(parsed.text.as_deref(), Some("日"));
        assert_eq!(
            parsed.header_elements,
            [udh::Element::Concatenation16 {
                reference: 0x1234,
                total_parts: 2,
                part: 1
            }]
        );
        assert_eq!(parsed.user_data_header, ucs2[..7]);
    }

    #[test]
    fn ignored_metadata_does_not_hide_text_and_unknown_headers_do_not_guess_its_alphabet() {
        let ignored = [5, 0, 3, 0x7A, 0, 1, b'X'];
        let parsed = parse_tpdu(&deliver_tpdu_with_header(IDEN_ASCII_DCS, 7, &ignored)).unwrap();
        assert_eq!(parsed.text.as_deref(), Some("X"));
        assert!(matches!(
            parsed.header_elements[0],
            udh::Element::Ignored { .. }
        ));
        let unknown = [3, 0x70, 1, 0xFF, b'X'];
        let parsed = parse_tpdu(&deliver_tpdu_with_header(IDEN_ASCII_DCS, 5, &unknown)).unwrap();
        assert_eq!(parsed.text, None);
        assert_eq!(parsed.user_data, unknown);
        assert!(matches!(
            parsed.header_elements[0],
            udh::Element::Unknown { .. }
        ));
    }
}
