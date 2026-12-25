use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::voice::{Encoder, VoiceCodec};
use dimrs_coding::maps::NTU_RS;
use dimrs_vocoder::FRAME_SAMPLES;
use tonic::Status;

const CHUNK_SAMPLES: usize = FRAME_SAMPLES * 4;
const CHUNK_BYTES: usize = CHUNK_SAMPLES * size_of::<i16>();
const MAX_SESSIONS: usize = 4;
const MAX_BUFFERED_UNITS: usize = 4;
const AUDIO_MAX_AGE: Duration = Duration::from_millis(180);
const SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

struct AudioUnit {
    created: Instant,
    ntu: [i8; NTU_RS],
}

struct Session {
    encoder: Option<(VoiceCodec, Encoder)>,
    next_sequence: u64,
    /// `None` for a transmission that lasts until the talker ends it.
    remaining_samples: Option<usize>,
    last_activity: Instant,
    units: VecDeque<AudioUnit>,
}

#[derive(Clone, Default)]
pub(crate) struct AudioIngress(Arc<Mutex<BTreeMap<i64, Session>>>);

impl AudioIngress {
    pub fn clear(&self) {
        if let Ok(mut sessions) = self.0.lock() {
            sessions.clear();
        }
    }

    pub fn open(&self, id: i64, duration_ms: u32) -> Result<(), Status> {
        let mut sessions = self
            .0
            .lock()
            .map_err(|_| Status::internal("Audio lock poisoned"))?;
        sessions.retain(|_, session| session.last_activity.elapsed() < SESSION_IDLE_TIMEOUT);
        if sessions.contains_key(&id) {
            return Ok(());
        }
        if sessions.len() >= MAX_SESSIONS {
            return Err(Status::resource_exhausted(
                "Too many microphone dispatch sessions",
            ));
        }
        sessions.insert(
            id,
            Session {
                encoder: None,
                next_sequence: 0,
                remaining_samples: (duration_ms != crate::dispatch::controller::UNTIL_ENDED_MS)
                    .then(|| {
                        duration_ms as usize * dimrs_vocoder::SAMPLE_RATE as usize
                            / Duration::from_secs(1).as_millis() as usize
                    }),
                last_activity: Instant::now(),
                units: VecDeque::new(),
            },
        );
        Ok(())
    }

    pub fn contains(&self, id: i64) -> bool {
        self.0
            .lock()
            .is_ok_and(|sessions| sessions.contains_key(&id))
    }

    pub fn close(&self, id: i64) {
        if let Ok(mut sessions) = self.0.lock() {
            sessions.remove(&id);
        }
    }

    pub fn push(
        &self,
        id: i64,
        sequence: u64,
        bytes: &[u8],
        rate: VoiceCodec,
    ) -> Result<(), Status> {
        if bytes.len() != CHUNK_BYTES {
            return Err(Status::invalid_argument(
                "Audio requires exactly 720 signed 16-bit little-endian samples at 8000 Hz",
            ));
        }
        let mut sessions = self
            .0
            .lock()
            .map_err(|_| Status::internal("Audio lock poisoned"))?;
        let session = sessions.get_mut(&id).ok_or_else(|| {
            Status::failed_precondition("No microphone session for this dispatch")
        })?;
        if session.last_activity.elapsed() >= SESSION_IDLE_TIMEOUT
            || session
                .remaining_samples
                .is_some_and(|remaining| remaining < CHUNK_SAMPLES)
        {
            return Err(Status::failed_precondition("Microphone session expired"));
        }
        if sequence != session.next_sequence {
            return Err(Status::invalid_argument("Audio sequence is out of order"));
        }
        let pcm: [f32; CHUNK_SAMPLES] = std::array::from_fn(|index| {
            f32::from(i16::from_le_bytes([bytes[index * 2], bytes[index * 2 + 1]])) / 32768.0
        });
        if session
            .encoder
            .as_ref()
            .is_some_and(|(current, _)| *current != rate)
        {
            return Err(Status::failed_precondition(
                "Voice rate changed during microphone session",
            ));
        }
        let (_, encoder) = session
            .encoder
            .get_or_insert_with(|| (rate, Encoder::new(rate)));
        for samples in pcm.chunks_exact(rate.samples()) {
            let speech = encoder
                .encode(samples)
                .map_err(|error| Status::invalid_argument(error.to_string()))?;
            while session.units.len() >= MAX_BUFFERED_UNITS {
                session.units.pop_front();
            }
            session.units.push_back(AudioUnit {
                created: Instant::now(),
                ntu: speech.ntu(),
            });
        }
        session.next_sequence += 1;
        session.last_activity = Instant::now();
        if let Some(remaining) = &mut session.remaining_samples {
            *remaining -= CHUNK_SAMPLES;
        }
        Ok(())
    }

    pub fn drain(&self, id: i64) -> Vec<[i8; NTU_RS]> {
        // The receiver must not wait for the HTTP worker's encoder.
        let Ok(mut sessions) = self.0.try_lock() else {
            return Vec::new();
        };
        let Some(session) = sessions.get_mut(&id) else {
            return Vec::new();
        };
        session
            .units
            .drain(..)
            .filter(|unit| unit.created.elapsed() < AUDIO_MAX_AGE)
            .map(|unit| unit.ntu)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_to_one_microphone_chunk_is_one_complete_ninety_ms_unit() {
        let audio = AudioIngress::default();
        audio.open(1, 1000).unwrap();
        let samples: Vec<_> = (0..CHUNK_SAMPLES)
            .map(|i| ((i as f32 * 0.1).sin() * 8000.0) as i16)
            .collect();
        let bytes: Vec<_> = samples
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect();
        audio.push(1, 0, &bytes, VoiceCodec::Vselp4200).unwrap();
        let units = audio.drain(1);
        assert_eq!(units.len(), 1);
        let pcm: Vec<_> = samples
            .into_iter()
            .map(|sample| f32::from(sample) / 32768.0)
            .collect();
        assert_eq!(
            units[0],
            Encoder::new(VoiceCodec::Vselp4200)
                .encode(&pcm)
                .unwrap()
                .ntu()
        );
        assert!(audio.push(1, 1, &bytes, VoiceCodec::Vselp8000).is_err());
    }

    #[test]
    fn an_open_ended_session_accepts_audio_until_it_goes_idle() {
        const CHUNKS: u64 = 1000;
        let audio = AudioIngress::default();
        let pcm = vec![0; CHUNK_BYTES];
        audio
            .open(1, crate::dispatch::controller::UNTIL_ENDED_MS)
            .unwrap();
        for sequence in 0..CHUNKS {
            audio
                .push(1, sequence, &pcm, VoiceCodec::Vselp8000)
                .unwrap();
        }
        audio.0.lock().unwrap().get_mut(&1).unwrap().last_activity =
            Instant::now() - SESSION_IDLE_TIMEOUT;
        assert!(audio.push(1, CHUNKS, &pcm, VoiceCodec::Vselp8000).is_err());
    }

    #[test]
    fn microphone_audio_is_bounded_ordered_and_expires_without_crossing_sessions() {
        let audio = AudioIngress::default();
        let pcm = vec![0; CHUNK_BYTES];
        assert!(audio.push(1, 0, &pcm, VoiceCodec::Vselp8000).is_err());
        audio.open(1, 1000).unwrap();
        audio.open(2, 1000).unwrap();
        assert!(audio.push(1, 0, &[0], VoiceCodec::Vselp8000).is_err());
        assert!(audio.push(1, 1, &pcm, VoiceCodec::Vselp8000).is_err());
        audio.push(1, 0, &pcm, VoiceCodec::Vselp8000).unwrap();
        assert!(audio.push(1, 0, &pcm, VoiceCodec::Vselp8000).is_err());
        audio.push(1, 1, &pcm, VoiceCodec::Vselp8000).unwrap();
        assert_eq!(audio.drain(1).len(), MAX_BUFFERED_UNITS);
        assert!(audio.drain(2).is_empty());
        audio.push(2, 0, &pcm, VoiceCodec::Vselp8000).unwrap();
        {
            let mut sessions = audio.0.lock().unwrap();
            for unit in &mut sessions.get_mut(&2).unwrap().units {
                unit.created = Instant::now() - AUDIO_MAX_AGE;
            }
        }
        assert!(audio.drain(2).is_empty());
        audio.close(1);
        assert!(audio.push(1, 2, &pcm, VoiceCodec::Vselp8000).is_err());
        audio.open(1, 90).unwrap();
        audio.push(1, 0, &pcm, VoiceCodec::Vselp8000).unwrap();
        assert!(audio.push(1, 1, &pcm, VoiceCodec::Vselp8000).is_err());
        audio.clear();
        assert!(audio.drain(1).is_empty());
        assert!(audio.push(2, 1, &pcm, VoiceCodec::Vselp8000).is_err());
    }
}
