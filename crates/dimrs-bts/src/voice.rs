use dimrs_coding::maps::{NTU_RS, STEAL_CODE_NTU_INDEX};
use dimrs_coding::speech::{FRAMES_PER_UNIT, PrioritizedSpeechFrame};
use dimrs_coding::speech_dispatch::{self, DispatchSections};

use crate::BtsError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub enum VoiceCodec {
    #[default]
    #[serde(rename = "vselp_8000", alias = "3:1")]
    Vselp8000,
    #[serde(rename = "vselp_4200", alias = "6:1")]
    Vselp4200,
}

impl VoiceCodec {
    pub const VSELP_8000_INTERLEAVE: u8 = 3;
    pub const VSELP_4200_INTERLEAVE: u8 = 6;
    #[cfg(feature = "sip-backend")]
    const VSELP_8000_BITS_PER_SECOND: u32 = 8000;
    #[cfg(feature = "sip-backend")]
    const VSELP_4200_BITS_PER_SECOND: u32 = 4200;

    pub const fn interleave(self) -> u8 {
        match self {
            Self::Vselp8000 => Self::VSELP_8000_INTERLEAVE,
            Self::Vselp4200 => Self::VSELP_4200_INTERLEAVE,
        }
    }

    pub const fn samples(self) -> usize {
        match self {
            Self::Vselp8000 => dimrs_vocoder::FRAME_SAMPLES * FRAMES_PER_UNIT,
            Self::Vselp4200 => {
                dimrs_vocoder::dispatch::FRAME_SAMPLES * speech_dispatch::FRAMES_PER_UNIT
            }
        }
    }

    #[cfg(feature = "sip-backend")]
    pub const fn bits(self) -> usize {
        match self {
            Self::Vselp8000 => dimrs_coding::speech::FRAME_BITS * FRAMES_PER_UNIT,
            Self::Vselp4200 => speech_dispatch::FRAME_BITS * speech_dispatch::FRAMES_PER_UNIT,
        }
    }

    #[cfg(feature = "sip-backend")]
    pub const fn rate_bps(self) -> u32 {
        match self {
            Self::Vselp8000 => Self::VSELP_8000_BITS_PER_SECOND,
            Self::Vselp4200 => Self::VSELP_4200_BITS_PER_SECOND,
        }
    }

    pub const fn from_interleave(interleave: u8) -> Option<Self> {
        match interleave {
            Self::VSELP_8000_INTERLEAVE => Some(Self::Vselp8000),
            Self::VSELP_4200_INTERLEAVE => Some(Self::Vselp4200),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpeechUnit {
    Vselp8000(
        [u8; (dimrs_coding::speech::FRAME_BITS * FRAMES_PER_UNIT).div_ceil(u8::BITS as usize)],
    ),
    Vselp4200([[u8; speech_dispatch::FRAME_BYTES]; speech_dispatch::FRAMES_PER_UNIT]),
}

impl SpeechUnit {
    pub fn packed(&self) -> Vec<u8> {
        match self {
            Self::Vselp8000(bytes) => bytes.to_vec(),
            Self::Vselp4200(frames) => frames.iter().flatten().copied().collect(),
        }
    }

    pub fn from_packed(codec: VoiceCodec, bytes: &[u8]) -> Result<Self, BtsError> {
        match codec {
            VoiceCodec::Vselp8000 => Ok(Self::Vselp8000(
                bytes.try_into().map_err(|_| BtsError::VoiceBits)?,
            )),
            VoiceCodec::Vselp4200 => {
                if bytes.len() != speech_dispatch::FRAME_BYTES * speech_dispatch::FRAMES_PER_UNIT {
                    return Err(BtsError::VoiceBits);
                }
                let mut frames =
                    [[0; speech_dispatch::FRAME_BYTES]; speech_dispatch::FRAMES_PER_UNIT];
                for (frame, bytes) in frames.iter_mut().zip(
                    bytes
                        .as_chunks::<{ speech_dispatch::FRAME_BYTES }>()
                        .0
                        .iter(),
                ) {
                    frame.copy_from_slice(bytes);
                }
                Ok(Self::Vselp4200(frames))
            }
        }
    }

    pub fn codec(&self) -> VoiceCodec {
        match self {
            Self::Vselp8000(_) => VoiceCodec::Vselp8000,
            Self::Vselp4200(_) => VoiceCodec::Vselp4200,
        }
    }

    #[cfg(feature = "sip-backend")]
    pub fn bits(&self) -> Vec<u8> {
        match self {
            Self::Vselp8000(packed) => (0..dimrs_coding::speech::FRAME_BITS * FRAMES_PER_UNIT)
                .map(|bit| (packed[bit / u8::BITS as usize] >> (bit % u8::BITS as usize)) & 1)
                .collect(),
            Self::Vselp4200(frames) => frames
                .iter()
                .flat_map(|packed| {
                    (0..speech_dispatch::FRAME_BITS).map(|bit| {
                        (packed[bit / u8::BITS as usize] >> (bit % u8::BITS as usize)) & 1
                    })
                })
                .collect(),
        }
    }

    #[cfg(feature = "sip-backend")]
    pub fn from_bits(rate: VoiceCodec, bits: &[u8]) -> Result<Self, BtsError> {
        if bits.len() != rate.bits() || bits.iter().any(|&bit| bit > 1) {
            return Err(BtsError::VoiceBits);
        }
        match rate {
            VoiceCodec::Vselp8000 => {
                let frames = std::array::from_fn(|frame| {
                    PrioritizedSpeechFrame::from_prioritized_bits(dimrs_coding::Bits::from_fn(
                        |bit| bits[frame * dimrs_coding::speech::FRAME_BITS + bit] != 0,
                    ))
                });
                Ok(frames.into())
            }
            VoiceCodec::Vselp4200 => {
                let mut frames =
                    [[0; speech_dispatch::FRAME_BYTES]; speech_dispatch::FRAMES_PER_UNIT];
                for (frame, values) in frames
                    .iter_mut()
                    .zip(bits.as_chunks::<{ speech_dispatch::FRAME_BITS }>().0)
                {
                    for (bit, &value) in values.iter().enumerate() {
                        frame[bit / u8::BITS as usize] |= value << (bit % u8::BITS as usize);
                    }
                }
                Ok(Self::Vselp4200(frames))
            }
        }
    }

    pub fn decode(
        rate: VoiceCodec,
        symbols: &[f32; speech_dispatch::UNIT_REAL_SYMBOLS],
        variance: &[f32; speech_dispatch::UNIT_REAL_SYMBOLS],
    ) -> Result<Self, BtsError> {
        match rate {
            VoiceCodec::Vselp8000 => Ok(dimrs_coding::speech::decode(symbols, variance)?
                .frames
                .into()),
            VoiceCodec::Vselp4200 => Ok(Self::Vselp4200(
                speech_dispatch::decode(symbols, variance).sections.frames(),
            )),
        }
    }

    pub fn ntu(&self) -> [i8; NTU_RS] {
        let symbols = match self {
            Self::Vselp8000(packed) => {
                let frames = std::array::from_fn(|frame| {
                    PrioritizedSpeechFrame::from_prioritized_bits(dimrs_coding::Bits::from_fn(
                        |bit| {
                            let index = frame * dimrs_coding::speech::FRAME_BITS + bit;
                            packed[index / u8::BITS as usize] & (1 << (index % u8::BITS as usize))
                                != 0
                        },
                    ))
                });
                dimrs_coding::speech::encode(&frames)
            }
            Self::Vselp4200(frames) => {
                speech_dispatch::encode(&DispatchSections::from_frames(frames))
            }
        };
        let mut ntu = [-3; NTU_RS];
        for (at, symbol) in (0..NTU_RS)
            .filter(|at| !STEAL_CODE_NTU_INDEX.contains(at))
            .zip(symbols)
        {
            ntu[at] = symbol;
        }
        ntu
    }
}

impl From<[PrioritizedSpeechFrame; FRAMES_PER_UNIT]> for SpeechUnit {
    fn from(frames: [PrioritizedSpeechFrame; FRAMES_PER_UNIT]) -> Self {
        let mut packed =
            [0; (dimrs_coding::speech::FRAME_BITS * FRAMES_PER_UNIT).div_ceil(u8::BITS as usize)];
        for (frame, bits) in frames.iter().enumerate() {
            for (bit, &value) in bits.bits().as_slice().iter().enumerate() {
                let index = frame * dimrs_coding::speech::FRAME_BITS + bit;
                packed[index / u8::BITS as usize] |= value << (index % u8::BITS as usize);
            }
        }
        Self::Vselp8000(packed)
    }
}

pub(crate) enum Encoder {
    Vselp8000(Box<dimrs_vocoder::Encoder>),
    Vselp4200(Box<dimrs_vocoder::dispatch::Encoder>),
}

impl Encoder {
    pub fn new(rate: VoiceCodec) -> Self {
        match rate {
            VoiceCodec::Vselp8000 => Self::Vselp8000(Box::new(dimrs_vocoder::Encoder::new())),
            VoiceCodec::Vselp4200 => {
                Self::Vselp4200(Box::new(dimrs_vocoder::dispatch::Encoder::new()))
            }
        }
    }

    pub fn encode(&mut self, pcm: &[f32]) -> Result<SpeechUnit, BtsError> {
        match self {
            Self::Vselp8000(encoder) => {
                let input: &[f32; dimrs_vocoder::FRAME_SAMPLES * FRAMES_PER_UNIT] =
                    pcm.try_into().map_err(|_| BtsError::VoicePcmLength)?;
                let mut frames = [PrioritizedSpeechFrame::idle(); FRAMES_PER_UNIT];
                for (output, input) in frames
                    .iter_mut()
                    .zip(input.as_chunks::<{ dimrs_vocoder::FRAME_SAMPLES }>().0)
                {
                    *output = encoder.encode(input)?;
                }
                Ok(SpeechUnit::from(frames))
            }
            Self::Vselp4200(encoder) => {
                let input: &[f32; dimrs_vocoder::dispatch::FRAME_SAMPLES
                     * speech_dispatch::FRAMES_PER_UNIT] =
                    pcm.try_into().map_err(|_| BtsError::VoicePcmLength)?;
                let mut frames =
                    [[0; speech_dispatch::FRAME_BYTES]; speech_dispatch::FRAMES_PER_UNIT];
                for (output, input) in frames.iter_mut().zip(
                    input
                        .as_chunks::<{ dimrs_vocoder::dispatch::FRAME_SAMPLES }>()
                        .0,
                ) {
                    *output = encoder.encode(input).to_frame()?;
                }
                Ok(SpeechUnit::Vselp4200(frames))
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Decoder {
    vselp_8000: dimrs_vocoder::Decoder,
    vselp_4200: dimrs_vocoder::dispatch::Decoder,
}

impl Decoder {
    pub fn decode(&mut self, unit: &SpeechUnit) -> Vec<f32> {
        match unit {
            SpeechUnit::Vselp8000(packed) => (0..FRAMES_PER_UNIT)
                .flat_map(|frame| {
                    let bits = dimrs_coding::Bits::from_fn(|bit| {
                        let index = frame * dimrs_coding::speech::FRAME_BITS + bit;
                        packed[index / u8::BITS as usize] & (1 << (index % u8::BITS as usize)) != 0
                    });
                    self.vselp_8000
                        .decode(&PrioritizedSpeechFrame::from_prioritized_bits(bits))
                })
                .collect(),
            SpeechUnit::Vselp4200(frames) => frames
                .iter()
                .flat_map(|frame| {
                    self.vselp_4200
                        .decode(&dimrs_vocoder::dispatch::Parameters::from_frame(frame))
                })
                .collect(),
        }
    }
}

pub(crate) struct SpeechBurst {
    pub rate: VoiceCodec,
    pub ntu: [i8; NTU_RS],
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_transport_preserves_encoded_speech_at_both_codecs() {
        for codec in [VoiceCodec::Vselp8000, VoiceCodec::Vselp4200] {
            let pcm = (0..codec.samples())
                .map(|sample| (sample as f32 * 0.1).sin() * 0.1)
                .collect::<Vec<_>>();
            let unit = Encoder::new(codec).encode(&pcm).unwrap();
            let packed = unit.packed();
            assert_eq!(SpeechUnit::from_packed(codec, &packed).unwrap(), unit);
            assert!(SpeechUnit::from_packed(codec, &packed[..packed.len() - 1]).is_err());
            let mut extra = packed.clone();
            extra.push(0);
            assert!(SpeechUnit::from_packed(codec, &extra).is_err());
        }
    }
}
