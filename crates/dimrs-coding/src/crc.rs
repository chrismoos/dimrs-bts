//! Error-detecting codes (STD-32 §4.2.6.4).
//!
//! The CRC is the remainder of [x^r·M(x) + I(x)] / G(x), with I(x) the all-ones polynomial of
//! degree r − 1. Bitwise that is a shift register with initial value 0, the message clocked in
//! first bit first, and the final register XORed with all ones. The r CRC bits follow the message
//! MSB first. Messages are not octet-aligned (37, 88, 291 bits), so the register runs per bit.
//!
//! The CRC covers the scrambled PDU bits: the transmit chain is scramble, CRC, FEC.
//!
//! | Width | G(x) | Used on |
//! |---|---|---|
//! | 16 | x¹⁶ + x¹² + x⁵ + 1 | SDB |
//! | 19 | x¹⁹ + x⁵ + x² + x + 1 | UL PCCH / TCCH |
//! | 21 | x²¹ + x¹⁴ + x⁷ + x² + 1 | DL PCCH / TCCH |
//! | 29 | x²⁹ + x²³ + x¹⁰ + x⁹ + x⁵ + x⁴ + x³ + x² + 1 | DCCH / ACCH |

use std::fmt;

/// The four CRC generators of STD-32 Table 4.2.6.4-1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CrcWidth {
    Crc16,
    Crc19,
    Crc21,
    Crc29,
}

impl CrcWidth {
    pub const fn bits(self) -> usize {
        match self {
            Self::Crc16 => 16,
            Self::Crc19 => 19,
            Self::Crc21 => 21,
            Self::Crc29 => 29,
        }
    }

    /// G(x) without the x^r term, bit i = coefficient of x^i.
    pub const fn poly(self) -> u32 {
        match self {
            Self::Crc16 => 0x1021,
            Self::Crc19 => 0x0_0027,
            Self::Crc21 => 0x00_4085,
            Self::Crc29 => 0x0080_063D,
        }
    }

    const fn mask(self) -> u32 {
        (1 << self.bits()) - 1
    }
}

impl fmt::Display for CrcWidth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CRC-{}", self.bits())
    }
}

/// CRC of `message` (one bit per byte, 0 or 1, first bit first).
pub fn crc(message: &[u8], width: CrcWidth) -> u32 {
    let top = width.bits() - 1;
    let mask = width.mask();
    let poly = width.poly();
    let mut reg = 0u32;
    for &bit in message {
        let feedback = ((reg >> top) & 1) ^ u32::from(bit & 1);
        reg = (reg << 1) & mask;
        if feedback == 1 {
            reg ^= poly;
        }
    }
    reg ^ mask
}

pub fn received_crc(block: &[u8], info_len: usize, width: CrcWidth) -> u32 {
    block[info_len..info_len + width.bits()]
        .iter()
        .fold(0, |acc, &b| (acc << 1) | u32::from(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [CrcWidth; 4] = [
        CrcWidth::Crc16,
        CrcWidth::Crc19,
        CrcWidth::Crc21,
        CrcWidth::Crc29,
    ];

    #[test]
    fn empty_message_gives_all_ones() {
        for w in ALL {
            assert_eq!(crc(&[], w), w.mask());
        }
    }

    #[test]
    fn single_one_bit_gives_inverted_generator() {
        for w in ALL {
            assert_eq!(crc(&[1], w), w.poly() ^ w.mask());
        }
    }

    #[test]
    fn every_crc_width_matches_the_expected_value() {
        let msg: Vec<u8> = "0000100100011010001010110011110001001"
            .bytes()
            .map(|c| c - b'0')
            .collect();
        assert_eq!(crc(&msg, CrcWidth::Crc16), 40317);
        assert_eq!(crc(&msg, CrcWidth::Crc19), 158644);
        assert_eq!(crc(&msg, CrcWidth::Crc21), 1608755);
        assert_eq!(crc(&msg, CrcWidth::Crc29), 476635348);
    }

    #[test]
    fn crc_detects_every_single_bit_error() {
        let msg: Vec<u8> = (0..88).map(|i| ((i * 7 + 3) % 5 % 2) as u8).collect();
        for w in ALL {
            let good = crc(&msg, w);
            for i in 0..msg.len() {
                let mut m = msg.clone();
                m[i] ^= 1;
                assert_ne!(crc(&m, w), good, "{w} missed bit {i}");
            }
        }
    }

    #[test]
    fn received_crc_reads_msb_first() {
        let block = [1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1];
        assert_eq!(received_crc(&block, 2, CrcWidth::Crc16), 0x8003);
    }
}
