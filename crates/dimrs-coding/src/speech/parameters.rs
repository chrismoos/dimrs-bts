//! Vocoder parameter ordering from US5754734A Figures 10–13.

use super::{FRAME_BITS, PrioritizedSpeechFrame};
use crate::{Bits, CodingError};

const MODE_OFFSET: usize = 34;
const MODE_BITS: usize = 2;

const R0_BITS: usize = 5;
const LPC_BITS: [usize; 3] = [11, 9, 8];
const SOFT_INTERPOLATION_BITS: usize = 1;
pub const SUBFRAMES: usize = 5;
const UNVOICED_CODE_BITS: usize = 7;
const UNVOICED_GAIN_BITS: usize = 7;
const UNVOICED_PADDING_BITS: usize = 4;
const VOICED_CODE_BITS: usize = 9;
const VOICED_GAIN_BITS: usize = 6;
const LAG_BITS: [usize; SUBFRAMES] = [4, 4, 8, 4, 4];

/// Fields are quantizer indexes. No LPC coefficients, gains, or PCM samples are reconstructed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechParameters {
    pub r0: u8,
    pub lpc: [u16; 3],
    pub soft_interpolation: bool,
    pub excitation: Excitation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Excitation {
    Unvoiced {
        subframes: [UnvoicedSubframe; SUBFRAMES],
        /// Unprotected padding is preserved even when received as nonzero.
        padding: u8,
    },
    Voiced {
        mode: VoicedMode,
        subframes: [VoicedSubframe; SUBFRAMES],
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum VoicedMode {
    Mode1 = 1,
    Mode2 = 2,
    Mode3 = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnvoicedSubframe {
    pub code: [u8; 3],
    pub gain: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoicedSubframe {
    /// The third subframe has an absolute eight-bit lag index. Others have four-bit delta indexes.
    pub lag: u8,
    pub code: [u16; 2],
    pub gain: u8,
}

impl SpeechParameters {
    pub fn from_bits(bits: &Bits<FRAME_BITS>) -> Self {
        let mut at = 0;
        let r0 = read(bits, &mut at, R0_BITS) as u8;
        let lpc = std::array::from_fn(|index| read(bits, &mut at, LPC_BITS[index]) as u16);
        let soft_interpolation = read(bits, &mut at, SOFT_INTERPOLATION_BITS) != 0;
        let mode = read(bits, &mut at, MODE_BITS);
        let excitation = if mode == 0 {
            let subframes = std::array::from_fn(|_| UnvoicedSubframe {
                code: std::array::from_fn(|_| read(bits, &mut at, UNVOICED_CODE_BITS) as u8),
                gain: read(bits, &mut at, UNVOICED_GAIN_BITS) as u8,
            });
            Excitation::Unvoiced {
                subframes,
                padding: read(bits, &mut at, UNVOICED_PADDING_BITS) as u8,
            }
        } else {
            let mode = match mode {
                1 => VoicedMode::Mode1,
                2 => VoicedMode::Mode2,
                _ => VoicedMode::Mode3,
            };
            Excitation::Voiced {
                mode,
                subframes: std::array::from_fn(|index| VoicedSubframe {
                    lag: read(bits, &mut at, LAG_BITS[index]) as u8,
                    code: std::array::from_fn(|_| read(bits, &mut at, VOICED_CODE_BITS) as u16),
                    gain: read(bits, &mut at, VOICED_GAIN_BITS) as u8,
                }),
            }
        };
        debug_assert_eq!(at, FRAME_BITS);
        Self {
            r0,
            lpc,
            soft_interpolation,
            excitation,
        }
    }

    pub fn to_bits(&self) -> Result<Bits<FRAME_BITS>, CodingError> {
        let mut bits = Bits::zeros();
        let mut at = 0;
        write(&mut bits, &mut at, R0_BITS, self.r0.into(), "r0")?;
        for (index, &value) in self.lpc.iter().enumerate() {
            write(&mut bits, &mut at, LPC_BITS[index], value.into(), "lpc")?;
        }
        write(
            &mut bits,
            &mut at,
            SOFT_INTERPOLATION_BITS,
            self.soft_interpolation.into(),
            "soft_interpolation",
        )?;
        match self.excitation {
            Excitation::Unvoiced { subframes, padding } => {
                write(&mut bits, &mut at, MODE_BITS, 0, "mode")?;
                for subframe in subframes {
                    for code in subframe.code {
                        write(
                            &mut bits,
                            &mut at,
                            UNVOICED_CODE_BITS,
                            code.into(),
                            "unvoiced_code",
                        )?;
                    }
                    write(
                        &mut bits,
                        &mut at,
                        UNVOICED_GAIN_BITS,
                        subframe.gain.into(),
                        "unvoiced_gain",
                    )?;
                }
                write(
                    &mut bits,
                    &mut at,
                    UNVOICED_PADDING_BITS,
                    padding.into(),
                    "padding",
                )?;
            }
            Excitation::Voiced { mode, subframes } => {
                write(&mut bits, &mut at, MODE_BITS, mode as u64, "mode")?;
                for (index, subframe) in subframes.iter().enumerate() {
                    write(
                        &mut bits,
                        &mut at,
                        LAG_BITS[index],
                        subframe.lag.into(),
                        "lag",
                    )?;
                    for code in subframe.code {
                        write(
                            &mut bits,
                            &mut at,
                            VOICED_CODE_BITS,
                            code.into(),
                            "voiced_code",
                        )?;
                    }
                    write(
                        &mut bits,
                        &mut at,
                        VOICED_GAIN_BITS,
                        subframe.gain.into(),
                        "voiced_gain",
                    )?;
                }
            }
        }
        debug_assert_eq!(at, FRAME_BITS);
        Ok(bits)
    }
}

fn read(bits: &Bits<FRAME_BITS>, at: &mut usize, width: usize) -> u64 {
    let value = bits.uint(*at, width);
    *at += width;
    value
}

fn write(
    bits: &mut Bits<FRAME_BITS>,
    at: &mut usize,
    width: usize,
    value: u64,
    field: &'static str,
) -> Result<(), CodingError> {
    let max = (1 << width) - 1;
    if value > max {
        return Err(CodingError::SpeechParameterOutOfRange { field, value, max });
    }
    bits.set_uint(*at, width, value);
    *at += width;
    Ok(())
}

impl PrioritizedSpeechFrame {
    /// Parameter bits follow Figures 10–11, including the four unvoiced padding bits.
    pub fn parameter_bits(&self) -> Bits<FRAME_BITS> {
        let map = sensitivity_map(self.bits().uint(0, MODE_BITS));
        let mut parameters = Bits::zeros();
        for (priority, &parameter) in map.iter().enumerate() {
            parameters.set(parameter, self.bits()[priority] != 0);
        }
        parameters
    }

    pub fn from_parameter_bits(parameters: &Bits<FRAME_BITS>) -> Self {
        let map = sensitivity_map(parameters.uint(MODE_OFFSET, MODE_BITS));
        Self::from_prioritized_bits(Bits::from_fn(|priority| parameters[map[priority]] != 0))
    }
}

fn sensitivity_map(mode: u64) -> &'static [usize; FRAME_BITS] {
    if mode == 0 { &UNVOICED } else { &VOICED }
}

const UNVOICED: [usize; FRAME_BITS] = [
    34, 35, 0, 1, 5, 6, 7, 8, 9, 2, 10, 11, 12, 13, 16, 17, 18, 57, 85, 113, 141, 169, 3, 14, 15,
    19, 20, 21, 25, 26, 27, 58, 86, 114, 142, 170, 59, 87, 115, 143, 171, 22, 23, 28, 29, 33, 4,
    24, 30, 31, 32, 60, 88, 116, 144, 172, 61, 89, 117, 145, 173, 62, 90, 118, 146, 174, 63, 91,
    119, 147, 175, 36, 43, 50, 64, 71, 78, 92, 99, 106, 120, 127, 134, 148, 155, 162, 37, 44, 51,
    65, 38, 39, 40, 41, 42, 45, 46, 47, 48, 49, 52, 53, 54, 55, 56, 66, 67, 68, 69, 70, 72, 73, 74,
    75, 76, 77, 79, 80, 81, 82, 83, 84, 93, 94, 95, 96, 97, 98, 100, 101, 102, 103, 104, 105, 107,
    108, 109, 110, 111, 112, 121, 122, 123, 124, 125, 126, 128, 129, 130, 131, 132, 133, 135, 136,
    137, 138, 139, 140, 149, 150, 151, 152, 153, 154, 156, 157, 158, 159, 160, 161, 163, 164, 165,
    166, 167, 168, 176, 177, 178, 179,
];

// MODE(0) occupies bit 35 in Figure 11. Figure 13A repeats bit 33.
const VOICED: [usize; FRAME_BITS] = [
    34, 35, 0, 1, 5, 6, 7, 8, 9, 10, 2, 92, 93, 94, 95, 96, 16, 11, 12, 17, 13, 14, 15, 18, 19, 20,
    21, 64, 97, 124, 36, 152, 3, 58, 86, 118, 146, 174, 25, 26, 27, 28, 65, 125, 37, 153, 59, 87,
    119, 147, 175, 22, 4, 33, 98, 66, 126, 99, 23, 24, 29, 30, 31, 32, 154, 38, 60, 88, 120, 148,
    176, 61, 89, 121, 149, 177, 39, 67, 127, 155, 62, 90, 122, 150, 178, 63, 91, 123, 151, 179, 40,
    41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 68, 69, 70, 71, 72, 73, 74,
    75, 76, 77, 79, 78, 80, 81, 82, 83, 84, 85, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109,
    110, 111, 112, 113, 114, 115, 116, 117, 128, 129, 130, 131, 132, 133, 134, 135, 136, 137, 138,
    139, 140, 141, 142, 143, 144, 145, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167,
    168, 169, 170, 171, 172, 173,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_parameters_preserve_every_bit_in_all_modes() {
        for mode in 0..4 {
            for at in 0..FRAME_BITS {
                let mut bits = Bits::zeros();
                bits.set(at, true);
                bits.set_uint(MODE_OFFSET, MODE_BITS, mode);
                assert_eq!(SpeechParameters::from_bits(&bits).to_bits().unwrap(), bits);
            }
            let mut bits = Bits::from_fn(|_| true);
            bits.set_uint(MODE_OFFSET, MODE_BITS, mode);
            let parameters = SpeechParameters::from_bits(&bits);
            assert_eq!(parameters.r0, 31);
            assert_eq!(parameters.lpc, [2047, 511, 255]);
            assert!(parameters.soft_interpolation);
            match parameters.excitation {
                Excitation::Unvoiced { subframes, padding } => {
                    assert_eq!(mode, 0);
                    assert_eq!(padding, 15);
                    assert!(
                        subframes
                            .iter()
                            .all(|s| s.code == [127; 3] && s.gain == 127)
                    );
                }
                Excitation::Voiced {
                    mode: decoded_mode,
                    subframes,
                } => {
                    assert_eq!(decoded_mode as u64, mode);
                    assert_eq!(subframes.map(|s| s.lag), [15, 15, 255, 15, 15]);
                    assert!(subframes.iter().all(|s| s.code == [511; 2] && s.gain == 63));
                }
            }
            assert_eq!(parameters.to_bits().unwrap(), bits);
        }
    }

    #[test]
    fn voiced_absolute_lag_and_subframe_fields_have_the_documented_offsets() {
        let mut bits = Bits::zeros();
        bits.set_uint(MODE_OFFSET, MODE_BITS, VoicedMode::Mode2 as u64);
        bits.set_uint(92, 8, 0xa5);
        bits.set_uint(100, 9, 0x123);
        bits.set_uint(109, 9, 0x1ab);
        bits.set_uint(118, 6, 0x35);
        bits.set_uint(124, 4, 7);
        let Excitation::Voiced { mode, subframes } = SpeechParameters::from_bits(&bits).excitation
        else {
            panic!("expected voiced excitation");
        };
        assert_eq!(mode, VoicedMode::Mode2);
        assert_eq!(
            subframes[2],
            VoicedSubframe {
                lag: 0xa5,
                code: [0x123, 0x1ab],
                gain: 0x35
            }
        );
        assert_eq!(subframes[3].lag, 7);
        assert_eq!(subframes[0].lag, 0);
        assert_eq!(subframes[4].gain, 0);
    }

    #[test]
    fn packing_rejects_out_of_range_fields_instead_of_truncating() {
        let base = SpeechParameters::from_bits(&Bits::zeros());
        let mut cases = Vec::new();
        let mut value = base;
        value.r0 = 32;
        cases.push((value, "r0"));
        for (index, max) in [2048, 512, 256].into_iter().enumerate() {
            value = base;
            value.lpc[index] = max;
            cases.push((value, "lpc"));
        }
        let mut subframes = [UnvoicedSubframe {
            code: [0; 3],
            gain: 0,
        }; SUBFRAMES];
        subframes[4].code[2] = 128;
        value = base;
        value.excitation = Excitation::Unvoiced {
            subframes,
            padding: 0,
        };
        cases.push((value, "unvoiced_code"));
        subframes[4].code[2] = 0;
        subframes[4].gain = 128;
        value.excitation = Excitation::Unvoiced {
            subframes,
            padding: 0,
        };
        cases.push((value, "unvoiced_gain"));
        value.excitation = Excitation::Unvoiced {
            subframes: [UnvoicedSubframe {
                code: [0; 3],
                gain: 0,
            }; SUBFRAMES],
            padding: 16,
        };
        cases.push((value, "padding"));
        let mut subframes = [VoicedSubframe {
            lag: 0,
            code: [0; 2],
            gain: 0,
        }; SUBFRAMES];
        for index in [0, 1, 3, 4] {
            subframes[index].lag = 16;
            value.excitation = Excitation::Voiced {
                mode: VoicedMode::Mode1,
                subframes,
            };
            cases.push((value, "lag"));
            subframes[index].lag = 0;
        }
        subframes[2].code[1] = 512;
        value.excitation = Excitation::Voiced {
            mode: VoicedMode::Mode3,
            subframes,
        };
        cases.push((value, "voiced_code"));
        subframes[2].code[1] = 0;
        subframes[2].gain = 64;
        value.excitation = Excitation::Voiced {
            mode: VoicedMode::Mode2,
            subframes,
        };
        cases.push((value, "voiced_gain"));
        for (parameters, expected_field) in cases {
            assert!(
                matches!(parameters.to_bits(), Err(CodingError::SpeechParameterOutOfRange { field, .. }) if field == expected_field),
                "{expected_field}"
            );
        }
    }

    #[test]
    fn sensitivity_tables_cover_each_parameter_bit_once() {
        for mut table in [UNVOICED, VOICED] {
            table.sort_unstable();
            assert_eq!(table, std::array::from_fn(|index| index));
        }
        for table in [UNVOICED, VOICED] {
            assert_eq!(&table[..MODE_BITS], &[MODE_OFFSET, MODE_OFFSET + 1]);
        }
    }

    #[test]
    fn all_modes_and_individual_parameter_bits_round_trip() {
        for mode in 0..4 {
            for at in 0..FRAME_BITS {
                let mut bits = Bits::zeros();
                bits.set(at, true);
                bits.set_uint(MODE_OFFSET, MODE_BITS, mode);
                let prioritized = PrioritizedSpeechFrame::from_parameter_bits(&bits);
                assert_eq!(prioritized.bits().uint(0, MODE_BITS), mode);
                assert_eq!(prioritized.parameter_bits(), bits, "mode={mode} bit={at}");
            }
        }
    }
}
