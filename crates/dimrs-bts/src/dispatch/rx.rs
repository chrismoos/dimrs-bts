use std::num::NonZeroU16;

use dimrs_coding::SlotNumber;
use dimrs_coding::acch::{AcchMessage, DispatchAcchAssembler, InterconnectAcchAssembler};
use dimrs_coding::maps::StealCode;
use dimrs_l2::dcch_frame::{MAX_CONTROL_OCTETS, SAPI_SIGNALLING};
use dimrs_l2::{DcchControl, DcchFrame, DcchFrameOutcome, DcchLink};
use dimrs_rx::BasicSlotBurst;

use crate::BtsError;

const SAPI_BITS: usize = 3;
const HEADER_OCTETS: usize = 2;
const MIN_STEAL_AMPLITUDE: f32 = 0.5;
const PAM_OUTER_BOUNDARY: f32 = 2.0;
const PAM_LEVELS: [i8; 4] = [-3, -1, 1, 3];
const NS_SHIFT: u32 = 4;

pub(crate) struct DispatchRx {
    assembler: SignalingAssembler,
    link: DcchLink,
    last_speech: Option<SlotNumber>,
}

enum SignalingAssembler {
    Paired(InterconnectAcchAssembler),
    Dispatch(DispatchAcchAssembler),
}

impl SignalingAssembler {
    fn reset(&mut self) {
        match self {
            Self::Paired(assembler) => assembler.reset(),
            Self::Dispatch(assembler) => assembler.reset(),
        }
    }

    fn push(
        &mut self,
        burst: &BasicSlotBurst,
        sn: SlotNumber,
        steal: StealCode,
    ) -> Option<Result<AcchMessage, dimrs_coding::CodingError>> {
        match self {
            Self::Paired(assembler) => assembler.push(&burst.ntu_rs, &burst.ntu_var, sn, steal),
            Self::Dispatch(assembler) => assembler.push(&burst.ntu_rs, &burst.ntu_var, sn, steal),
        }
    }
}

pub(crate) struct DispatchMessage {
    pub sapi: u8,
    pub octets: Vec<u8>,
}

impl DispatchRx {
    pub fn new(interleave: NonZeroU16) -> Self {
        Self {
            assembler: if interleave.get() == crate::traffic::VSELP_8000_INTERLEAVE_SLOTS {
                SignalingAssembler::Paired(InterconnectAcchAssembler::new())
            } else {
                SignalingAssembler::Dispatch(DispatchAcchAssembler::new(interleave))
            },
            link: DcchLink::new(),
            last_speech: None,
        }
    }

    pub fn reset(&mut self) {
        self.assembler.reset();
        self.link = DcchLink::new();
        self.last_speech = None;
    }

    pub fn speech(
        &mut self,
        burst: &BasicSlotBurst,
        sn: SlotNumber,
    ) -> Option<[i8; dimrs_coding::maps::NTU_RS]> {
        if self.last_speech == Some(sn)
            || !burst
                .steal_code
                .iter()
                .all(|level| level.is_finite() && *level < -MIN_STEAL_AMPLITUDE)
            || burst.ntu_rs.iter().any(|level| !level.is_finite())
        {
            return None;
        }
        let mut ntu = burst.ntu_rs.map(|value| {
            if value < -PAM_OUTER_BOUNDARY {
                PAM_LEVELS[0]
            } else if value < 0.0 {
                PAM_LEVELS[1]
            } else if value < PAM_OUTER_BOUNDARY {
                PAM_LEVELS[2]
            } else {
                PAM_LEVELS[3]
            }
        });
        for (at, level) in dimrs_coding::maps::STEAL_CODE_NTU_INDEX
            .into_iter()
            .zip(StealCode::NoSteal.levels())
        {
            ntu[at] = level;
        }
        self.last_speech = Some(sn);
        Some(ntu)
    }

    pub fn push(
        &mut self,
        burst: &BasicSlotBurst,
        sn: SlotNumber,
    ) -> Result<Option<DispatchMessage>, BtsError> {
        let steal = StealCode::nearest(&burst.steal_code);
        if !burst
            .steal_code
            .iter()
            .zip(steal.levels())
            .all(|(&value, level)| {
                value.is_finite()
                    && value.abs() > MIN_STEAL_AMPLITUDE
                    && value.is_sign_positive() == level.is_positive()
            })
        {
            self.reset();
            return Ok(None);
        }
        let Some(message) = self.assembler.push(burst, sn, steal) else {
            return Ok(None);
        };
        let message = match message {
            Ok(message) => message,
            Err(error) => {
                self.link = DcchLink::new();
                return Err(error.into());
            }
        };
        let bits = message.bits();
        let sapi = bits[..SAPI_BITS]
            .iter()
            .fold(0, |value, bit| (value << 1) | bit);
        let mut octets = [0; MAX_CONTROL_OCTETS];
        for (octet, bits) in octets.iter_mut().zip(bits[SAPI_BITS..].as_chunks::<8>().0) {
            *octet = bits.iter().fold(0, |value, bit| (value << 1) | bit);
        }
        let frame = DcchFrame::from_octets(sapi, octets);
        let capacity = (bits.len() - SAPI_BITS) / u8::BITS as usize - HEADER_OCTETS;
        if usize::from(frame.length) > capacity {
            self.link = DcchLink::new();
            return Ok(None);
        }
        match frame.control {
            DcchControl::Establish | DcchControl::Echo => octets[0] = 0,
            DcchControl::Information { ns, .. } => octets[0] = ns << NS_SHIFT,
            _ => {}
        }
        let frame = DcchFrame::from_octets(sapi, octets);
        match self.link.push(&frame)? {
            DcchFrameOutcome::Message(message) => Ok(Some(DispatchMessage {
                sapi: message.sapi,
                octets: message.octets.to_vec(),
            })),
            _ => Ok(None),
        }
    }
}

pub(crate) fn is_end_of_transmission(message: &DispatchMessage) -> bool {
    message.sapi == SAPI_SIGNALLING
        && matches!(
            dimrs_l3::DcchL3Message::parse(&message.octets),
            Ok(dimrs_l3::DcchL3Message {
                body: dimrs_l3::DcchL3Body::GroupCallEndOfTransmission,
                ..
            })
        )
}

#[cfg(test)]
mod tests {
    use dimrs_coding::acch::Acch;
    use dimrs_coding::maps::NTU_RS;
    use dimrs_coding::{Bits, ColorCode};
    use dimrs_rx::{BasicSlotConfig, BasicSlotReceiver};

    use super::*;

    #[test]
    fn speech_symbols_cross_the_uplink_waveform_without_duplicate_or_stolen_units() {
        let mut ntu = std::array::from_fn(|index| PAM_LEVELS[index % PAM_LEVELS.len()]);
        for index in dimrs_coding::maps::STEAL_CODE_NTU_INDEX {
            ntu[index] = -3;
        }
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let sn = SlotNumber::new(14).unwrap();
        let samples = reader.modulate(&ntu, ColorCode::new(4).unwrap());
        let mut burst = reader
            .read_at(
                &samples,
                reader.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap();
        let mut rx = DispatchRx::new(NonZeroU16::new(6).unwrap());
        assert_eq!(rx.speech(&burst, sn), Some(ntu));
        assert!(rx.speech(&burst, sn).is_none());
        burst.steal_code = StealCode::StolenMoreFollow.levels().map(f32::from);
        assert!(rx.speech(&burst, sn.wrapping_add(6)).is_none());
        burst.steal_code = StealCode::NoSteal.levels().map(f32::from);
        burst.ntu_rs[2] = f32::NAN;
        assert!(rx.speech(&burst, sn.wrapping_add(6)).is_none());
    }

    fn decode<const M: usize, const P: usize, const N: usize>(
        payload: &[u8],
        sapi: u8,
    ) -> DispatchMessage {
        let mut pdu = Bits::<P>::zeros();
        pdu.set_uint(0, SAPI_BITS, sapi.into());
        pdu.set_uint(SAPI_BITS + 8, 8, payload.len() as u64);
        for (index, &octet) in payload.iter().enumerate() {
            pdu.set_uint(SAPI_BITS + (HEADER_OCTETS + index) * 8, 8, octet.into());
        }
        let interleave = NonZeroU16::new(6).unwrap();
        let first = SlotNumber::new(14).unwrap();
        let last = first.wrapping_add((M - 1) as u16 * interleave.get());
        let encoded = Acch::<M, P, N>::encode(&pdu, last);
        let mut ntus = [[0; NTU_RS]; M];
        Acch::<M, P, N>::overlay_dispatch(&encoded, &mut ntus);
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let mut rx = DispatchRx::new(interleave);
        let mut decoded = None;
        for (index, ntu) in ntus.into_iter().enumerate() {
            let sn = first.wrapping_add(index as u16 * interleave.get());
            let iq = reader.modulate(&ntu, ColorCode::new(4).unwrap());
            let burst = reader
                .read_at(
                    &iq,
                    reader.modulate_lead_samples() as f64 / 100_000.0,
                    index,
                    Some(sn),
                )
                .unwrap()
                .unwrap();
            decoded = rx.push(&burst, sn).unwrap();
            if index + 1 < M {
                assert!(decoded.is_none());
            }
        }
        decoded.unwrap()
    }

    fn single_burst(payload: &[u8], control: u8, more: bool, sn: SlotNumber) -> BasicSlotBurst {
        let mut pdu = Bits::<51>::zeros();
        pdu.set_uint(SAPI_BITS, 8, control.into());
        pdu.set_uint(
            SAPI_BITS + 8,
            8,
            payload.len() as u64 | if more { 0x80 } else { 0 },
        );
        for (index, &octet) in payload.iter().enumerate() {
            pdu.set_uint(SAPI_BITS + (HEADER_OCTETS + index) * 8, 8, octet.into());
        }
        let encoded = dimrs_coding::acch::Acch1::encode(&pdu, sn);
        let mut ntus = [[0; NTU_RS]];
        dimrs_coding::acch::Acch1::overlay_dispatch(&encoded, &mut ntus);
        let reader = BasicSlotReceiver::new(BasicSlotConfig::default(), 100_000).unwrap();
        let iq = reader.modulate(&ntus[0], ColorCode::new(4).unwrap());
        reader
            .read_at(
                &iq,
                reader.modulate_lead_samples() as f64 / 100_000.0,
                0,
                Some(sn),
            )
            .unwrap()
            .unwrap()
    }

    #[test]
    fn repeated_acch_with_advancing_nr_is_dropped_but_a_new_ns_is_delivered() {
        let mut rx = DispatchRx::new(NonZeroU16::new(6).unwrap());
        for (sn, control, delivered) in [(14, 0x00, true), (20, 0x01, false), (26, 0x10, true)] {
            let sn = SlotNumber::new(sn).unwrap();
            let message = rx
                .push(&single_burst(&[7, 0x15], control, false, sn), sn)
                .unwrap();
            assert_eq!(message.is_some(), delivered);
            if let Some(message) = message {
                assert!(is_end_of_transmission(&message));
            }
        }
    }

    #[test]
    fn bad_steal_flags_discard_partial_l3_instead_of_constructing_a_false_eot() {
        let mut rx = DispatchRx::new(NonZeroU16::new(6).unwrap());
        let first = SlotNumber::new(14).unwrap();
        assert!(
            rx.push(&single_burst(&[7], 0, true, first), first)
                .unwrap()
                .is_none()
        );
        let middle = first.wrapping_add(6);
        let mut bad = single_burst(&[0xaa], 0x10, false, middle);
        bad.steal_code[0] = f32::NAN;
        assert!(rx.push(&bad, middle).unwrap().is_none());
        let last = middle.wrapping_add(6);
        let message = rx
            .push(&single_burst(&[0x15], 0x20, false, last), last)
            .unwrap()
            .unwrap();
        assert_eq!(message.octets, [0x15]);
        assert!(!is_end_of_transmission(&message));
    }

    #[test]
    fn all_six_dispatch_acch_sizes_cross_the_uplink_waveform_without_truncation() {
        fn check<const M: usize, const P: usize, const N: usize>() {
            let payload: Vec<_> = (0..(P - SAPI_BITS) / 8 - HEADER_OCTETS)
                .map(|index| index as u8)
                .collect();
            let message = decode::<M, P, N>(&payload, SAPI_SIGNALLING);
            assert_eq!(message.sapi, SAPI_SIGNALLING);
            assert_eq!(message.octets, payload);
        }
        check::<1, 51, 83>();
        check::<2, 131, 166>();
        check::<3, 211, 249>();
        check::<4, 291, 332>();
        check::<5, 371, 415>();
        check::<6, 451, 498>();
    }

    #[test]
    fn eot_requires_the_signaling_sapi_and_exact_l3_message() {
        let message = decode::<1, 51, 83>(&[7, 0x15], SAPI_SIGNALLING);
        assert!(is_end_of_transmission(&message));
        assert!(!is_end_of_transmission(&decode::<1, 51, 83>(&[7, 0x15], 3)));
        assert!(!is_end_of_transmission(&decode::<1, 51, 83>(
            &[7, 0x15, 1],
            SAPI_SIGNALLING
        )));
        assert!(!is_end_of_transmission(&decode::<1, 51, 83>(
            &[7, 0x17],
            SAPI_SIGNALLING
        )));
    }
}
