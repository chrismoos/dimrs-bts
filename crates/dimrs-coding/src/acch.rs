//! STD-32 §4.2.4.2(5) and Table 4.2.6.8-3 spread ACCH signaling over one to six NTUs.
//! §4.2.6.3 seeds scrambling from the last slot holding the PDU.

mod assembler;
mod interconnect;

pub use assembler::{AcchMessage, DispatchAcchAssembler};
pub use interconnect::{
    INTERCONNECT_SHORT_PDU_BITS, INTERCONNECT_SHORT_RS, InterconnectAcchAssembler,
    InterconnectShort,
};

use crate::crc::CrcWidth;
use crate::maps::{NTU_RS, STEAL_CODE_NTU_INDEX, StealCode};
use crate::rate12_block::{self, DecodedBlock};
use crate::scrambler::scramble_pdu;
use crate::{Bits, CodingError, SlotNumber};

pub const STOLEN_RS: usize = 83;
const FIRST_STOLEN_RS: usize = 2;
const FIRST_PDU_BITS: usize = 51;
const ADDITIONAL_PDU_BITS: usize = 80;
const FLUSH_BITS_PER_SLOT: usize = 3;
const MAX_SLOTS: usize = 6;
const CRC: CrcWidth = CrcWidth::Crc29;

pub struct Acch<const SLOTS: usize, const PDU_BITS: usize, const CODED_RS: usize>;

pub type Acch1 = Acch<1, 51, 83>;
pub type Acch2 = Acch<2, 131, 166>;
pub type Acch3 = Acch<3, 211, 249>;
pub type Acch4 = Acch<4, 291, 332>;
pub type Acch5 = Acch<5, 371, 415>;
pub type Acch6 = Acch<6, 451, 498>;

impl<const SLOTS: usize, const PDU_BITS: usize, const CODED_RS: usize>
    Acch<SLOTS, PDU_BITS, CODED_RS>
{
    const VALID: () = {
        assert!(SLOTS >= 1 && SLOTS <= MAX_SLOTS);
        assert!(PDU_BITS == FIRST_PDU_BITS + ADDITIONAL_PDU_BITS * (SLOTS - 1));
        assert!(CODED_RS == STOLEN_RS * SLOTS);
        assert!(PDU_BITS + CRC.bits() + FLUSH_BITS_PER_SLOT * SLOTS == CODED_RS);
    };

    pub fn encode(pdu: &Bits<PDU_BITS>, last_slot: SlotNumber) -> [[i8; STOLEN_RS]; SLOTS] {
        let () = Self::VALID;
        let mut scrambled = *pdu;
        scramble_pdu(&mut scrambled, last_slot);
        let coded = rate12_block::encode::<PDU_BITS, CODED_RS>(&scrambled, CRC);
        std::array::from_fn(|slot| std::array::from_fn(|symbol| coded[symbol * SLOTS + slot]))
    }

    pub fn decode(
        symbols: &[[f32; STOLEN_RS]; SLOTS],
        variances: &[[f32; STOLEN_RS]; SLOTS],
        last_slot: SlotNumber,
    ) -> Result<DecodedBlock<PDU_BITS>, CodingError> {
        let () = Self::VALID;
        let coded = std::array::from_fn::<_, CODED_RS, _>(|i| symbols[i % SLOTS][i / SLOTS]);
        let noise = std::array::from_fn::<_, CODED_RS, _>(|i| variances[i % SLOTS][i / SLOTS]);
        let mut decoded = rate12_block::decode::<CODED_RS, PDU_BITS>(&coded, &noise, CRC)?;
        scramble_pdu(&mut decoded.bits, last_slot);
        Ok(decoded)
    }

    /// STD-32 steal positions apply to dispatch TCH, not the US single-user format.
    pub fn overlay_dispatch(symbols: &[[i8; STOLEN_RS]; SLOTS], ntus: &mut [[i8; NTU_RS]; SLOTS]) {
        let () = Self::VALID;
        for (index, (ntu, stolen)) in ntus.iter_mut().zip(symbols).enumerate() {
            ntu[FIRST_STOLEN_RS..FIRST_STOLEN_RS + STOLEN_RS].copy_from_slice(stolen);
            let code = if index + 1 == SLOTS {
                StealCode::StolenLast
            } else {
                StealCode::StolenMoreFollow
            };
            for (&at, level) in STEAL_CODE_NTU_INDEX.iter().zip(code.levels()) {
                ntu[at] = level;
            }
        }
    }

    /// NTUs must belong to one PTU in channel order, ending with the last-steal code.
    pub fn decode_dispatch(
        ntus: &[[f32; NTU_RS]; SLOTS],
        variances: &[[f32; NTU_RS]; SLOTS],
        last_slot: SlotNumber,
    ) -> Result<DecodedBlock<PDU_BITS>, CodingError> {
        let symbols =
            std::array::from_fn(|slot| std::array::from_fn(|i| ntus[slot][FIRST_STOLEN_RS + i]));
        let noise = std::array::from_fn(|slot| {
            std::array::from_fn(|i| variances[slot][FIRST_STOLEN_RS + i])
        });
        Self::decode(&symbols, &noise, last_slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check<const M: usize, const P: usize, const N: usize>() {
        let pdu = Bits::<P>::from_fn(|i| (i * 13 + 5) % 7 < 3);
        let last = SlotNumber::new(239).unwrap();
        let symbols = Acch::<M, P, N>::encode(&pdu, last);
        let mut ntus = [[1; NTU_RS]; M];
        Acch::<M, P, N>::overlay_dispatch(&symbols, &mut ntus);
        for (slot, ntu) in ntus.iter().enumerate() {
            let expected = if slot + 1 == M {
                StealCode::StolenLast
            } else {
                StealCode::StolenMoreFollow
            };
            assert_eq!(STEAL_CODE_NTU_INDEX.map(|i| ntu[i]), expected.levels());
            assert!(
                ntu[FIRST_STOLEN_RS + STOLEN_RS..STEAL_CODE_NTU_INDEX[2]]
                    .iter()
                    .all(|&v| v == 1)
            );
        }
        let ntus = ntus.map(|ntu| ntu.map(f32::from));
        let variances = [[0.5; NTU_RS]; M];
        let decoded = Acch::<M, P, N>::decode_dispatch(&ntus, &variances, last).unwrap();
        assert_eq!(decoded.bits, pdu);
        assert_eq!(decoded.metric, 0.0);
        let wrong_slot =
            Acch::<M, P, N>::decode_dispatch(&ntus, &variances, last.wrapping_add(1)).unwrap();
        assert_ne!(wrong_slot.bits, pdu);
    }

    #[test]
    fn all_six_acch_lengths_round_trip_without_overwriting_voice_symbols() {
        check::<1, 51, 83>();
        check::<2, 131, 166>();
        check::<3, 211, 249>();
        check::<4, 291, 332>();
        check::<5, 371, 415>();
        check::<6, 451, 498>();
    }

    #[test]
    fn four_slot_acch_matches_the_validated_dcch_codeword_in_four_separate_ntus() {
        let pdu = crate::dcch::DcchPdu::from_fn(|i| i % 3 == 1);
        let last = SlotNumber::new(500).unwrap();
        let dcch = crate::dcch::encode_dcch_ntu(&pdu, last);
        let acch = Acch4::encode(&pdu, last);
        for (slot, stolen) in acch.iter().enumerate() {
            let start = FIRST_STOLEN_RS + slot * STOLEN_RS;
            assert_eq!(stolen.as_slice(), &dcch[start..start + STOLEN_RS]);
        }
    }

    #[test]
    fn nonfinite_stolen_symbols_are_rejected() {
        let mut symbols = [[0.0; STOLEN_RS]; 2];
        symbols[1][5] = f32::NAN;
        assert!(matches!(
            Acch2::decode(
                &symbols,
                &[[1.0; STOLEN_RS]; 2],
                SlotNumber::new(0).unwrap()
            ),
            Err(CodingError::NonFiniteInput { .. })
        ));
    }
}
