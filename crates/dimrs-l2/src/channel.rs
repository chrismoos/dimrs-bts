//! Channels and 8-bit channel identifiers (STD-32 §4.2.2.3, Eq. 4.2.2.3-1, Table 4.2.2.3-1).
//!
//! A channel is the set of slots with `SN mod interleave = offset`. The channel identifier is a
//! prefix code, MSB first:
//!
//! | Bits | Interleave | Offset bits |
//! |---|---|---|
//! | 0001 0000 | 1 | none |
//! | 0001 01nn, 0001 10nn, 0001 11nn | 2, 3, 4 | 2 |
//! | 0010 0nnn, 0010 1nnn, 0011 0nnn, 0011 1nnn | 5, 6, 7, 8 | 3 |
//! | 0100 nnnn … 1000 nnnn | 9, 10, 12, 14, 16 | 4 |
//! | 101n nnnn, 110n nnnn, 111n nnnn | 18, 20, 24 | 5 |
//!
//! US iDEN deviates for 6:1 traffic channels:
//! Group Call Grants use $22, $23, $25 and an interconnect Assignment Command uses $31 for
//! channels with SDBs at (6, 2), (6, 3), (6, 5) and (6, 1). The table reads those as
//! interleave 5 and 7. [`ChannelIdTable::UsIden`] applies the four codes and the table
//! everywhere else.

use serde::Serialize;

use dimrs_coding::SlotNumber;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Channel {
    pub interleave: u8,
    /// Can exceed `interleave − 1` for identifiers with an offset field that is wider than needed.
    pub offset: u8,
}

impl Channel {
    /// STD-32 Eq. 4.2.2.3-1 channels share slots when their offsets agree modulo gcd of their interleaves.
    pub fn overlaps(self, other: Self) -> bool {
        if self.interleave == 0
            || other.interleave == 0
            || self.offset >= self.interleave
            || other.offset >= other.interleave
        {
            return false;
        }
        let mut a = self.interleave;
        let mut b = other.interleave;
        while b != 0 {
            (a, b) = (b, a % b);
        }
        self.offset % a == other.offset % a
    }

    pub fn contains(&self, sn: SlotNumber) -> bool {
        sn.get() % u16::from(self.interleave) == u16::from(self.offset)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub enum ChannelIdTable {
    /// Table 4.2.2.3-1 as written.
    Std32,
    /// Table 4.2.2.3-1 with the US iDEN 6:1 traffic codes.
    #[default]
    UsIden,
}

/// Identifier for interleave 1 (Table 4.2.2.3-1).
const INTERLEAVE_1_IDENTIFIER: u8 = 0b0001_0000;

/// (prefix, prefix length in bits, interleave). The remaining low bits are the offset.
const PREFIXES: [(u8, u32, u8); 15] = [
    (0b000101, 6, 2),
    (0b000110, 6, 3),
    (0b000111, 6, 4),
    (0b00100, 5, 5),
    (0b00101, 5, 6),
    (0b00110, 5, 7),
    (0b00111, 5, 8),
    (0b0100, 4, 9),
    (0b0101, 4, 10),
    (0b0110, 4, 12),
    (0b0111, 4, 14),
    (0b1000, 4, 16),
    (0b101, 3, 18),
    (0b110, 3, 20),
    (0b111, 3, 24),
];

/// US iDEN 6:1 traffic channel identifiers.
const US_TRAFFIC_INTERLEAVE: u8 = 6;
const US_DISPATCH_OFFSET_2_IDENTIFIER: u8 = 0x22;
const US_DISPATCH_OFFSET_3_IDENTIFIER: u8 = 0x23;
const US_DISPATCH_OFFSET_5_IDENTIFIER: u8 = 0x25;
const US_INTERCONNECT_OFFSET_1_IDENTIFIER: u8 = 0x31;
const US_TRAFFIC_IDENTIFIERS: [(u8, u8); 4] = [
    (US_DISPATCH_OFFSET_2_IDENTIFIER, 2),
    (US_DISPATCH_OFFSET_3_IDENTIFIER, 3),
    (US_DISPATCH_OFFSET_5_IDENTIFIER, 5),
    (US_INTERCONNECT_OFFSET_1_IDENTIFIER, 1),
];

impl ChannelIdTable {
    pub fn decode(self, octet: u8) -> Option<Channel> {
        if self == Self::UsIden
            && let Some(&(_, offset)) = US_TRAFFIC_IDENTIFIERS.iter().find(|(id, _)| *id == octet)
        {
            return Some(Channel {
                interleave: US_TRAFFIC_INTERLEAVE,
                offset,
            });
        }
        decode_std32(octet)
    }
}

fn decode_std32(octet: u8) -> Option<Channel> {
    if octet == INTERLEAVE_1_IDENTIFIER {
        return Some(Channel {
            interleave: 1,
            offset: 0,
        });
    }
    PREFIXES.iter().find_map(|&(prefix, len, interleave)| {
        let offset_bits = u8::BITS - len;
        (octet >> offset_bits == prefix).then(|| Channel {
            interleave,
            offset: octet & ((1 << offset_bits) - 1),
        })
    })
}

pub fn encode_std32(channel: Channel) -> Option<u8> {
    (0..=u8::MAX).find(|&octet| decode_std32(octet) == Some(channel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_overlap_matches_the_slots_for_divisible_and_coprime_interleaves() {
        for first in [3, 4, 6, 7, 12, 24] {
            for second in [3, 4, 6, 7, 12, 24] {
                for first_offset in 0..first {
                    for second_offset in 0..second {
                        let a = Channel {
                            interleave: first,
                            offset: first_offset,
                        };
                        let b = Channel {
                            interleave: second,
                            offset: second_offset,
                        };
                        let expected = (0..u32::from(first) * u32::from(second)).any(|slot| {
                            a.contains(SlotNumber::new(slot).unwrap())
                                && b.contains(SlotNumber::new(slot).unwrap())
                        });
                        assert_eq!(a.overlaps(b), expected, "{a:?} {b:?}");
                    }
                }
            }
        }
        assert!(
            !Channel {
                interleave: 6,
                offset: 7
            }
            .overlaps(Channel {
                interleave: 12,
                offset: 1
            })
        );
    }

    #[test]
    fn std32_table_reads_prefix_and_offset() {
        let ch = |interleave, offset| Some(Channel { interleave, offset });
        assert_eq!(ChannelIdTable::Std32.decode(0x10), ch(1, 0));
        assert_eq!(ChannelIdTable::Std32.decode(0x23), ch(5, 3));
        assert_eq!(ChannelIdTable::Std32.decode(0x69), ch(12, 9));
        assert_eq!(ChannelIdTable::Std32.decode(0xFF), ch(24, 31));
        assert_eq!(ChannelIdTable::Std32.decode(0x0F), None);
        assert_eq!(ChannelIdTable::Std32.decode(0x11), None);
    }

    #[test]
    fn us_table_reads_the_six_to_one_codes() {
        let ch = |offset| {
            Some(Channel {
                interleave: 6,
                offset,
            })
        };
        assert_eq!(ChannelIdTable::UsIden.decode(0x22), ch(2));
        assert_eq!(ChannelIdTable::UsIden.decode(0x23), ch(3));
        assert_eq!(ChannelIdTable::UsIden.decode(0x25), ch(5));
        assert_eq!(ChannelIdTable::UsIden.decode(0x31), ch(1));
        assert_eq!(
            ChannelIdTable::UsIden.decode(0x6B),
            ChannelIdTable::Std32.decode(0x6B)
        );
    }

    #[test]
    fn encode_inverts_decode() {
        for octet in 0..=u8::MAX {
            if let Some(c) = decode_std32(octet) {
                assert_eq!(encode_std32(c), Some(octet));
            }
        }
    }

    #[test]
    fn channel_membership_is_sn_mod_interleave() {
        let c = Channel {
            interleave: 12,
            offset: 9,
        };
        assert!(c.contains(SlotNumber::new(12_369).unwrap()));
        assert!(!c.contains(SlotNumber::new(12_370).unwrap()));
    }
}
