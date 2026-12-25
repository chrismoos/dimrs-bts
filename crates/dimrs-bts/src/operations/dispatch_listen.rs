use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
use crate::voice::VoiceCodec;
use crate::voice::{Decoder, SpeechBurst, SpeechUnit};
#[cfg(test)]
use dimrs_coding::maps::NTU_RS;
use tokio::sync::{Semaphore, broadcast};
use tokio_stream::{StreamExt, wrappers::BroadcastStream};
use tonic::Status;

use super::proto;

const AUDIO_BUFFER_UNITS: usize = 8;
const MAX_LISTENERS: usize = 8;
const MAX_AUDIO_AGE: Duration = Duration::from_millis(250);
const FIRST_SPEECH_RS: usize = 2;
const MAX_GROUP_ID: u32 = 0xFF_FFFF;

struct AudioUnit {
    network: String,
    group_id: u32,
    talker_id: u32,
    run: String,
    dispatch_id: i64,
    created: Instant,
    speech: SpeechBurst,
}

#[derive(Clone)]
pub(crate) struct AudioMonitor {
    sender: broadcast::Sender<Arc<AudioUnit>>,
    listeners: Arc<Semaphore>,
}

impl Default for AudioMonitor {
    fn default() -> Self {
        Self {
            sender: broadcast::channel(AUDIO_BUFFER_UNITS).0,
            listeners: Arc::new(Semaphore::new(MAX_LISTENERS)),
        }
    }
}

impl AudioMonitor {
    pub fn publish(
        &self,
        network: &str,
        group_id: u32,
        talker_id: u32,
        run: &str,
        dispatch_id: i64,
        speech: SpeechBurst,
    ) {
        if self.sender.receiver_count() == 0 {
            return;
        }
        let _ = self.sender.send(Arc::new(AudioUnit {
            network: network.into(),
            group_id,
            talker_id,
            run: run.into(),
            dispatch_id,
            created: Instant::now(),
            speech,
        }));
    }

    pub fn subscribe(
        &self,
        request: proto::ListenDispatchRequest,
    ) -> Result<
        impl tokio_stream::Stream<Item = Result<proto::DispatchAudioChunk, Status>> + Send + 'static,
        Status,
    > {
        if request.network.is_empty() || !(1..=MAX_GROUP_ID).contains(&request.group_id) {
            return Err(Status::invalid_argument(
                "Select a network and talkgroup ID",
            ));
        }
        let permit = self
            .listeners
            .clone()
            .try_acquire_owned()
            .map_err(|_| Status::resource_exhausted("Too many talkgroup listeners"))?;
        let mut decoder = Decoder::default();
        let mut session = None;
        let mut last_audio: Option<Instant> = None;
        let mut dropped = 0;
        let ready = proto::DispatchAudioChunk {
            sample_rate_hz: dimrs_vocoder::SAMPLE_RATE,
            ..Default::default()
        };
        let audio = BroadcastStream::new(self.sender.subscribe()).filter_map(move |unit| {
            let _permit = &permit;
            let unit = match unit {
                Ok(unit) => unit,
                Err(tokio_stream::wrappers::errors::BroadcastStreamRecvError::Lagged(count)) => {
                    dropped += count;
                    decoder = Decoder::default();
                    return None;
                }
            };
            if unit.network != request.network || unit.group_id != request.group_id {
                return None;
            }
            if unit.created.elapsed() > MAX_AUDIO_AGE {
                dropped += 1;
                decoder = Decoder::default();
                return None;
            }
            let key = (
                unit.run.clone(),
                unit.dispatch_id,
                unit.talker_id,
                unit.speech.rate,
            );
            if session.as_ref() != Some(&key)
                || last_audio.is_some_and(|last| last.elapsed() > MAX_AUDIO_AGE)
            {
                decoder = Decoder::default();
                session = Some(key);
            }
            let symbols =
                std::array::from_fn(|index| f32::from(unit.speech.ntu[FIRST_SPEECH_RS + index]));
            let speech = match SpeechUnit::decode(
                unit.speech.rate,
                &symbols,
                &[1.0; dimrs_coding::speech::UNIT_REAL_SYMBOLS],
            ) {
                Ok(speech) => speech,
                Err(_) => {
                    decoder = Decoder::default();
                    dropped += 1;
                    return None;
                }
            };
            last_audio = Some(Instant::now());
            let pcm_s16le = decoder
                .decode(&speech)
                .into_iter()
                .flat_map(|sample| {
                    ((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16).to_le_bytes()
                })
                .collect();
            Some(Ok(proto::DispatchAudioChunk {
                sample_rate_hz: dimrs_vocoder::SAMPLE_RATE,
                pcm_s16le,
                talker_id: unit.talker_id,
                dispatch_id: unit.dispatch_id,
                dropped_chunks: dropped,
            }))
        });
        Ok(tokio_stream::once(Ok(ready)).chain(audio))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(network: &str) -> proto::ListenDispatchRequest {
        proto::ListenDispatchRequest {
            network: network.into(),
            group_id: 1,
        }
    }

    fn speech() -> [i8; NTU_RS] {
        let mut encoder = dimrs_vocoder::Encoder::new();
        let pcm = std::array::from_fn(|index| (index as f32 * 0.1).sin() * 0.2);
        let frames = std::array::from_fn(|_| encoder.encode(&pcm).unwrap());
        crate::traffic::speech_ntu(&frames)
    }

    #[tokio::test]
    async fn listening_filters_network_and_group_and_decodes_live_pcm() {
        let monitor = AudioMonitor::default();
        let mut stream = Box::pin(monitor.subscribe(request("316-1")).unwrap());
        assert!(stream.next().await.unwrap().unwrap().pcm_s16le.is_empty());
        let ntu = speech();
        monitor.publish(
            "other",
            1,
            2,
            "run",
            1,
            SpeechBurst {
                ntu,
                rate: VoiceCodec::Vselp8000,
            },
        );
        monitor.publish(
            "316-1",
            2,
            2,
            "run",
            1,
            SpeechBurst {
                ntu,
                rate: VoiceCodec::Vselp8000,
            },
        );
        monitor.publish(
            "316-1",
            1,
            2,
            "run",
            1,
            SpeechBurst {
                ntu,
                rate: VoiceCodec::Vselp8000,
            },
        );
        let chunk = tokio::time::timeout(Duration::from_secs(1), stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(
            (chunk.sample_rate_hz, chunk.talker_id, chunk.dispatch_id),
            (8000, 2, 1)
        );
        assert_eq!(
            chunk.pcm_s16le.len(),
            dimrs_vocoder::FRAME_SAMPLES * dimrs_coding::speech::FRAMES_PER_UNIT * size_of::<i16>()
        );
        assert!(chunk.pcm_s16le.iter().any(|byte| *byte != 0));
    }

    #[tokio::test]
    async fn six_to_one_listening_decodes_all_three_frames_in_channel_order() {
        let monitor = AudioMonitor::default();
        let mut stream = Box::pin(monitor.subscribe(request("316-1")).unwrap());
        stream.next().await.unwrap().unwrap();
        let mut encoder = crate::voice::Encoder::new(VoiceCodec::Vselp4200);
        let pcm: Vec<_> = (0..VoiceCodec::Vselp4200.samples())
            .map(|index| (index as f32 * 0.1).sin() * 0.2)
            .collect();
        let speech = encoder.encode(&pcm).unwrap();
        monitor.publish(
            "316-1",
            1,
            2,
            "run",
            1,
            SpeechBurst {
                ntu: speech.ntu(),
                rate: VoiceCodec::Vselp4200,
            },
        );
        let chunk = tokio::time::timeout(Duration::from_secs(1), stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let expected: Vec<_> = Decoder::default()
            .decode(&speech)
            .into_iter()
            .flat_map(|sample| {
                ((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16).to_le_bytes()
            })
            .collect();
        assert_eq!(chunk.pcm_s16le, expected);
        assert_eq!(
            chunk.pcm_s16le.len(),
            VoiceCodec::Vselp4200.samples() * size_of::<i16>()
        );
        assert!(chunk.pcm_s16le.iter().any(|&byte| byte != 0));
    }

    #[tokio::test]
    async fn slow_listeners_skip_backlog_and_release_their_capacity_on_drop() {
        let monitor = AudioMonitor::default();
        let mut stream = Box::pin(monitor.subscribe(request("316-1")).unwrap());
        stream.next().await.unwrap().unwrap();
        let ntu = speech();
        for _ in 0..AUDIO_BUFFER_UNITS * 4 {
            monitor.publish(
                "316-1",
                1,
                2,
                "run",
                1,
                SpeechBurst {
                    ntu,
                    rate: VoiceCodec::Vselp8000,
                },
            );
        }
        let chunk = stream.next().await.unwrap().unwrap();
        assert!(chunk.dropped_chunks > 0);
        drop(stream);
        let streams: Vec<_> = (0..MAX_LISTENERS)
            .map(|_| monitor.subscribe(request("316-1")).unwrap())
            .collect();
        assert!(monitor.subscribe(request("316-1")).is_err());
        drop(streams);
        assert!(monitor.subscribe(request("316-1")).is_ok());
    }

    #[test]
    fn invalid_group_subscriptions_are_rejected() {
        let monitor = AudioMonitor::default();
        assert!(monitor.subscribe(request("")).is_err());
        assert!(
            monitor
                .subscribe(proto::ListenDispatchRequest {
                    network: "316-1".into(),
                    group_id: 0
                })
                .is_err()
        );
    }
}
