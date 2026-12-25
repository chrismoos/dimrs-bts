use crate::vselp::lpc::ORDER;

use super::tables::{
    GAIN_BITS, LAG_BITS, LAG_DELTA_BITS, MODE_BITS, R0_BITS, REFLECTION_BITS, UNVOICED_CODE_BITS,
    VOICED_CODE_BITS,
};
use super::{SUBFRAMES, VOICING_MODES};

pub const FRAME_BITS: usize = 126;
pub const FRAME_BYTES: usize = 16;

const MODE_START: usize = 0;
const R0_START: usize = MODE_START + MODE_BITS as usize;
const REFLECTION_START: usize = R0_START + R0_BITS as usize;
const INTERPOLATION_BIT: usize = 41;
const EXCITATION_START: usize = INTERPOLATION_BIT + 1;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("field value {value} does not fit {bits} bits")]
    FieldTooWide { value: u32, bits: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnvoicedSubframe {
    pub codes: [u16; 2],
    pub gain: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoicedSubframe {
    pub code: u16,
    pub gain: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoicedMode {
    Weak = 1,
    Medium = 2,
    Strong = 3,
}

impl VoicedMode {
    pub(super) fn index(self) -> usize {
        self as usize
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Weak),
            2 => Some(Self::Medium),
            3 => Some(Self::Strong),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Excitation {
    Unvoiced {
        subframes: [UnvoicedSubframe; SUBFRAMES],
    },
    Voiced {
        mode: VoicedMode,
        lag: u16,
        lag_delta: [u8; SUBFRAMES - 1],
        subframes: [VoicedSubframe; SUBFRAMES],
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameters {
    pub r0: u8,
    pub reflection: [u8; ORDER],
    pub soft_interpolation: bool,
    pub excitation: Excitation,
}

impl Parameters {
    pub fn silence() -> Self {
        Self {
            r0: 0,
            reflection: [0; ORDER],
            soft_interpolation: false,
            excitation: Excitation::Unvoiced {
                subframes: [UnvoicedSubframe {
                    codes: [0; 2],
                    gain: 0,
                }; SUBFRAMES],
            },
        }
    }

    pub fn mode(&self) -> usize {
        match self.excitation {
            Excitation::Unvoiced { .. } => 0,
            Excitation::Voiced { mode, .. } => mode.index(),
        }
    }

    pub fn from_frame(frame: &[u8; FRAME_BYTES]) -> Self {
        let reader = BitReader(frame);
        let mut start = REFLECTION_START;
        let reflection = REFLECTION_BITS.map(|bits| {
            let value = reader.read(start, bits) as u8;
            start += bits as usize;
            value
        });
        Self {
            r0: reader.read(R0_START, R0_BITS) as u8,
            reflection,
            soft_interpolation: reader.read(INTERPOLATION_BIT, 1) == 1,
            excitation: match VoicedMode::from_code(reader.read(MODE_START, MODE_BITS) as u8) {
                None => {
                    let mut at = EXCITATION_START;
                    Excitation::Unvoiced {
                        subframes: std::array::from_fn(|_| {
                            let codes = std::array::from_fn(|book| {
                                reader.read(
                                    at + book * UNVOICED_CODE_BITS as usize,
                                    UNVOICED_CODE_BITS,
                                ) as u16
                            });
                            let gain =
                                reader.read(at + 2 * UNVOICED_CODE_BITS as usize, GAIN_BITS) as u8;
                            at += 2 * UNVOICED_CODE_BITS as usize + GAIN_BITS as usize;
                            UnvoicedSubframe { codes, gain }
                        }),
                    }
                }
                Some(mode) => {
                    let lag = reader.read(EXCITATION_START, LAG_BITS) as u16;
                    let mut at = EXCITATION_START + LAG_BITS as usize;
                    let mut lag_delta = [0; SUBFRAMES - 1];
                    let subframes = std::array::from_fn(|index| {
                        if index > 0 {
                            lag_delta[index - 1] = reader.read(at, LAG_DELTA_BITS) as u8;
                            at += LAG_DELTA_BITS as usize;
                        }
                        let code = reader.read(at, VOICED_CODE_BITS) as u16;
                        let gain = reader.read(at + VOICED_CODE_BITS as usize, GAIN_BITS) as u8;
                        at += VOICED_CODE_BITS as usize + GAIN_BITS as usize;
                        VoicedSubframe { code, gain }
                    });
                    Excitation::Voiced {
                        mode,
                        lag,
                        lag_delta,
                        subframes,
                    }
                }
            },
        }
    }

    pub fn to_frame(&self) -> Result<[u8; FRAME_BYTES], FrameError> {
        let mut writer = BitWriter([0; FRAME_BYTES]);
        writer.write(MODE_START, MODE_BITS, self.mode() as u32)?;
        writer.write(R0_START, R0_BITS, u32::from(self.r0))?;
        let mut start = REFLECTION_START;
        for (index, bits) in REFLECTION_BITS.into_iter().enumerate() {
            writer.write(start, bits, u32::from(self.reflection[index]))?;
            start += bits as usize;
        }
        writer.write(INTERPOLATION_BIT, 1, u32::from(self.soft_interpolation))?;
        match &self.excitation {
            Excitation::Unvoiced { subframes } => {
                let mut at = EXCITATION_START;
                for subframe in subframes {
                    for (book, &code) in subframe.codes.iter().enumerate() {
                        writer.write(
                            at + book * UNVOICED_CODE_BITS as usize,
                            UNVOICED_CODE_BITS,
                            u32::from(code),
                        )?;
                    }
                    writer.write(
                        at + 2 * UNVOICED_CODE_BITS as usize,
                        GAIN_BITS,
                        u32::from(subframe.gain),
                    )?;
                    at += 2 * UNVOICED_CODE_BITS as usize + GAIN_BITS as usize;
                }
            }
            Excitation::Voiced {
                lag,
                lag_delta,
                subframes,
                ..
            } => {
                writer.write(EXCITATION_START, LAG_BITS, u32::from(*lag))?;
                let mut at = EXCITATION_START + LAG_BITS as usize;
                for (index, subframe) in subframes.iter().enumerate() {
                    if index > 0 {
                        writer.write(at, LAG_DELTA_BITS, u32::from(lag_delta[index - 1]))?;
                        at += LAG_DELTA_BITS as usize;
                    }
                    writer.write(at, VOICED_CODE_BITS, u32::from(subframe.code))?;
                    writer.write(
                        at + VOICED_CODE_BITS as usize,
                        GAIN_BITS,
                        u32::from(subframe.gain),
                    )?;
                    at += VOICED_CODE_BITS as usize + GAIN_BITS as usize;
                }
            }
        }
        Ok(writer.0)
    }
}

struct BitReader<'a>(&'a [u8; FRAME_BYTES]);

impl BitReader<'_> {
    fn read(&self, start: usize, bits: u32) -> u32 {
        (0..bits as usize)
            .filter(|offset| {
                let bit = start + offset;
                self.0[bit / 8] >> (bit % 8) & 1 == 1
            })
            .fold(0, |value, offset| value | 1 << offset)
    }
}

struct BitWriter([u8; FRAME_BYTES]);

impl BitWriter {
    fn write(&mut self, start: usize, bits: u32, value: u32) -> Result<(), FrameError> {
        if bits < u32::BITS && value >> bits != 0 {
            return Err(FrameError::FieldTooWide { value, bits });
        }
        for offset in 0..bits as usize {
            if value >> offset & 1 == 1 {
                let bit = start + offset;
                self.0[bit / 8] |= 1 << (bit % 8);
            }
        }
        Ok(())
    }
}

const _: () = assert!(VOICING_MODES == 4);

#[cfg(test)]
mod tests {
    use super::*;

    fn voiced_sample() -> Parameters {
        Parameters {
            r0: 19,
            reflection: [25, 9, 14, 3, 11, 5, 2, 6, 1, 3],
            soft_interpolation: true,
            excitation: Excitation::Voiced {
                mode: VoicedMode::Medium,
                lag: 300,
                lag_delta: [17, 14, 20],
                subframes: [
                    VoicedSubframe {
                        code: 1000,
                        gain: 21,
                    },
                    VoicedSubframe { code: 7, gain: 3 },
                    VoicedSubframe {
                        code: 1023,
                        gain: 31,
                    },
                    VoicedSubframe {
                        code: 512,
                        gain: 16,
                    },
                ],
            },
        }
    }

    fn unvoiced_sample() -> Parameters {
        Parameters {
            r0: 31,
            reflection: [31, 15, 15, 15, 15, 7, 7, 7, 3, 3],
            soft_interpolation: false,
            excitation: Excitation::Unvoiced {
                subframes: [
                    UnvoicedSubframe {
                        codes: [255, 0],
                        gain: 31,
                    },
                    UnvoicedSubframe {
                        codes: [0, 255],
                        gain: 0,
                    },
                    UnvoicedSubframe {
                        codes: [170, 85],
                        gain: 17,
                    },
                    UnvoicedSubframe {
                        codes: [1, 128],
                        gain: 5,
                    },
                ],
            },
        }
    }

    #[test]
    fn parameters_round_trip_through_the_packed_frame() {
        for sample in [voiced_sample(), unvoiced_sample(), Parameters::silence()] {
            let frame = sample.to_frame().unwrap();
            assert_eq!(Parameters::from_frame(&frame), sample);
        }
    }

    #[test]
    fn padding_bits_above_the_speech_bits_stay_clear() {
        let frame = unvoiced_sample().to_frame().unwrap();
        assert_eq!(frame[15] >> (FRAME_BITS - 120), 0);
    }

    #[test]
    fn every_speech_bit_belongs_to_exactly_one_field() {
        let mut covered = [false; FRAME_BITS];
        for bit in 0..FRAME_BITS {
            let mut frame = [0u8; FRAME_BYTES];
            frame[bit / 8] = 1 << (bit % 8);
            covered[bit] = Parameters::from_frame(&frame) != Parameters::silence();
        }
        assert!(covered.iter().all(|&seen| seen), "{covered:?}");
    }

    #[test]
    fn field_values_wider_than_their_allocation_are_rejected() {
        let mut sample = unvoiced_sample();
        sample.r0 = 32;
        assert_eq!(
            sample.to_frame(),
            Err(FrameError::FieldTooWide { value: 32, bits: 5 })
        );
    }
}
