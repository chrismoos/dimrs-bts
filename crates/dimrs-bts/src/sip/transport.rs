use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cdma_voice_gw::embedded::{ControlStream, EmbeddedGateway, MediaStream};
use cdma_voice_gw::proto as wire;
use cdma_voice_gw::proto::gateway_to_msc_event::Event as GatewayEvent;
use cdma_voice_gw::proto::msc_to_gateway_event::Event as ControlEvent;
use crossbeam_channel::{Receiver, Sender};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use super::backend::Command;
use super::codec::{IdenCodecFactory, air_codec};
use super::{Audio, Destination, Error, Event, SipConfig};
use crate::voice::{SpeechUnit, VoiceCodec};

const STATS_PERIOD: Duration = Duration::from_secs(1);
const STATS_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_SESSIONS: usize = 8;
const POLL_PERIOD: Duration = Duration::from_millis(2);
const DTMF_PERIOD: Duration = Duration::from_millis(50);
const DTMF_MAX_DURATION: Duration = Duration::from_secs(7);
const DTMF_END_REPETITIONS: usize = 3;
const DTMF_VOLUME_ATTENUATION_DB: u32 = 10;
const CONTROL_CAPACITY: usize = 64;
const MEDIA_CAPACITY: usize = 16;
const RELEASE_TIMEOUT: Duration = Duration::from_secs(2);
const SETUP_TIMEOUT: Duration = Duration::from_secs(20);
const DTMF_DIGITS: &[u8; 16] = b"0123456789*#ABCD";

pub(super) struct Transport {
    runtime: tokio::runtime::Runtime,
    state: State,
}

struct State {
    config: SipConfig,
    rate: VoiceCodec,
    embedded: Option<EmbeddedGateway>,
    control: mpsc::Sender<wire::MscToGatewayEvent>,
    media: mpsc::Sender<wire::AirVoiceFrame>,
    control_events: ControlStream,
    media_frames: MediaStream,
    sessions: BTreeMap<String, Session>,
    stats: mpsc::Receiver<Vec<crate::operations::proto::MediaDiagnostics>>,
    stats_task: tokio::task::JoinHandle<()>,
    calls: Sender<Event>,
    groups: Sender<Event>,
}

struct Session {
    audio: Audio,
    group: bool,
    connected: bool,
    early_media: bool,
    answer_codec: Option<String>,
    release_status: Option<u16>,
    deadline: Option<Instant>,
    next_sequence: u64,
    digit: Option<HeldDigit>,
}

struct HeldDigit {
    code: u8,
    started: Instant,
    next: Instant,
    first: bool,
}

impl Transport {
    pub fn new(
        config: SipConfig,
        rate: VoiceCodec,
        calls: Sender<Event>,
        groups: Sender<Event>,
    ) -> Result<Self, Error> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let state = runtime.block_on(State::new(config, rate, calls, groups))?;
        Ok(Self { runtime, state })
    }

    /// Returns true when stopped on request, false when the gateway connection ended.
    pub fn run(&mut self, commands: &Receiver<Command>, stopped: &Receiver<()>) -> bool {
        self.runtime.block_on(self.state.run(commands, stopped))
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        if let Some(embedded) = self.state.embedded.take()
            && let Err(error) = self.runtime.block_on(embedded.shutdown())
        {
            log::warn!("Embedded voice gateway shutdown failed: {error}");
        }
    }
}

impl State {
    async fn new(
        config: SipConfig,
        rate: VoiceCodec,
        calls: Sender<Event>,
        groups: Sender<Event>,
    ) -> Result<Self, Error> {
        let gateway_config = gateway_config(&config)?;
        let sip_listen_addr = gateway_config.sip.listen_addr.clone();
        let service = cdma_voice_gw::service::VoiceGatewayService::try_new_with_codec_factory(
            gateway_config,
            Arc::new(IdenCodecFactory(rate)),
        )?;
        let embedded = EmbeddedGateway::start(service).await?;
        let mut client = embedded
            .client()
            .await
            .map_err(|error| Error::Rpc(error.to_string()))?;
        let (control, incoming) = mpsc::channel(CONTROL_CAPACITY);
        let control_events = client
            .control(ReceiverStream::new(incoming))
            .await
            .map_err(|error| Error::Rpc(error.to_string()))?
            .into_inner();
        let (media, incoming) = mpsc::channel(MEDIA_CAPACITY);
        let media_frames = client
            .media(ReceiverStream::new(incoming))
            .await
            .map_err(|error| Error::Rpc(error.to_string()))?
            .into_inner();
        log::info!(
            "Shared voice gateway embedded: grpc={} sip={}",
            embedded.address(),
            sip_listen_addr
        );
        let mut stats_client = client.clone();
        let (stats_sender, stats) = mpsc::channel(1);
        let stats_task = tokio::spawn(async move {
            let mut period = tokio::time::interval(STATS_PERIOD);
            period.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                period.tick().await;
                let result = tokio::time::timeout(
                    STATS_TIMEOUT,
                    stats_client.get_media_stats(wire::MediaStatsRequest {
                        session_ids: Vec::new(),
                    }),
                )
                .await;
                if let Ok(Ok(response)) = result {
                    let sampled = crate::operations::unix_ms();
                    let samples = response
                        .into_inner()
                        .sessions
                        .into_iter()
                        .map(|stats| diagnostics(stats, sampled))
                        .collect();
                    match stats_sender.try_send(samples) {
                        Ok(()) | Err(mpsc::error::TrySendError::Full(_)) => {}
                        Err(mpsc::error::TrySendError::Closed(_)) => break,
                    }
                }
            }
        });
        Ok(Self {
            stats,
            stats_task,
            config,
            rate,
            embedded: Some(embedded),
            control,
            media,
            control_events,
            media_frames,
            sessions: BTreeMap::new(),
            calls,
            groups,
        })
    }

    fn send(&self, event: ControlEvent) -> Result<(), Error> {
        self.control
            .try_send(wire::MscToGatewayEvent {
                event_id: String::new(),
                event: Some(event),
            })
            .map_err(|_| Error::QueueFull)
    }

    fn emit(&self, group: bool, event: Event) -> Result<(), Error> {
        (if group { &self.groups } else { &self.calls })
            .try_send(event)
            .map_err(|_| Error::QueueFull)
    }

    fn finish(&mut self, id: &str, status: u16) -> Result<(), Error> {
        if let Some(session) = self.sessions.remove(id) {
            self.emit(
                session.group,
                Event::Ended {
                    id: id.to_owned(),
                    status,
                },
            )?;
        }
        Ok(())
    }

    fn release(&mut self, id: &str, status: u16) -> Result<(), Error> {
        if self
            .sessions
            .get(id)
            .is_none_or(|session| session.release_status.is_some())
        {
            return Ok(());
        }
        if self
            .sessions
            .get(id)
            .is_some_and(|session| !session.connected)
        {
            self.send(ControlEvent::InboundCallReject(wire::InboundCallReject {
                session_id: id.to_owned(),
                sip_status: u32::from(status),
            }))?;
        }
        self.send(ControlEvent::ReleaseCall(wire::ReleaseCall {
            session_id: id.to_owned(),
            reason: wire::ReleaseReason::MobileReleased as i32,
        }))?;
        if let Some(session) = self.sessions.get_mut(id) {
            session.release_status = Some(status);
            session.deadline = Some(Instant::now() + RELEASE_TIMEOUT);
        }
        Ok(())
    }

    async fn run(&mut self, commands: &Receiver<Command>, stopped: &Receiver<()>) -> bool {
        let mut poll = tokio::time::interval(POLL_PERIOD);
        poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut requested = false;
        loop {
            let result = tokio::select! {
                _ = poll.tick() => {
                    if stopped.try_recv().is_ok() { requested = true; break; }
                    for command in commands.try_iter().take(CONTROL_CAPACITY) {
                        if let Err(error) = self.command(command) {
                            log::warn!("Voice gateway command failed: {error}");
                        }
                    }
                    self.poll_media(Instant::now())
                }
                event = self.control_events.message() => match event {
                    Ok(Some(event)) => self.event(event),
                    Ok(None) => Err(Error::Rpc("voice gateway control stream ended".into())),
                    Err(error) => Err(Error::Rpc(error.to_string())),
                },
                Some(samples) = self.stats.recv() => {
                    for sample in samples {
                        if let Some(session)=self.sessions.get(&sample.session_id) {
                            session.audio.set_diagnostics(sample);
                        }
                    }
                    Ok(())
                }
                frame = self.media_frames.message() => match frame {
                    Ok(Some(frame)) => self.frame(frame),
                    Ok(None) => Err(Error::Rpc("voice gateway media stream ended".into())),
                    Err(error) => Err(Error::Rpc(error.to_string())),
                },
            };
            if let Err(error) = result {
                log::warn!("Shared voice gateway connection failed: {error}");
                break;
            }
        }
        let ids: Vec<_> = self.sessions.keys().cloned().collect();
        for id in ids {
            if let Err(error) = self.release(&id, crate::sip::status::SERVICE_UNAVAILABLE) {
                log::warn!("Voice gateway release failed: {error}");
            }
        }
        self.stats_task.abort();
        let (closed_control, _) = mpsc::channel(1);
        let (closed_media, _) = mpsc::channel(1);
        self.control = closed_control;
        self.media = closed_media;
        if let Some(embedded) = self.embedded.take()
            && let Err(error) = embedded.shutdown().await
        {
            log::warn!("Embedded voice gateway shutdown failed: {error}");
        }
        log::info!("Shared voice gateway stopped");
        requested
    }

    fn command(&mut self, command: Command) -> Result<(), Error> {
        match command {
            Command::Dial {
                id,
                called,
                caller,
                audio,
            } => {
                if self.sessions.len() >= MAX_SESSIONS {
                    return self.emit(
                        false,
                        Event::Ended {
                            id,
                            status: crate::sip::status::BUSY_HERE,
                        },
                    );
                }
                self.send(ControlEvent::StartOutboundCall(wire::StartOutboundCall {
                    session_id: id.clone(),
                    called_number: called,
                    caller_number: caller,
                    service_option: 0,
                    air_codec: air_codec(self.rate) as i32,
                    ..Default::default()
                }))?;
                audio
                    .dtmf
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                self.sessions.insert(
                    id,
                    Session {
                        audio,
                        group: false,
                        connected: false,
                        early_media: false,
                        answer_codec: None,
                        release_status: None,
                        deadline: None,
                        next_sequence: 0,
                        digit: None,
                    },
                );
            }
            Command::Ringing(id) => self.send(ControlEvent::InboundCallProgress(
                wire::InboundCallProgress { session_id: id },
            ))?,
            Command::Answer(id) => {
                if let Some(codec) = self
                    .sessions
                    .get(&id)
                    .and_then(|session| session.answer_codec.clone())
                {
                    self.send(ControlEvent::InboundCallAnswer(wire::InboundCallAnswer {
                        session_id: id,
                        codec,
                    }))?;
                }
            }
            Command::Release { id, status } => self.release(&id, status)?,
            Command::Digit { id, digit } => {
                self.end_digit(&id, Instant::now())?;
                if let Some(digit) = digit
                    && let Some(session) = self.sessions.get_mut(&id)
                {
                    let code = DTMF_DIGITS
                        .iter()
                        .position(|value| *value == digit)
                        .ok_or(Error::Digit(digit))? as u8;
                    session.digit = Some(HeldDigit {
                        code,
                        started: Instant::now(),
                        next: Instant::now(),
                        first: true,
                    });
                }
            }
        }
        Ok(())
    }

    fn event(&mut self, event: wire::GatewayToMscEvent) -> Result<(), Error> {
        match event.event {
            Some(GatewayEvent::InboundCall(call)) => {
                let destination = self
                    .config
                    .inbound_talkgroups
                    .get(&call.called_number)
                    .copied()
                    .map(Destination::Talkgroup)
                    .unwrap_or_else(|| Destination::SubscriberNumber(call.called_number));
                if self.sessions.len() >= MAX_SESSIONS {
                    return self.send(ControlEvent::InboundCallReject(wire::InboundCallReject {
                        session_id: call.session_id,
                        sip_status: u32::from(crate::sip::status::BUSY_HERE),
                    }));
                }
                let group = matches!(destination, Destination::Talkgroup(_));
                let audio = Audio::default();
                audio.dtmf.store(
                    call.telephone_event_payload_type.is_some(),
                    std::sync::atomic::Ordering::Relaxed,
                );
                self.emit(
                    group,
                    Event::Incoming {
                        id: call.session_id.clone(),
                        destination,
                        caller: if super::config::valid_number(&call.caller_number) {
                            call.caller_number
                        } else {
                            String::new()
                        },
                        audio: audio.clone(),
                    },
                )?;
                self.sessions.insert(
                    call.session_id,
                    Session {
                        audio,
                        group,
                        connected: false,
                        early_media: false,
                        answer_codec: call.offered_codecs.first().cloned(),
                        release_status: None,
                        deadline: None,
                        next_sequence: 0,
                        digit: None,
                    },
                );
            }
            Some(GatewayEvent::Ringing(call)) => {
                if let Some(session) = self.sessions.get_mut(&call.session_id) {
                    session.early_media |= !call.codec.is_empty();
                    self.emit(
                        false,
                        Event::Progress {
                            id: call.session_id,
                            ringing: call.sip_status == u32::from(crate::sip::status::RINGING),
                            early_media: !call.codec.is_empty(),
                        },
                    )?;
                }
            }
            Some(GatewayEvent::Answered(call)) => {
                if let Some(session) = self.sessions.get_mut(&call.session_id) {
                    if !session.connected {
                        while session.audio.uplink.pop().is_some() {}
                    }
                    session.connected = true;
                    session.audio.dtmf.store(
                        call.telephone_event_payload_type.is_some(),
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    session.deadline = None;
                    let group = session.group;
                    self.emit(
                        group,
                        Event::Connected {
                            id: call.session_id,
                        },
                    )?;
                }
            }
            Some(GatewayEvent::Failed(call)) => {
                self.finish(&call.session_id, call.sip_status as u16)?
            }
            Some(GatewayEvent::Released(call)) => {
                let status = self
                    .sessions
                    .get(&call.session_id)
                    .and_then(|session| session.release_status)
                    .unwrap_or(crate::sip::status::OK);
                self.finish(&call.session_id, status)?;
            }
            Some(GatewayEvent::InboundCancel(call)) => {
                self.finish(&call.session_id, crate::sip::status::REQUEST_TERMINATED)?
            }
            Some(GatewayEvent::RemoteHold(_) | GatewayEvent::MessageWaiting(_)) | None => {}
        }
        Ok(())
    }

    fn frame(&mut self, frame: wire::GatewayVoiceFrame) -> Result<(), Error> {
        let Some(session) = self.sessions.get(&frame.session_id) else {
            return Ok(());
        };
        if (!session.connected && !session.early_media) || session.release_status.is_some() {
            return Ok(());
        }
        if frame.air_codec != air_codec(self.rate) as i32
            || frame.samples as usize != self.rate.samples()
            || frame.rate_bps != self.rate.rate_bps()
            || frame.num_bits as usize != self.rate.bits()
            || frame.bits.len() != self.rate.bits()
        {
            return Err(Error::Rpc(
                "voice gateway returned invalid iDEN media".into(),
            ));
        }
        let frames = SpeechUnit::from_bits(self.rate, &frame.bits)
            .map_err(|error| Error::Rpc(error.to_string()))?;
        if session.audio.downlink.is_full() {
            session.audio.downlink.pop();
        }
        session
            .audio
            .downlink
            .push(frames)
            .map_err(|_| Error::QueueFull)
    }

    fn poll_media(&mut self, now: Instant) -> Result<(), Error> {
        let mut expired = Vec::new();
        let mut digits = Vec::new();
        for (id, session) in &mut self.sessions {
            if session.deadline.is_some_and(|deadline| now >= deadline) {
                expired.push(id.clone());
                continue;
            }
            if let Some(digit) = &mut session.digit
                && now >= digit.next
            {
                if now.duration_since(digit.started) >= DTMF_MAX_DURATION {
                    digits.push(id.clone());
                } else {
                    let event = dtmf_event(id, digit, now, false);
                    self.control
                        .try_send(wire::MscToGatewayEvent {
                            event_id: String::new(),
                            event: Some(ControlEvent::SendDtmf(event)),
                        })
                        .map_err(|_| Error::QueueFull)?;
                    digit.first = false;
                    digit.next = now + DTMF_PERIOD;
                }
            }
            if !session.connected || session.release_status.is_some() {
                continue;
            }
            while let Some(frames) = session.audio.uplink.pop() {
                if frames.codec() != self.rate {
                    return Err(Error::Rpc(
                        "iDEN uplink voice rate does not match the session".into(),
                    ));
                }
                let bits = frames.bits();
                let frame = wire::AirVoiceFrame {
                    session_id: id.clone(),
                    bits,
                    num_bits: self.rate.bits() as u32,
                    rate_bps: self.rate.rate_bps(),
                    sequence: session.next_sequence,
                    service_option: 0,
                    air_codec: air_codec(self.rate) as i32,
                    samples: self.rate.samples() as u32,
                };
                session.next_sequence += 1;
                match self.media.try_send(frame) {
                    Ok(()) => {}
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        log::debug!("Voice gateway media queue full, dropping stale uplink speech")
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => return Err(Error::QueueFull),
                }
            }
        }
        for id in digits {
            self.end_digit(&id, now)?;
        }
        for id in expired {
            if let Some(status) = self
                .sessions
                .get(&id)
                .and_then(|session| session.release_status)
            {
                self.finish(&id, status)?;
            } else {
                self.release(&id, crate::sip::status::REQUEST_TIMEOUT)?;
            }
        }
        Ok(())
    }

    fn end_digit(&mut self, id: &str, now: Instant) -> Result<(), Error> {
        if let Some(digit) = self
            .sessions
            .get_mut(id)
            .and_then(|session| session.digit.take())
        {
            let mut event = dtmf_event(id, &digit, now, true);
            event.start_of_event = false;
            for _ in 0..DTMF_END_REPETITIONS {
                self.send(ControlEvent::SendDtmf(event.clone()))?;
            }
        }
        Ok(())
    }
}

fn dtmf_event(id: &str, digit: &HeldDigit, now: Instant, end: bool) -> wire::SendDtmf {
    wire::SendDtmf {
        session_id: id.to_owned(),
        event_code: u32::from(digit.code),
        volume: DTMF_VOLUME_ATTENUATION_DB,
        duration_samples: (now.duration_since(digit.started).as_micros()
            * u128::from(dimrs_vocoder::SAMPLE_RATE)
            / Duration::from_secs(1).as_micros())
        .clamp(1, u16::MAX as u128) as u32,
        end,
        start_of_event: digit.first,
    }
}

fn gateway_config(config: &SipConfig) -> Result<cdma_voice_gw::config::VoiceGatewayConfig, Error> {
    if let Some(gateway) = &config.gateway {
        cdma_voice_gw::config::VoiceGatewayConfig::validate(gateway)
            .map_err(|detail| Error::Rpc(format!("voice gateway config: {detail}")))?;
        if gateway.calls.max_concurrent_calls > MAX_SESSIONS {
            return Err(Error::Config(
                "sip.gateway.calls.max_concurrent_calls must be at most 8",
            ));
        }
        return Ok(gateway.clone());
    }
    let mut gateway = cdma_voice_gw::config::VoiceGatewayConfig::default();
    gateway.sip.listen_addr = config.listen_addr.to_string();
    gateway.sip.transport = config.transport.clone();
    gateway.sip.request_uri_template = config.request_uri_template.clone();
    gateway.sip.from_domain = config.from_domain.clone();
    gateway.sip.caller_id_override = config.caller_id_override.clone();
    gateway.sip.user_agent = "iDEN".into();
    gateway.logging.sip_trace = config.logging.sip_trace;
    gateway.logging.sip_sdp = config.logging.sip_sdp;
    gateway.nat = config.nat.clone();
    gateway.rtp.listen_addr = config.rtp_listen_addr.to_string();
    gateway.rtp.advertise_addr = config.rtp_advertise_addr.map(|address| address.to_string());
    gateway.rtp.port_range = config.rtp_port_range;
    gateway.calls.max_concurrent_calls =
        ((config.rtp_port_range[1] - config.rtp_port_range[0]) as usize / 2 + 1).min(MAX_SESSIONS);
    gateway.calls.setup_timeout_ms = SETUP_TIMEOUT.as_millis() as u64;
    gateway.calls.ringing_timeout_ms = SETUP_TIMEOUT.as_millis() as u64;
    if let Some(auth) = &config.auth {
        gateway.sip.auth.username = auth.username.clone();
        gateway.sip.auth.password = Some(auth.password.clone());
    }
    if let Some(registration) = &config.registration {
        gateway.sip.registration.enabled = true;
        gateway.sip.registration.registrar_uri = registration.registrar_uri.clone();
        gateway.sip.registration.to_uri = Some(registration.from_uri.clone());
        gateway.sip.registration.from_uri = Some(registration.from_uri.clone());
        gateway.sip.registration.contact_user = Some(registration.contact_user.clone());
        gateway.sip.registration.expires_secs = registration.expires_secs;
        gateway.sip.registration.allow_unauthenticated = config.auth.is_none();
        gateway.sip.keepalive_interval_secs = 30;
    }
    cdma_voice_gw::config::VoiceGatewayConfig::validate(&gateway)
        .map_err(|detail| Error::Rpc(format!("voice gateway config: {detail}")))?;
    Ok(gateway)
}

fn diagnostics(
    stats: wire::MediaStats,
    sampled_unix_ms: i64,
) -> crate::operations::proto::MediaDiagnostics {
    crate::operations::proto::MediaDiagnostics {
        session_id: stats.session_id,
        sampled_unix_ms,
        local_address: stats.local_address,
        remote_address: stats.remote_address,
        codec: stats.codec,
        duration_ms: stats.duration_ms,
        idle_ms: stats.idle_ms,
        rtp_tx_packets: stats.rtp_tx_packets,
        rtp_rx_packets: stats.rtp_rx_packets,
        rtp_rx_dropped_packets: stats.rtp_rx_dropped_packets,
        rtp_late_or_duplicate_packets: stats.rtp_late_or_duplicate_packets,
        rtp_missing_packets: stats.rtp_missing_packets,
        gateway_voice_frames: stats.gateway_voice_frames,
        gateway_silence_frames: stats.gateway_silence_frames,
        decode_failures: stats.decode_failures,
        erasure_frames: stats.erasure_frames,
        rtp_tx_silence_packets: stats.rtp_tx_silence_packets,
        run_id: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_nat_configuration_is_validated_and_forwarded_to_the_shared_gateway() {
        let config: SipConfig = serde_yaml::from_str("nat:\n  mode: stun_latch\n  stun_server: stun.example.net:3478\n  stun_timeout_ms: 1500\n  rtp_latch_packets: 6\n  rtp_latch_interval_ms: 25\n").unwrap();
        let gateway = gateway_config(&config).unwrap();
        assert_eq!(
            gateway.nat.mode().unwrap(),
            cdma_voice_gw::config::NatMode::StunLatch
        );
        assert_eq!(
            gateway.nat.stun_server.as_deref(),
            Some("stun.example.net:3478")
        );
        assert_eq!(gateway.nat.stun_timeout_ms, 1500);
        assert_eq!(gateway.nat.rtp_latch_packets, 6);
        assert_eq!(gateway.nat.rtp_latch_interval_ms, 25);
        let mut invalid = config;
        invalid.nat.stun_server = None;
        assert!(gateway_config(&invalid).is_err());
    }
}
