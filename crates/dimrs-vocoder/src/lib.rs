pub mod dispatch;
mod vselp;

mod decoder;
mod encoder;
mod tables;

pub use decoder::Decoder;
pub use encoder::Encoder;

pub const SAMPLE_RATE: u32 = 8000;
pub const FRAME_SAMPLES: usize = 180;
const SUBFRAME_SAMPLES: usize = 36;
const LPC_ORDER: usize = 10;
const SUBFRAMES: usize = 5;
const LAG_DELTA_CENTER: u8 = 8;
const NEUTRAL_LPC: [u16; 3] = [356, 369, 203];
const ENERGY_REFERENCE_INDEX: f64 = 12.0;
const ENERGY_REFERENCE_RMS: f64 = 0.13;
const ENERGY_INDEX_PER_DECADE: f64 = 10.0;
const HIGH_PASS_FEEDBACK: f64 = 0.98;

#[derive(Debug, thiserror::Error)]
pub enum CodecError {
    #[error("nonfinite PCM sample at index {index}")]
    NonFinitePcm { index: usize },
    #[error("{samples} PCM samples is not one whole frame")]
    FrameLength { samples: usize },
    #[error("a {frame:?} frame cannot be decoded by a {transcoder:?} transcoder")]
    RateMismatch { transcoder: Rate, frame: Rate },
    #[error(transparent)]
    Coding(#[from] dimrs_coding::CodingError),
}

fn prediction(reflection: &[f64; LPC_ORDER]) -> [f64; LPC_ORDER + 1] {
    let mut coefficients = [0.0; LPC_ORDER + 1];
    coefficients[0] = 1.0;
    for (index, &value) in reflection.iter().enumerate() {
        let previous = coefficients;
        for at in 1..=index + 1 {
            coefficients[at] = previous[at] + value * previous[index + 1 - at];
        }
    }
    coefficients
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Rate {
    #[default]
    Interconnect,
    Dispatch,
}

impl Rate {
    pub fn frame_samples(self) -> usize {
        match self {
            Self::Interconnect => FRAME_SAMPLES,
            Self::Dispatch => dispatch::FRAME_SAMPLES,
        }
    }

    pub fn bits_per_second(self) -> u32 {
        match self {
            Self::Interconnect => 8000,
            Self::Dispatch => 4200,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechFrame {
    Interconnect(dimrs_coding::speech::PrioritizedSpeechFrame),
    Dispatch(dispatch::Parameters),
}

impl SpeechFrame {
    pub fn rate(&self) -> Rate {
        match self {
            Self::Interconnect(_) => Rate::Interconnect,
            Self::Dispatch(_) => Rate::Dispatch,
        }
    }
}

pub enum Transcoder {
    Interconnect(Box<(Encoder, Decoder)>),
    Dispatch(Box<(dispatch::Encoder, dispatch::Decoder)>),
}

impl Transcoder {
    pub fn new(rate: Rate) -> Self {
        match rate {
            Rate::Interconnect => Self::Interconnect(Box::new((Encoder::new(), Decoder::new()))),
            Rate::Dispatch => Self::Dispatch(Box::new((
                dispatch::Encoder::new(),
                dispatch::Decoder::new(),
            ))),
        }
    }

    pub fn rate(&self) -> Rate {
        match self {
            Self::Interconnect(_) => Rate::Interconnect,
            Self::Dispatch(_) => Rate::Dispatch,
        }
    }

    pub fn frame_samples(&self) -> usize {
        self.rate().frame_samples()
    }

    pub fn encode(&mut self, pcm: &[f32]) -> Result<SpeechFrame, CodecError> {
        match self {
            Self::Interconnect(pair) => {
                let samples = pcm
                    .try_into()
                    .map_err(|_| CodecError::FrameLength { samples: pcm.len() })?;
                Ok(SpeechFrame::Interconnect(pair.0.encode(samples)?))
            }
            Self::Dispatch(pair) => {
                let samples = pcm
                    .try_into()
                    .map_err(|_| CodecError::FrameLength { samples: pcm.len() })?;
                Ok(SpeechFrame::Dispatch(pair.0.encode(samples)))
            }
        }
    }

    pub fn decode(&mut self, frame: &SpeechFrame) -> Result<Vec<f32>, CodecError> {
        match (self, frame) {
            (Self::Interconnect(pair), SpeechFrame::Interconnect(frame)) => {
                Ok(pair.1.decode(frame).to_vec())
            }
            (Self::Dispatch(pair), SpeechFrame::Dispatch(parameters)) => {
                Ok(pair.1.decode(parameters).to_vec())
            }
            (transcoder, frame) => Err(CodecError::RateMismatch {
                transcoder: transcoder.rate(),
                frame: frame.rate(),
            }),
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.rate());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::speech::{Excitation, SpeechParameters};

    #[test]
    fn silent_pcm_encodes_as_zero_energy_and_decodes_silent() {
        let mut encoder = Encoder::new();
        let mut decoder = Decoder::new();
        for _ in 0..4 {
            let frame = encoder.encode(&[0.0; FRAME_SAMPLES]).unwrap();
            let parameters = SpeechParameters::from_bits(&frame.parameter_bits());
            assert_eq!((parameters.r0, parameters.lpc), (0, NEUTRAL_LPC));
            assert_eq!(decoder.decode(&frame), [0.0; FRAME_SAMPLES]);
        }
    }

    #[test]
    fn steady_voiced_pcm_encodes_pitch_and_energy_in_handset_parameters() {
        let mut encoder = Encoder::new();
        let mut decoder = Decoder::new();
        let frequency = 100.0;
        let mut last = None;
        for frame in 0..10 {
            let pcm = std::array::from_fn(|sample| {
                (std::f64::consts::TAU * frequency * (frame * FRAME_SAMPLES + sample) as f64
                    / f64::from(SAMPLE_RATE))
                .sin() as f32
                    * 0.2
            });
            let encoded = encoder.encode(&pcm).unwrap();
            let decoded = decoder.decode(&encoded);
            assert!(
                decoded
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
            );
            last = Some(SpeechParameters::from_bits(&encoded.parameter_bits()));
        }
        let parameters = last.unwrap();
        assert!((10..=15).contains(&parameters.r0));
        let Excitation::Voiced { subframes, .. } = parameters.excitation else {
            panic!("100 Hz input must be voiced");
        };
        assert!((tables::lag(subframes[2].lag) - 80.0).abs() <= 2.0);
        assert_eq!(
            subframes.map(|subframe| subframe.lag),
            [8, 8, subframes[2].lag, 8, 8]
        );
    }

    #[test]
    fn disabled_interpolation_ignores_previous_silent_frame_spectrum() {
        use dimrs_coding::speech::PrioritizedSpeechFrame;

        let mut target = tables::templates()[0];
        let mut previous = target;
        previous.r0 = 0;
        let mut render = |lpc, interpolate| {
            let mut decoder = Decoder::new();
            previous.lpc = lpc;
            let silent = PrioritizedSpeechFrame::from_parameter_bits(&previous.to_bits().unwrap());
            assert_eq!(decoder.decode(&silent), [0.0; FRAME_SAMPLES]);
            target.soft_interpolation = interpolate;
            decoder.decode(&PrioritizedSpeechFrame::from_parameter_bits(
                &target.to_bits().unwrap(),
            ))
        };
        let direct_a = render(NEUTRAL_LPC, false);
        let direct_b = render([0, 0, 0], false);
        assert_eq!(direct_a, direct_b);
        assert_ne!(render(NEUTRAL_LPC, true), render([0, 0, 0], true));
        assert!(direct_a.iter().any(|sample| sample.abs() > 0.001));
    }

    #[test]
    fn invalid_pcm_does_not_poison_following_frames() {
        let mut encoder = Encoder::new();
        let mut invalid = [0.0; FRAME_SAMPLES];
        invalid[7] = f32::NAN;
        assert!(matches!(
            encoder.encode(&invalid),
            Err(CodecError::NonFinitePcm { index: 7 })
        ));
        assert_eq!(
            encoder
                .encode(&[0.0; FRAME_SAMPLES])
                .unwrap()
                .parameter_bits()
                .uint(0, 5),
            0
        );
    }
}
