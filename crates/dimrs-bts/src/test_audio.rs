use std::path::Path;
use std::sync::Arc;

use crate::voice::{Encoder, VoiceCodec};
#[cfg(test)]
use dimrs_vocoder::FRAME_SAMPLES;
use dimrs_vocoder::SAMPLE_RATE;

use crate::BtsError;
use crate::control::Assignment;
use crate::traffic::SpeechQueue;

const PCM_BITS: u16 = 16;
const MAX_AUDIO_SECONDS: u32 = 60;
const BUFFERED_UNITS: usize = 3;
const PLAYBACK_TAIL_SLOTS: u64 = 20;
#[cfg(test)]
const UNIT_SAMPLES: usize = FRAME_SAMPLES * dimrs_coding::speech::FRAMES_PER_UNIT;

pub(crate) struct AudioSource(Vec<f32>);

impl AudioSource {
    fn samples(&self) -> usize {
        self.0.len()
    }

    pub fn open(path: &Path) -> Result<Arc<Self>, BtsError> {
        let error = |source| BtsError::AudioWav {
            path: path.display().to_string(),
            source,
        };
        let mut reader = hound::WavReader::open(path).map_err(error)?;
        let spec = reader.spec();
        if spec.channels != 1
            || spec.sample_rate != SAMPLE_RATE
            || spec.bits_per_sample != PCM_BITS
            || spec.sample_format != hound::SampleFormat::Int
            || reader.duration() == 0
            || reader.duration() > SAMPLE_RATE * MAX_AUDIO_SECONDS
        {
            return Err(BtsError::Config {
                field: "calls.unmatched_number_audio",
                detail: "requires a nonempty mono 8000 Hz 16-bit PCM WAV of at most 60 seconds"
                    .into(),
            });
        }
        let pcm = reader
            .samples::<i16>()
            .map(|sample| sample.map(|sample| f32::from(sample) / 32768.0))
            .collect::<Result<_, _>>()
            .map_err(error)?;
        log::info!(
            "Test-call PCM loaded: path={} samples={} rate={SAMPLE_RATE}. Voice frames are encoded live using the experimental envelope/pitch encoder",
            path.display(),
            reader.duration(),
        );
        Ok(Arc::new(Self(pcm)))
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum PlaybackMode {
    #[default]
    Once,
    Loop,
}

pub(crate) struct Playback {
    source: Arc<AudioSource>,
    position: usize,
    encoder: Option<(VoiceCodec, Encoder)>,
    mode: PlaybackMode,
    completed_loops: u64,
}

impl Playback {
    pub fn new(source: Arc<AudioSource>, mode: PlaybackMode) -> Self {
        Self {
            source,
            position: 0,
            encoder: None,
            mode,
            completed_loops: 0,
        }
    }

    pub fn description(&self) -> &'static str {
        if self.is_looping() {
            "Looping test WAV with live experimental voice transcoding"
        } else {
            "Playing test WAV with live experimental voice transcoding"
        }
    }

    pub fn is_looping(&self) -> bool {
        self.mode == PlaybackMode::Loop
    }

    pub fn duration_slots(&self) -> u64 {
        (self.source.samples() as u64 * 1000)
            .div_ceil(u64::from(SAMPLE_RATE) * crate::config::SLOT_PERIOD_MS)
            + PLAYBACK_TAIL_SLOTS
    }

    pub fn poll(
        &mut self,
        queue: &SpeechQueue,
        assignment: Assignment,
        now: u64,
    ) -> Result<(), BtsError> {
        let source_pcm = &self.source.0;
        let rate = VoiceCodec::from_interleave(assignment.channel.channel.interleave)
            .expect("validated voice channel");
        if self
            .encoder
            .as_ref()
            .is_none_or(|(current, _)| *current != rate)
        {
            self.encoder = Some((rate, Encoder::new(rate)));
        }
        let unit_samples = rate.samples();
        while queue.buffered(assignment) < BUFFERED_UNITS {
            if self.position == self.source.samples() && !self.is_looping() {
                break;
            }
            let mut pcm = [0.0; dimrs_vocoder::dispatch::FRAME_SAMPLES
                * dimrs_coding::speech_dispatch::FRAMES_PER_UNIT];
            let mut filled = 0;
            while filled < unit_samples {
                if self.position == self.source.samples() {
                    if !self.is_looping() {
                        break;
                    }
                    self.position = 0;
                    self.completed_loops += 1;
                }
                let count = (self.source.samples() - self.position).min(unit_samples - filled);
                pcm[filled..filled + count]
                    .copy_from_slice(&source_pcm[self.position..self.position + count]);
                self.position += count;
                filled += count;
            }
            let unit = self
                .encoder
                .as_mut()
                .expect("encoder selected")
                .1
                .encode(&pcm[..unit_samples])?;
            queue.push_ntu(assignment, now, unit.ntu());
            if self.position == self.source.samples() && !self.is_looping() {
                log::info!(
                    "Test-call live transcoding complete: channel={} samples={}",
                    assignment.channel.channel_identifier,
                    self.position
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::speech::{SpeechParameters, decode};

    #[test]
    fn six_to_one_wav_units_keep_three_native_frames_and_ninety_ms_cadence() {
        let source = AudioSource::open(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sample-sound.wav"
        )))
        .unwrap();
        let AudioSource(pcm) = &*source;
        const SAMPLES: usize = 1800;
        let source = Arc::new(AudioSource(pcm[..SAMPLES].to_vec()));
        let mut playback = Playback::new(Arc::clone(&source), PlaybackMode::Once);
        let config = crate::BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("example.yaml"),
        )
        .unwrap();
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let mut assignment = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 1,
                },
                dimrs_coding::SlotNumber::new(0).unwrap(),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        assignment.channel = crate::control::DedicatedChannel {
            channel: dimrs_l2::ChannelIdTable::UsIden.decode(0x29).unwrap(),
            channel_identifier: 0x29,
        };
        assignment.channel_type = dimrs_l3::ie::ChannelType::TchSingleUser;
        let tx = crate::traffic::TrafficTx::new();
        let queue = tx.speech_queue();
        playback.poll(&queue, assignment, 0).unwrap();
        assert_eq!(queue.buffered(assignment), BUFFERED_UNITS);
        let mut reference = dimrs_vocoder::dispatch::Encoder::new();
        let AudioSource(pcm) = &*source;
        let mut padded = pcm.clone();
        padded.resize(VoiceCodec::Vselp4200.samples() * BUFFERED_UNITS, 0.0);
        for (unit, samples) in padded.as_chunks::<720>().0.iter().enumerate() {
            let slot = tx
                .forwarded(assignment, 1 + unit as u64 * 6)
                .expect("buffered 6:1 units remain fresh through playback");
            let symbols = std::array::from_fn(|i| f32::from(slot.ntu[i + 2]));
            let decoded = dimrs_coding::speech_dispatch::decode(
                &symbols,
                &[1.0; dimrs_coding::speech_dispatch::UNIT_REAL_SYMBOLS],
            )
            .sections
            .frames();
            for (frame, input) in decoded.iter().zip(
                samples
                    .as_chunks::<{ dimrs_vocoder::dispatch::FRAME_SAMPLES }>()
                    .0,
            ) {
                assert_eq!(*frame, reference.encode(input).to_frame().unwrap());
            }
        }
        assert_eq!(playback.position, SAMPLES);
        assert!(tx.forwarded(assignment, 19).is_none());
    }

    #[test]
    fn pcm_recording_is_transcoded_once_with_bounded_buffering_at_live_slot_cadence() {
        let source = AudioSource::open(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/sample-sound.wav"
        )))
        .unwrap();
        let AudioSource(source_pcm) = &*source;
        let samples = source_pcm.len();
        let mut playback = Playback::new(Arc::clone(&source), PlaybackMode::Once);
        assert_eq!(playback.position, 0);
        let config = crate::BtsConfig::parse(
            include_str!("../tests/data/bts.example.yaml"),
            Path::new("bts.example.yaml"),
        )
        .unwrap();
        let mut control = crate::control::ControlPlane::new(&config).unwrap();
        let mut assignment = control
            .on_channel_request(
                dimrs_l3::ChannelRequest {
                    setup_reason: dimrs_l3::SetupReason::Registration,
                    random_reference: 1,
                },
                dimrs_coding::SlotNumber::new(0).unwrap(),
                0,
                0,
            )
            .unwrap()
            .assignment()
            .unwrap();
        assignment.channel = crate::control::DedicatedChannel {
            channel: dimrs_l2::ChannelIdTable::UsIden.decode(0x19).unwrap(),
            channel_identifier: 0x19,
        };
        assignment.channel_type = dimrs_l3::ie::ChannelType::TchSingleUser;
        let tx = crate::traffic::TrafficTx::new();
        let queue = tx.speech_queue();
        let mut units = 0;
        let mut active_frames = 0;
        for now in 0..playback.duration_slots() {
            if now % 6 == 0 {
                playback.poll(&queue, assignment, now).unwrap();
                assert!(queue.buffered(assignment) <= BUFFERED_UNITS);
            }
            if now % 3 == 1
                && let Some(slot) = tx.forwarded(assignment, now)
            {
                let symbols = std::array::from_fn(|index| f32::from(slot.ntu[index + 2]));
                let unit = decode(&symbols, &[1.0; 332]).unwrap();
                active_frames += unit
                    .frames
                    .iter()
                    .filter(|frame| SpeechParameters::from_bits(&frame.parameter_bits()).r0 > 0)
                    .count();
                units += 1;
            }
        }
        assert_eq!(playback.position, samples);
        assert_eq!(units, samples.div_ceil(UNIT_SAMPLES));
        assert!(active_frames > 0);
        assert_eq!(queue.counts(), (units as u64, units as u64));
        let mut looping = Playback::new(Arc::clone(&source), PlaybackMode::Loop);
        let mut reference = dimrs_vocoder::Encoder::new();
        let mut reference_position = 0;
        for now in 0..playback.duration_slots() * 3 {
            if now % 6 == 0 {
                looping.poll(&queue, assignment, now).unwrap();
                assert!(queue.buffered(assignment) <= BUFFERED_UNITS);
            }
            if now % 3 == 1 {
                let slot = tx
                    .forwarded(assignment, now)
                    .expect("looping audio must not underrun");
                let symbols = std::array::from_fn(|index| f32::from(slot.ntu[index + 2]));
                let unit = decode(&symbols, &[1.0; 332]).unwrap();
                for actual in unit.frames {
                    let pcm = std::array::from_fn(|_| {
                        let sample = source_pcm[reference_position];
                        reference_position = (reference_position + 1) % source_pcm.len();
                        sample
                    });
                    assert_eq!(actual, reference.encode(&pcm).unwrap());
                }
            }
        }
        assert!(looping.completed_loops >= 3);
    }
}
