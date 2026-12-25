//! Interconnect ACCH uses CRC-29 over paired NTUs and CRC-19 for short headers.
//! For n NTUs, coded RS i occupies NTU i mod n at RS 2 + floor(i / n).

use super::{Acch, AcchMessage, FIRST_STOLEN_RS, MAX_SLOTS, STOLEN_RS};
use crate::crc::CrcWidth;
use crate::maps::{NTU_RS, StealCode};
use crate::rate12_block::{self, DecodedBlock};
use crate::scrambler::scramble_pdu;
use crate::{Bits, CodingError, SlotNumber};

const SLOT_STEP: u16 = 3;
const PAIR_SLOTS: usize = 2;
const FIRST_SLOT_RS: usize = STOLEN_RS.div_ceil(PAIR_SLOTS);
const MAX_INTERCONNECT_SLOTS: usize = MAX_SLOTS * PAIR_SLOTS;

pub const INTERCONNECT_SHORT_PDU_BITS: usize = 19;
pub const INTERCONNECT_SHORT_RS: usize = 41;

pub struct InterconnectShort;

impl InterconnectShort {
    pub fn encode(
        pdu: &Bits<INTERCONNECT_SHORT_PDU_BITS>,
        slot: SlotNumber,
    ) -> [i8; INTERCONNECT_SHORT_RS] {
        let mut scrambled = *pdu;
        scramble_pdu(&mut scrambled, slot);
        rate12_block::encode::<INTERCONNECT_SHORT_PDU_BITS, INTERCONNECT_SHORT_RS>(
            &scrambled,
            CrcWidth::Crc19,
        )
    }

    pub fn decode(
        symbols: &[f32; INTERCONNECT_SHORT_RS],
        variances: &[f32; INTERCONNECT_SHORT_RS],
        slot: SlotNumber,
    ) -> Result<DecodedBlock<INTERCONNECT_SHORT_PDU_BITS>, CodingError> {
        let mut decoded = rate12_block::decode::<INTERCONNECT_SHORT_RS, INTERCONNECT_SHORT_PDU_BITS>(
            symbols,
            variances,
            CrcWidth::Crc19,
        )?;
        scramble_pdu(&mut decoded.bits, slot);
        Ok(decoded)
    }
}

pub struct InterconnectAcchAssembler {
    previous: Option<SlotNumber>,
    count: usize,
    symbols: [[f32; FIRST_SLOT_RS]; MAX_INTERCONNECT_SLOTS],
    variances: [[f32; FIRST_SLOT_RS]; MAX_INTERCONNECT_SLOTS],
}

impl Default for InterconnectAcchAssembler {
    fn default() -> Self {
        Self::new()
    }
}

impl InterconnectAcchAssembler {
    pub fn new() -> Self {
        Self {
            previous: None,
            count: 0,
            symbols: [[0.0; FIRST_SLOT_RS]; MAX_INTERCONNECT_SLOTS],
            variances: [[0.0; FIRST_SLOT_RS]; MAX_INTERCONNECT_SLOTS],
        }
    }

    pub fn reset(&mut self) {
        self.previous = None;
        self.count = 0;
    }

    /// Supply every assigned 3:1 slot, including idle slots, in reception order.
    pub fn push(
        &mut self,
        ntu: &[f32; NTU_RS],
        variances: &[f32; NTU_RS],
        slot: SlotNumber,
        steal: StealCode,
    ) -> Option<Result<AcchMessage, CodingError>> {
        if self
            .previous
            .is_some_and(|previous| previous.wrapping_add(SLOT_STEP) != slot)
        {
            self.reset();
        }
        if steal == StealCode::NoSteal {
            self.reset();
            return None;
        }
        self.symbols[self.count]
            .copy_from_slice(&ntu[FIRST_STOLEN_RS..FIRST_STOLEN_RS + FIRST_SLOT_RS]);
        self.variances[self.count]
            .copy_from_slice(&variances[FIRST_STOLEN_RS..FIRST_STOLEN_RS + FIRST_SLOT_RS]);
        self.count += 1;
        self.previous = Some(slot);
        if steal == StealCode::StolenMoreFollow {
            if self.count == MAX_INTERCONNECT_SLOTS {
                self.reset();
            }
            return None;
        }
        let result = match self.count {
            1 => {
                let symbols = std::array::from_fn(|i| ntu[FIRST_STOLEN_RS + i]);
                let noise = std::array::from_fn(|i| variances[FIRST_STOLEN_RS + i]);
                Some(
                    InterconnectShort::decode(&symbols, &noise, slot)
                        .map(|decoded| AcchMessage::from_block(decoded, slot)),
                )
            }
            2 => Some(self.decode::<1, 51, 83>(slot)),
            4 => Some(self.decode::<2, 131, 166>(slot)),
            6 => Some(self.decode::<3, 211, 249>(slot)),
            8 => Some(self.decode::<4, 291, 332>(slot)),
            10 => Some(self.decode::<5, 371, 415>(slot)),
            12 => Some(self.decode::<6, 451, 498>(slot)),
            _ => Some(Err(CodingError::LengthNotMultiple {
                len: self.count,
                multiple: PAIR_SLOTS,
            })),
        };
        self.reset();
        result
    }

    fn decode<const M: usize, const P: usize, const N: usize>(
        &self,
        slot: SlotNumber,
    ) -> Result<AcchMessage, CodingError> {
        let symbols = std::array::from_fn(|row| {
            std::array::from_fn(|col| {
                let i = col * M + row;
                self.symbols[i % self.count][i / self.count]
            })
        });
        let noise = std::array::from_fn(|row| {
            std::array::from_fn(|col| {
                let i = col * M + row;
                self.variances[i % self.count][i / self.count]
            })
        });
        Acch::<M, P, N>::decode(&symbols, &noise, slot)
            .map(|decoded| AcchMessage::from_block(decoded, slot))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Acch1, FIRST_PDU_BITS};
    use super::*;
    use crate::Bits;

    fn pair(pdu: &Bits<FIRST_PDU_BITS>, last: SlotNumber) -> [[f32; NTU_RS]; PAIR_SLOTS] {
        let coded = Acch1::encode(pdu, last)[0];
        let mut ntus = [[0.0; NTU_RS]; PAIR_SLOTS];
        for (i, level) in coded.into_iter().enumerate() {
            ntus[i % PAIR_SLOTS][FIRST_STOLEN_RS + i / PAIR_SLOTS] = f32::from(level);
        }
        ntus
    }

    fn check_length<const M: usize, const P: usize, const N: usize>() {
        let slots = M * PAIR_SLOTS;
        let first = SlotNumber::new(SlotNumber::COUNT as u32 - 9).unwrap();
        let last = first.wrapping_add(SLOT_STEP * (slots - 1) as u16);
        let pdu = Bits::<P>::from_fn(|i| (i * 7 + 1) % 11 < 5);
        let coded = Acch::<M, P, N>::encode(&pdu, last);
        let mut ntus = vec![[0.0; NTU_RS]; slots];
        for i in 0..N {
            ntus[i % slots][FIRST_STOLEN_RS + i / slots] = f32::from(coded[i % M][i / M]);
        }
        let mut assembler = InterconnectAcchAssembler::new();
        for (i, ntu) in ntus.iter().enumerate() {
            let code = if i + 1 == slots {
                StealCode::StolenLast
            } else {
                StealCode::StolenMoreFollow
            };
            let result = assembler.push(
                ntu,
                &[0.5; NTU_RS],
                first.wrapping_add(SLOT_STEP * i as u16),
                code,
            );
            if i + 1 == slots {
                let message = result.unwrap().unwrap();
                assert_eq!(message.bits(), pdu.as_slice());
                assert_eq!(message.last_slot, last);
            } else {
                assert!(result.is_none());
            }
        }
    }

    #[test]
    fn interconnect_retains_all_fragments_of_long_messages_across_slot_wrap() {
        check_length::<1, 51, 83>();
        check_length::<2, 131, 166>();
        check_length::<3, 211, 249>();
        check_length::<4, 291, 332>();
        check_length::<5, 371, 415>();
        check_length::<6, 451, 498>();
    }

    #[test]
    fn two_slot_interconnect_resets_gaps_idle_and_crc_failure_across_wrap() {
        let first = SlotNumber::new(SlotNumber::COUNT as u32 - 3).unwrap();
        let last = first.wrapping_add(SLOT_STEP);
        let pdu = Bits::from_fn(|i| i % 5 == 1);
        let ntus = pair(&pdu, last);
        let mut assembler = InterconnectAcchAssembler::new();
        let noise = [0.5; NTU_RS];
        let more = StealCode::StolenMoreFollow;
        let end = StealCode::StolenLast;
        assert!(
            assembler
                .push(&ntus[1], &noise, last, end)
                .unwrap()
                .is_err()
        );
        assert!(assembler.push(&ntus[0], &noise, first, more).is_none());
        assert!(
            assembler
                .push(&ntus[1], &noise, last.wrapping_add(SLOT_STEP), end)
                .unwrap()
                .is_err()
        );
        assembler.push(&ntus[0], &noise, first, more);
        assembler.push(&ntus[0], &noise, first, StealCode::NoSteal);
        assert!(
            assembler
                .push(&ntus[1], &noise, last, end)
                .unwrap()
                .is_err()
        );
        assembler.push(&ntus[0], &noise, first, more);
        let mut invalid = ntus[1];
        invalid[FIRST_STOLEN_RS] = f32::NAN;
        assert!(
            assembler
                .push(&invalid, &noise, last, end)
                .unwrap()
                .is_err()
        );
        let mut word =
            crate::rate12_block::codeword::<FIRST_PDU_BITS, STOLEN_RS>(&pdu, super::super::CRC);
        word.set(FIRST_PDU_BITS, word[FIRST_PDU_BITS] == 0);
        let coded = crate::trellis::encode(&word);
        let mut corrupt = [[0.0; NTU_RS]; PAIR_SLOTS];
        for (i, level) in coded.into_iter().enumerate() {
            corrupt[i % PAIR_SLOTS][FIRST_STOLEN_RS + i / PAIR_SLOTS] = f32::from(level);
        }
        assembler.push(&corrupt[0], &noise, first, more);
        assert!(matches!(
            assembler.push(&corrupt[1], &noise, last, end).unwrap(),
            Err(CodingError::CrcMismatch { .. })
        ));
        assembler.push(&ntus[0], &noise, first, more);
        let result = assembler
            .push(&ntus[1], &noise, last, end)
            .unwrap()
            .unwrap();
        assert_eq!(result.bits(), pdu.as_slice());
        assert_eq!(result.last_slot, last);
        assert_eq!(result.metric, 0.0);
    }

    #[test]
    fn short_ack_round_trip_checks_crc_and_slot_number_across_wrap() {
        let slot = SlotNumber::new(SlotNumber::COUNT as u32 - 1).unwrap();
        let mut pdu = Bits::<INTERCONNECT_SHORT_PDU_BITS>::zeros();
        pdu.set_uint(3, 8, 0x81);
        let rs = InterconnectShort::encode(&pdu, slot).map(f32::from);
        let decoded = InterconnectShort::decode(&rs, &[0.5; INTERCONNECT_SHORT_RS], slot).unwrap();
        assert_eq!(decoded.bits, pdu);
        let wrong =
            InterconnectShort::decode(&rs, &[0.5; INTERCONNECT_SHORT_RS], slot.wrapping_add(1))
                .unwrap();
        assert_ne!(wrong.bits, pdu);
        let mut scrambled = pdu;
        scramble_pdu(&mut scrambled, slot);
        let mut word = rate12_block::codeword::<INTERCONNECT_SHORT_PDU_BITS, INTERCONNECT_SHORT_RS>(
            &scrambled,
            CrcWidth::Crc19,
        );
        word.set(
            INTERCONNECT_SHORT_PDU_BITS,
            word[INTERCONNECT_SHORT_PDU_BITS] == 0,
        );
        assert!(matches!(
            InterconnectShort::decode(
                &crate::trellis::encode(&word).map(f32::from),
                &[0.5; INTERCONNECT_SHORT_RS],
                slot
            ),
            Err(CodingError::CrcMismatch {
                width: CrcWidth::Crc19,
                ..
            })
        ));
    }
}
