use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_queue::ArrayQueue;
use interconnect_ptt::media::{Packet, sequence_is_newer};
use interconnect_ptt::proto::{self, Action, AudioCodec, ControlEvent, ControlRequest, EventKind};
use tokio::net::UdpSocket;
use tokio::sync::{Notify, mpsc};
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Status};
use uuid::Uuid;

use super::leases::Leases;
use super::{Command, ReceivedEvent, ReceivedSpeech, SavedSettings, codec_id};
use crate::operations::proto::{HubConnectionState, HubTalkgroup, HubTalkgroups};
use crate::voice::{Decoder, Encoder, SpeechUnit, VoiceCodec};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const RECONNECT_DELAY: Duration = Duration::from_secs(2);
const RECONNECT_MAX: Duration = Duration::from_secs(60);
const CATALOG_INTERVAL: Duration = Duration::from_secs(5);
const MAX_AUDIO_AGE: Duration = Duration::from_millis(180);
const FIRST_SPEECH_SYMBOL: usize = 2;
const PCM_SCALE: f32 = 32768.0;

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Transport(#[from] tonic::transport::Error),
    #[error(transparent)]
    Control(#[from] tonic::Status),
    #[error("{0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Media(#[from] interconnect_ptt::media::MediaError),
}

struct Floor {
    grant: Uuid,
    owner: Uuid,
    codec: AudioCodec,
    sequences: BTreeMap<i32, u16>,
}
struct Outgoing {
    grant: Uuid,
    sequence: u16,
    pcm_sequence: u16,
    timestamp: u32,
    decoder: Decoder,
}
struct Incoming {
    grant: Uuid,
    encoder: Encoder,
    pcm: VecDeque<f32>,
}

struct LeaseSession {
    leases: Arc<Mutex<Leases>>,
    generation: u64,
}

impl LeaseSession {
    fn current(&self) -> bool {
        self.leases
            .lock()
            .is_ok_and(|leases| leases.generation() == self.generation)
    }
}

type SharedStatus = Arc<Mutex<HubTalkgroups>>;
fn status(snapshot: &SharedStatus, state: HubConnectionState, detail: &str) {
    if let Ok(mut snapshot) = snapshot.lock() {
        snapshot.state = state as i32;
        snapshot.detail = detail.into();
        if state != HubConnectionState::Connected {
            snapshot.media_ready = false;
            for group in &mut snapshot.groups {
                group.joined = false;
                group.speaker.clear();
                group.talker_id = 0;
            }
        }
    }
}
fn catalog(snapshot: &SharedStatus, groups: Vec<proto::Group>) {
    if let Ok(mut snapshot) = snapshot.lock() {
        snapshot.groups = groups
            .into_iter()
            .map(|group| {
                let previous = snapshot.groups.iter().find(|g| g.id == group.id);
                HubTalkgroup {
                    id: group.id,
                    name: group.name,
                    description: group.description,
                    is_public: group.visibility == proto::Visibility::Public as i32,
                    can_listen: group.can_listen,
                    can_transmit: group.can_transmit,
                    joined: previous.is_some_and(|g| g.joined),
                    speaker: previous.map(|g| g.speaker.clone()).unwrap_or_default(),
                    talker_id: previous.map_or(0, |g| g.talker_id),
                }
            })
            .collect();
    }
}
fn authorized<T>(body: T, credential: &str) -> Result<Request<T>, Status> {
    let mut request = Request::new(body);
    request.metadata_mut().insert(
        "authorization",
        format!("Bearer {credential}")
            .parse()
            .map_err(|_| Status::invalid_argument("Invalid site PTT credential"))?,
    );
    Ok(request)
}

pub(super) async fn run(
    settings: Arc<Mutex<SavedSettings>>,
    leases: Arc<Mutex<Leases>>,
    snapshot: SharedStatus,
    events: Arc<ArrayQueue<ReceivedEvent>>,
    audio: Arc<ArrayQueue<ReceivedSpeech>>,
    mut commands: mpsc::Receiver<Command>,
    codec: VoiceCodec,
) {
    let mut reconnect = RECONNECT_DELAY;
    loop {
        if commands.is_closed() {
            return;
        }
        let (config, generation) = match settings.lock() {
            Ok(settings) => {
                let generation = match leases.lock() {
                    Ok(mut leases) => {
                        leases.reset();
                        leases.generation()
                    }
                    Err(_) => return,
                };
                (settings.clone(), generation)
            }
            Err(_) => {
                status(
                    &snapshot,
                    HubConnectionState::Disconnected,
                    "Hub settings unavailable",
                );
                return;
            }
        };
        if !config.enabled {
            status(
                &snapshot,
                HubConnectionState::Disabled,
                "Hub connection disabled",
            );
            if commands.recv().await.is_none() {
                return;
            }
            continue;
        }
        status(
            &snapshot,
            HubConnectionState::Connecting,
            "Connecting to the hub…",
        );
        let lease = LeaseSession {
            leases: leases.clone(),
            generation,
        };
        let started = tokio::time::Instant::now();
        let result = session(
            &config,
            &snapshot,
            &events,
            &audio,
            &mut commands,
            codec,
            &lease,
        )
        .await;
        if let Ok(mut leases) = leases.lock() {
            leases.clear(generation);
        }
        while audio.pop().is_some() {}
        if !lease.current() {
            continue;
        }
        match result {
            Ok(true) => continue,
            Ok(false) => return,
            Err(error) => {
                if started.elapsed() >= RECONNECT_MAX {
                    reconnect = RECONNECT_DELAY;
                }
                log::warn!(
                    "Hub PTT disconnected: {error}. Retrying in {} s",
                    reconnect.as_secs()
                );
                status(
                    &snapshot,
                    HubConnectionState::Disconnected,
                    &error.to_string(),
                );
                for mapping in &config.mappings {
                    let _discarded = events.force_push(ReceivedEvent {
                        generation,
                        event: ControlEvent {
                            kind: EventKind::Left as i32,
                            group_id: mapping.hub_group_id.clone(),
                            detail: "Hub disconnected".into(),
                            ..Default::default()
                        },
                    });
                }
                let delay = tokio::time::sleep(reconnect);
                reconnect = (reconnect * 2).min(RECONNECT_MAX);
                tokio::pin!(delay);
                loop {
                    tokio::select! {_=&mut delay=>break,command=commands.recv()=>match command {Some(Command::Reload)=>{reconnect=RECONNECT_DELAY;break},None=>return,_=>{}}}
                }
            }
        }
    }
}

async fn session(
    config: &SavedSettings,
    snapshot: &SharedStatus,
    events: &Arc<ArrayQueue<ReceivedEvent>>,
    audio: &Arc<ArrayQueue<ReceivedSpeech>>,
    commands: &mut mpsc::Receiver<Command>,
    local_codec: VoiceCodec,
    lease: &LeaseSession,
) -> Result<bool, Error> {
    let endpoint = tonic::transport::Endpoint::from_shared(config.endpoint.clone())?
        .connect_timeout(CONNECT_TIMEOUT);
    let channel = endpoint.connect().await?;
    let mut client = proto::ptt_client::PttClient::new(channel);
    let groups = tokio::time::timeout(
        CONNECT_TIMEOUT,
        client.list_groups(authorized(proto::Empty {}, &config.credential)?),
    )
    .await
    .map_err(|_| Error::Invalid("Hub talkgroup lookup timed out"))??
    .into_inner()
    .groups;
    if !lease.current() {
        return Ok(true);
    }
    catalog(snapshot, groups);
    let (tx, rx) = mpsc::channel(interconnect_ptt::CONTROL_QUEUE_CAPACITY);
    let response = tokio::time::timeout(
        CONNECT_TIMEOUT,
        client.session(authorized(ReceiverStream::new(rx), &config.credential)?),
    )
    .await
    .map_err(|_| Error::Invalid("Hub PTT session timed out"))??;
    let mut stream = response.into_inner();
    let welcome = tokio::time::timeout(CONNECT_TIMEOUT, stream.message())
        .await
        .map_err(|_| Error::Invalid("Hub PTT welcome timed out"))??
        .ok_or(Error::Invalid("Hub closed the PTT session"))?;
    if welcome.kind != EventKind::Welcome as i32 || welcome.media_key.is_empty() {
        return Err(Error::Invalid("Invalid hub PTT welcome"));
    }
    let connection = Uuid::parse_str(&welcome.connection_id)
        .map_err(|_| Error::Invalid("Invalid hub PTT connection ID"))?;
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    socket.connect(&welcome.media_address).await?;
    let key = welcome.media_key;
    let refresh = Notify::new();
    let refresh_catalog = async {
        let mut timer = tokio::time::interval(CATALOG_INTERVAL);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {_=timer.tick()=>{},_=refresh.notified()=>{}}
            let result = async {
                let response = tokio::time::timeout(
                    CONNECT_TIMEOUT,
                    client.list_groups(authorized(proto::Empty {}, &config.credential)?),
                )
                .await
                .map_err(|_| Error::Invalid("Hub catalog timed out"))??;
                Ok::<_, Error>(response.into_inner().groups)
            }
            .await;
            match result {
                Ok(groups) if lease.current() => catalog(snapshot, groups),
                Ok(_) => break Ok(()),
                Err(error) => break Err::<(), Error>(error),
            }
        }
    };
    for mapping in &config.mappings {
        tx.send(ControlRequest {
            action: Action::Join as i32,
            prepare_receiver: true,
            group_id: mapping.hub_group_id.clone(),
            request_id: format!("join-{}", mapping.local_group_id),
            ..Default::default()
        })
        .await
        .map_err(|_| Error::Invalid("Hub control queue closed"))?;
    }
    let exchange = async {
        let mut timer = tokio::time::interval(Duration::from_millis(u64::from(
            interconnect_ptt::HEARTBEAT_INTERVAL_MS,
        )));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let started = Instant::now();
        let mut last_control = Instant::now();
        let mut last_media = None;
        let mut latch_sequence = 0u16;
        let mut floors: BTreeMap<String, Floor> = BTreeMap::new();
        let mut pending: BTreeMap<String, Instant> = BTreeMap::new();
        let mut outgoing: BTreeMap<u32, Outgoing> = BTreeMap::new();
        let mut incoming: BTreeMap<u32, Incoming> = BTreeMap::new();
        let mut bytes = [0; interconnect_ptt::media::MAX_PACKET_BYTES + 1];
        loop {
            if !lease.current() {
                return Ok(true);
            }
            tokio::select! {
                _=timer.tick()=>{
                    if last_control.elapsed()>Duration::from_millis(u64::from(interconnect_ptt::FLOOR_LEASE_MS)) {return Err(Error::Invalid("Hub PTT control heartbeat expired"));}
                    if last_media.is_some_and(|last:Instant|last.elapsed()>CONNECT_TIMEOUT) {return Err(Error::Invalid("Hub PTT media heartbeat expired"));}
                    pending.retain(|_,sent| sent.elapsed() < CONNECT_TIMEOUT);
                    let request_id = Uuid::new_v4().to_string();
                    pending.insert(request_id.clone(), Instant::now());
                    tx.try_send(ControlRequest{action:Action::Keepalive as i32,request_id,..Default::default()}).map_err(|_|Error::Invalid("Hub control queue full"))?;
                    let latch=Packet{connection:*connection.as_bytes(),grant:[0;16],sequence:latch_sequence,timestamp:0,codec:AudioCodec::PcmS16le,payload:&[0,0]}.encode(&key)?;
                    latch_sequence=latch_sequence.wrapping_add(1);socket.send(&latch).await?;
                    if last_media.is_none()&&started.elapsed()>CONNECT_TIMEOUT {return Err(Error::Invalid("Hub PTT media unavailable"));}
                },
                event=stream.message()=>{
                    if !lease.current() { return Ok(true); }
                    let event=event?.ok_or(Error::Invalid("Hub closed the PTT session"))?;last_control=Instant::now();
                    let kind=EventKind::try_from(event.kind).unwrap_or(EventKind::Unspecified);
                    if kind == EventKind::FloorGranted && !lease.leases.lock().is_ok_and(|leases|leases.radio_active()) {
                        pending.remove(&event.request_id);
                        tx.try_send(ControlRequest {action:Action::ReleaseFloor as i32,group_id:event.group_id,grant_id:event.grant_id,..Default::default()}).map_err(|_|Error::Invalid("Hub control queue full"))?;
                        continue;
                    }
                    if matches!(kind,EventKind::FloorPreparing|EventKind::FloorTaken)
                        && event.connection_id != connection.to_string()
                        && !lease.leases.lock().is_ok_and(|leases|leases.radio_active()) {
                        if kind == EventKind::FloorPreparing {
                            tx.try_send(ControlRequest {action:Action::ReceiverUnavailable as i32,group_id:event.group_id,grant_id:event.grant_id,..Default::default()}).map_err(|_|Error::Invalid("Hub control queue full"))?;
                        }
                        continue;
                    }
                    if let Ok(mut snapshot)=snapshot.lock()
                        && let Some(group)=snapshot.groups.iter_mut().find(|group|group.id==event.group_id) {
                            match kind {EventKind::Joined=>group.joined=true,EventKind::Left=>{group.joined=false;group.speaker.clear();group.talker_id=0;},
                                EventKind::FloorTaken=>{group.speaker=event.speaker.clone();group.talker_id=event.talker_id;},EventKind::FloorReleased=>{group.speaker.clear();group.talker_id=0;},_=>{}}
                    }
                    match kind {
                        EventKind::FloorPreparing|EventKind::FloorTaken|EventKind::FloorGranted=>{
                            if kind == EventKind::FloorGranted {
                                let Some(sent) = pending.remove(&event.request_id) else { continue; };
                                if let Ok(mut leases) = lease.leases.lock() { leases.grant(lease.generation, event.grant_id.clone(), sent); }
                            }
                            let grant=Uuid::parse_str(&event.grant_id).map_err(|_|Error::Invalid("Invalid hub floor grant"))?;
                            let owner=Uuid::parse_str(&event.connection_id).map_err(|_|Error::Invalid("Invalid hub floor owner"))?;
                            if floors.get(&event.group_id).is_none_or(|floor|floor.grant!=grant) {
                                floors.insert(event.group_id.clone(),Floor{grant,owner,codec:AudioCodec::try_from(event.audio_codec).map_err(|_|Error::Invalid("Invalid hub speech codec"))?,sequences:BTreeMap::new()});
                            }
                        }
                        EventKind::FloorReleased|EventKind::Left=>{
                            if let Some(floor) = floors.remove(&event.group_id)
                                && let Ok(mut leases) = lease.leases.lock() { leases.remove(lease.generation, &floor.grant.to_string()); }
                        }
                        EventKind::Joined=>{refresh.notify_one();}
                        EventKind::Keepalive=>{
                            if let Some(sent) = pending.remove(&event.request_id)
                                && let Ok(mut leases) = lease.leases.lock() { leases.renew(lease.generation, sent); }
                            continue;
                        },
                        EventKind::Denied=>{pending.remove(&event.request_id);},
                        _=>{}
                    }
                    if matches!(kind,EventKind::FloorPreparing|EventKind::FloorTaken)&&event.connection_id==connection.to_string() {continue;}
                    if !lease.leases.lock().is_ok_and(|leases|leases.radio_active()) {continue;}
                    if events.force_push(ReceivedEvent {generation:lease.generation,event}).is_some() {log::warn!("Hub PTT event queue full, oldest event dropped");}
                },
                received=socket.recv(&mut bytes)=>{
                    if !lease.current() { return Ok(true); }
                    let length=received?;let Ok(packet)=Packet::decode(&bytes[..length],&key) else {continue};
                    if packet.connection!=*connection.as_bytes() {continue;}
                    if packet.grant==[0;16] {last_media=Some(Instant::now());status(snapshot,HubConnectionState::Connected,"Hub PTT connected");if let Ok(mut snapshot)=snapshot.lock(){snapshot.media_ready=true;}continue;}
                    if !lease.leases.lock().is_ok_and(|leases|leases.radio_active()) {continue;}
                    let Some((group,floor))=floors.iter_mut().find(|(_,floor)|floor.grant.as_bytes()==&packet.grant && floor.owner!=connection) else {continue};
                    if floor.sequences.get(&(packet.codec as i32)).is_some_and(|previous|!sequence_is_newer(packet.sequence,*previous)) {continue;}
                    floor.sequences.insert(packet.codec as i32,packet.sequence);
                    let Some(mapping)=config.mappings.iter().find(|m|m.hub_group_id==*group) else {continue};
                    if floor.codec==codec_id(local_codec) {
                        if packet.codec!=floor.codec {continue;}
                        let Ok(unit)=SpeechUnit::from_packed(local_codec,packet.payload) else {continue};
                        let _discarded=audio.force_push(ReceivedSpeech{generation:lease.generation,local_group:mapping.local_group_id,grant:floor.grant.to_string(),ntu:unit.ntu(),created:Instant::now()});
                    } else if packet.codec==AudioCodec::PcmS16le {
                        let state=incoming.entry(mapping.local_group_id).or_insert_with(||Incoming{grant:floor.grant,encoder:Encoder::new(local_codec),pcm:VecDeque::new()});
                        if state.grant!=floor.grant {*state=Incoming{grant:floor.grant,encoder:Encoder::new(local_codec),pcm:VecDeque::new()};}
                        state.pcm.extend(packet.payload.as_chunks::<{ size_of::<i16>() }>().0.iter().map(|bytes|f32::from(i16::from_le_bytes([bytes[0],bytes[1]]))/PCM_SCALE));
                        while state.pcm.len()>=local_codec.samples() {
                            let pcm=state.pcm.drain(..local_codec.samples()).collect::<Vec<_>>();
                            if let Ok(unit)=state.encoder.encode(&pcm) {let _discarded=audio.force_push(ReceivedSpeech{generation:lease.generation,local_group:mapping.local_group_id,grant:floor.grant.to_string(),ntu:unit.ntu(),created:Instant::now()});}
                        }
                    }
                },
                command=commands.recv()=>match command {
                    None=>return Ok(false),
                    Some(Command::Reload)=>{if !lease.current() {return Ok(true);}},
                    Some(Command::Control{generation, request})=>{
                        if generation != lease.generation { continue; }
                        if request.action == Action::RequestFloor as i32 {
                            if pending.len() >= interconnect_ptt::CONTROL_QUEUE_CAPACITY { return Err(Error::Invalid("Too many pending hub requests")); }
                            pending.insert(request.request_id.clone(),Instant::now());
                        }
                        tx.try_send(request).map_err(|_|Error::Invalid("Hub control queue full"))?;
                    }
                    Some(Command::Speech{generation,local_group,codec,ntu,created})=>{
                        if generation != lease.generation || created.elapsed()>MAX_AUDIO_AGE {continue;}
                        let Some(mapping)=config.mappings.iter().find(|m|m.local_group_id==local_group) else {continue};
                        let Some(floor)=floors.get(&mapping.hub_group_id).filter(|floor|floor.owner==connection) else {continue};
                        if !lease.leases.lock().is_ok_and(|leases|leases.valid(&floor.grant.to_string(),Instant::now())) {continue;}
                        let symbols=std::array::from_fn(|index|f32::from(ntu[FIRST_SPEECH_SYMBOL+index]));
                        let Ok(unit)=SpeechUnit::decode(codec,&symbols,&[1.0;dimrs_coding::speech::UNIT_REAL_SYMBOLS]) else {continue};
                        let state=outgoing.entry(local_group).or_insert_with(||Outgoing{grant:floor.grant,sequence:0,pcm_sequence:0,timestamp:0,decoder:Decoder::default()});
                        if state.grant!=floor.grant {*state=Outgoing{grant:floor.grant,sequence:0,pcm_sequence:0,timestamp:0,decoder:Decoder::default()};}
                        let native=unit.packed();
                        let pcm=state.decoder.decode(&unit).into_iter().flat_map(|value|((value.clamp(-1.0,1.0)*f32::from(i16::MAX)).round() as i16).to_le_bytes()).collect::<Vec<_>>();
                        let native_packet = Packet {connection:*connection.as_bytes(),grant:*floor.grant.as_bytes(),sequence:state.sequence,timestamp:state.timestamp,codec:codec_id(codec),payload:&native}.encode(&key)?;
                        socket.send(&native_packet).await?;
                        for (index,payload) in pcm.chunks(interconnect_ptt::MAX_MEDIA_PAYLOAD_BYTES).enumerate() {
                            let timestamp = state.timestamp.wrapping_add((index * interconnect_ptt::PCM_CHUNK_SAMPLES) as u32);
                            let packet = Packet {connection:*connection.as_bytes(),grant:*floor.grant.as_bytes(),sequence:state.pcm_sequence,timestamp,codec:AudioCodec::PcmS16le,payload}.encode(&key)?;
                            socket.send(&packet).await?;
                            state.pcm_sequence=state.pcm_sequence.wrapping_add(1);
                        }
                        state.sequence=state.sequence.wrapping_add(1);state.timestamp=state.timestamp.wrapping_add(codec.samples() as u32);
                    }
                }
            }
        }
    };
    tokio::select! {result=exchange=>result,result=refresh_catalog=>{result?;Err(Error::Invalid("Hub catalog stopped"))}}
}
