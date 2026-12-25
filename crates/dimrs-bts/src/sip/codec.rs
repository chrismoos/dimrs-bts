use crate::voice::{Decoder, Encoder, SpeechUnit, VoiceCodec};
use cdma_voice_gw::codec::{CodecError, EncodedSpeech, SpeechCodec, SpeechCodecFactory};
use cdma_voice_gw::proto::AirCodec;

pub(super) struct IdenCodecFactory(pub VoiceCodec);

pub(super) fn air_codec(rate: VoiceCodec) -> AirCodec {
    match rate {
        VoiceCodec::Vselp8000 => AirCodec::IdenVselp8k,
        VoiceCodec::Vselp4200 => AirCodec::IdenVselp4k2,
    }
}

impl SpeechCodecFactory for IdenCodecFactory {
    fn air_codec(&self) -> AirCodec {
        air_codec(self.0)
    }
    fn create(&self) -> Result<Box<dyn SpeechCodec>, CodecError> {
        Ok(Box::new(IdenCodec {
            rate: self.0,
            encoder: Encoder::new(self.0),
            decoder: Decoder::default(),
        }))
    }
}

struct IdenCodec {
    rate: VoiceCodec,
    encoder: Encoder,
    decoder: Decoder,
}

impl SpeechCodec for IdenCodec {
    fn frame_samples(&self) -> usize {
        self.rate.samples()
    }
    fn encode(&mut self, pcm: &[i16]) -> Result<EncodedSpeech, CodecError> {
        if pcm.len() != self.rate.samples() {
            return Err(CodecError::PcmLength {
                actual: pcm.len(),
                expected: self.rate.samples(),
            });
        }
        let samples: Vec<_> = pcm
            .iter()
            .map(|&sample| f32::from(sample) / 32768.0)
            .collect();
        let frame = self
            .encoder
            .encode(&samples)
            .map_err(|error| CodecError::Frame(error.to_string()))?;
        Ok(EncodedSpeech {
            bits: frame.bits(),
            rate_bps: self.rate.rate_bps(),
        })
    }
    fn decode(&mut self, bits: &[u8], rate_bps: u32) -> Result<Vec<i16>, CodecError> {
        if rate_bps != self.rate.rate_bps() {
            return Err(CodecError::Frame(
                "iDEN voice rate does not match the session".into(),
            ));
        }
        let unit = SpeechUnit::from_bits(self.rate, bits)
            .map_err(|error| CodecError::Frame(error.to_string()))?;
        Ok(self
            .decoder
            .decode(&unit)
            .into_iter()
            .map(|sample| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)
            .collect())
    }
}
