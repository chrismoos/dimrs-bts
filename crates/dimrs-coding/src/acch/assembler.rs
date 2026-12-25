use std::num::NonZeroU16;

use super::{Acch, FIRST_STOLEN_RS, MAX_SLOTS, STOLEN_RS};
use crate::maps::{NTU_RS, StealCode};
use crate::{Bits, CodingError, SlotNumber};

const MAX_PDU_BITS: usize = 451;

#[derive(Debug, Clone, PartialEq)]
pub struct AcchMessage {
    bits: Bits<MAX_PDU_BITS>,
    length: usize,
    pub metric: f32,
    pub last_slot: SlotNumber,
}

impl AcchMessage {
    pub(super) fn from_block<const PDU_BITS: usize>(
        decoded: crate::rate12_block::DecodedBlock<PDU_BITS>,
        last_slot: SlotNumber,
    ) -> Self {
        const { assert!(PDU_BITS <= MAX_PDU_BITS) };
        Self {
            bits: Bits::from_fn(|i| i < PDU_BITS && decoded.bits[i] == 1),
            length: PDU_BITS,
            metric: decoded.metric,
            last_slot,
        }
    }

    pub fn bits(&self) -> &[u8] {
        &self.bits.as_slice()[..self.length]
    }
}

pub struct DispatchAcchAssembler {
    symbols: [[f32; STOLEN_RS]; MAX_SLOTS],
    variances: [[f32; STOLEN_RS]; MAX_SLOTS],
    count: usize,
    previous: Option<SlotNumber>,
    slot_step: NonZeroU16,
}

impl DispatchAcchAssembler {
    pub fn new(slot_step: NonZeroU16) -> Self {
        Self {
            symbols: [[0.0; STOLEN_RS]; MAX_SLOTS],
            variances: [[0.0; STOLEN_RS]; MAX_SLOTS],
            count: 0,
            previous: None,
            slot_step,
        }
    }

    pub fn reset(&mut self) {
        self.count = 0;
        self.previous = None;
    }

    /// Supply every assigned channel slot, including no-steal slots, in reception order.
    pub fn push(
        &mut self,
        ntu: &[f32; NTU_RS],
        variances: &[f32; NTU_RS],
        slot: SlotNumber,
        steal: StealCode,
    ) -> Option<Result<AcchMessage, CodingError>> {
        if self
            .previous
            .is_some_and(|previous| previous.wrapping_add(self.slot_step.get()) != slot)
        {
            self.reset();
        }
        if steal == StealCode::NoSteal {
            self.reset();
            return None;
        }
        self.symbols[self.count]
            .copy_from_slice(&ntu[FIRST_STOLEN_RS..FIRST_STOLEN_RS + STOLEN_RS]);
        self.variances[self.count]
            .copy_from_slice(&variances[FIRST_STOLEN_RS..FIRST_STOLEN_RS + STOLEN_RS]);
        self.count += 1;
        self.previous = Some(slot);
        if steal == StealCode::StolenMoreFollow {
            if self.count == MAX_SLOTS {
                self.reset();
            }
            return None;
        }
        let result = match self.count {
            1 => self.decode::<1, 51, 83>(slot),
            2 => self.decode::<2, 131, 166>(slot),
            3 => self.decode::<3, 211, 249>(slot),
            4 => self.decode::<4, 291, 332>(slot),
            5 => self.decode::<5, 371, 415>(slot),
            6 => self.decode::<6, 451, 498>(slot),
            _ => unreachable!("ACCH slot count is bounded before appending"),
        };
        self.reset();
        Some(result)
    }

    fn decode<const M: usize, const P: usize, const N: usize>(
        &self,
        slot: SlotNumber,
    ) -> Result<AcchMessage, CodingError> {
        let symbols = std::array::from_fn(|i| self.symbols[i]);
        let variances = std::array::from_fn(|i| self.variances[i]);
        let decoded = Acch::<M, P, N>::decode(&symbols, &variances, slot)?;
        Ok(AcchMessage {
            bits: Bits::from_fn(|i| i < P && decoded.bits[i] == 1),
            length: P,
            metric: decoded.metric,
            last_slot: slot,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acch::{Acch1, Acch2};

    #[test]
    fn two_slot_message_reassembles_across_slot_number_wrap_and_resets_after_completion() {
        let first = SlotNumber::new(SlotNumber::COUNT as u32 - 3).unwrap();
        let last = first.wrapping_add(6);
        let pdu = Bits::from_fn(|i| i % 3 == 1);
        let coded = Acch2::encode(&pdu, last);
        let mut ntus = [[1; NTU_RS]; 2];
        Acch2::overlay_dispatch(&coded, &mut ntus);
        let ntus = ntus.map(|ntu| ntu.map(f32::from));
        let mut assembler = DispatchAcchAssembler::new(NonZeroU16::new(6).unwrap());
        let noise = [0.5; NTU_RS];
        assert!(
            assembler
                .push(&ntus[0], &noise, first, StealCode::StolenMoreFollow)
                .is_none()
        );
        let message = assembler
            .push(&ntus[1], &noise, last, StealCode::StolenLast)
            .unwrap()
            .unwrap();
        assert_eq!(message.bits(), pdu.as_slice());
        assert_eq!(message.last_slot, last);
        assert_eq!(assembler.count, 0);
    }

    #[test]
    fn crc_failure_does_not_contaminate_the_next_message() {
        let slot = SlotNumber::new(0).unwrap();
        let mut assembler = DispatchAcchAssembler::new(NonZeroU16::new(6).unwrap());
        let noise = [0.5; NTU_RS];
        let pdu = Bits::<51>::zeros();
        let mut word = crate::rate12_block::codeword::<51, 83>(&pdu, crate::crc::CrcWidth::Crc29);
        word.set(51, word[51] == 0);
        let corrupted = [crate::trellis::encode(&word)];
        let mut ntus = [[1; NTU_RS]; 1];
        Acch1::overlay_dispatch(&corrupted, &mut ntus);
        let failed = assembler
            .push(&ntus[0].map(f32::from), &noise, slot, StealCode::StolenLast)
            .unwrap();
        assert!(matches!(failed, Err(CodingError::CrcMismatch { .. })));
        let next = slot.wrapping_add(6);
        Acch1::overlay_dispatch(&Acch1::encode(&pdu, next), &mut ntus);
        let decoded = assembler
            .push(&ntus[0].map(f32::from), &noise, next, StealCode::StolenLast)
            .unwrap()
            .unwrap();
        assert_eq!(decoded.bits(), pdu.as_slice());
    }

    #[test]
    fn gaps_no_steal_and_overlong_blocks_do_not_contaminate_the_next_message() {
        let step = NonZeroU16::new(6).unwrap();
        let noise = [0.5; NTU_RS];
        for mode in 0..3 {
            let mut assembler = DispatchAcchAssembler::new(step);
            let start = SlotNumber::new(0).unwrap();
            assert!(
                assembler
                    .push(&[3.0; NTU_RS], &noise, start, StealCode::StolenMoreFollow)
                    .is_none()
            );
            let last = match mode {
                0 => start.wrapping_add(12),
                1 => {
                    assert!(
                        assembler
                            .push(
                                &[3.0; NTU_RS],
                                &noise,
                                start.wrapping_add(6),
                                StealCode::NoSteal
                            )
                            .is_none()
                    );
                    start.wrapping_add(12)
                }
                _ => {
                    for n in 1..MAX_SLOTS {
                        assert!(
                            assembler
                                .push(
                                    &[3.0; NTU_RS],
                                    &noise,
                                    start.wrapping_add(n as u16 * step.get()),
                                    StealCode::StolenMoreFollow
                                )
                                .is_none()
                        );
                    }
                    start.wrapping_add(MAX_SLOTS as u16 * step.get())
                }
            };
            let pdu = Bits::from_fn(|i| i % 2 == 0);
            let coded = Acch1::encode(&pdu, last);
            let mut ntus = [[1; NTU_RS]; 1];
            Acch1::overlay_dispatch(&coded, &mut ntus);
            let message = assembler
                .push(&ntus[0].map(f32::from), &noise, last, StealCode::StolenLast)
                .unwrap()
                .unwrap();
            assert_eq!(message.bits(), pdu.as_slice());
        }
    }
}
