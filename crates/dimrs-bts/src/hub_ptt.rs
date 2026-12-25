mod leases;
mod transport;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use crossbeam_queue::ArrayQueue;
use interconnect_ptt::proto::{Action, AudioCodec, ControlEvent, ControlRequest};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::operations::{StoreError, proto, store::Store};
use crate::voice::VoiceCodec;

const COMMAND_CAPACITY: usize = 128;
const SETTINGS_KEY: &str = "hub_ptt";
const AUDIO_CAPACITY: usize = 8;
const MAX_CREDENTIAL_BYTES: usize = 512;
const MAX_ENDPOINT_BYTES: usize = 2048;
const MAX_GROUP_ID: u32 = 0xFF_FFFF;

#[derive(Clone, Default, Serialize, Deserialize)]
struct SavedSettings {
    enabled: bool,
    endpoint: String,
    credential: String,
    mappings: Vec<SavedMapping>,
}
#[derive(Clone, Serialize, Deserialize)]
struct SavedMapping {
    local_group_id: u32,
    hub_group_id: String,
}

// Speech stays inline so the radio thread never allocates to enqueue a unit.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Command {
    Reload,
    Control {
        generation: u64,
        request: ControlRequest,
    },
    Speech {
        generation: u64,
        local_group: u32,
        codec: VoiceCodec,
        ntu: [i8; dimrs_coding::maps::NTU_RS],
        created: Instant,
    },
}

pub(crate) struct ReceivedSpeech {
    generation: u64,
    pub local_group: u32,
    pub grant: String,
    pub ntu: [i8; dimrs_coding::maps::NTU_RS],
    pub created: Instant,
}

struct ReceivedEvent {
    generation: u64,
    event: ControlEvent,
}

#[derive(Clone)]
pub(crate) struct HubPtt {
    settings: Arc<Mutex<SavedSettings>>,
    leases: Arc<Mutex<leases::Leases>>,
    snapshot: Arc<Mutex<proto::HubTalkgroups>>,
    store: Arc<Mutex<Store>>,
    commands: mpsc::Sender<Command>,
    events: Arc<ArrayQueue<ReceivedEvent>>,
    audio: Arc<ArrayQueue<ReceivedSpeech>>,
}

#[cfg(test)]
pub(crate) fn memory_store() -> Arc<Mutex<Store>> {
    Arc::new(Mutex::new(
        Store::open(std::path::Path::new(":memory:")).unwrap(),
    ))
}

impl HubPtt {
    pub fn start(store: Arc<Mutex<Store>>, codec: VoiceCodec) -> Result<Self, StoreError> {
        let saved = store
            .lock()
            .map_err(|_| StoreError::Invalid("storage lock poisoned"))?
            .setting(SETTINGS_KEY)?;
        let settings = match saved {
            Some(json) => serde_json::from_str(&json)
                .map_err(|_| StoreError::Invalid("Invalid saved hub PTT settings"))?,
            None => SavedSettings::default(),
        };
        let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
        let link = Self {
            settings: Arc::new(Mutex::new(settings)),
            leases: Arc::new(Mutex::new(Default::default())),
            snapshot: Arc::new(Mutex::new(Default::default())),
            store,
            commands,
            events: Arc::new(ArrayQueue::new(COMMAND_CAPACITY)),
            audio: Arc::new(ArrayQueue::new(AUDIO_CAPACITY)),
        };
        link.update_snapshot_settings()?;
        let settings = link.settings.clone();
        let leases = link.leases.clone();
        let snapshot = link.snapshot.clone();
        let events = link.events.clone();
        let audio = link.audio.clone();
        std::thread::Builder::new()
            .name("iden-hub-ptt".into())
            .spawn(move || {
                match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(transport::run(
                        settings, leases, snapshot, events, audio, receiver, codec,
                    )),
                    Err(error) => log::error!("Hub PTT runtime failed: {error}"),
                }
            })?;
        Ok(link)
    }

    fn update_snapshot_settings(&self) -> Result<(), StoreError> {
        let settings = self
            .settings
            .lock()
            .map_err(|_| StoreError::Invalid("Hub PTT settings lock poisoned"))?;
        let mut snapshot = self
            .snapshot
            .lock()
            .map_err(|_| StoreError::Invalid("Hub PTT status lock poisoned"))?;
        snapshot.endpoint = settings.endpoint.clone();
        snapshot.credential_set = !settings.credential.is_empty();
        snapshot.mappings = settings
            .mappings
            .iter()
            .map(|m| proto::HubMapping {
                local_group_id: m.local_group_id,
                hub_group_id: m.hub_group_id.clone(),
                enabled: true,
            })
            .collect();
        snapshot.media_ready = false;
        if settings.enabled {
            snapshot.state = proto::HubConnectionState::Connecting as i32;
            snapshot.detail = "Applying hub connection settings".into();
            snapshot.groups.clear();
        } else {
            snapshot.state = proto::HubConnectionState::Disabled as i32;
            snapshot.detail = "Hub connection disabled".into();
            snapshot.groups.clear();
        }
        Ok(())
    }

    pub fn snapshot(&self) -> proto::HubTalkgroups {
        self.snapshot
            .lock()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_else(|_| proto::HubTalkgroups {
                detail: "Hub PTT status unavailable".into(),
                ..Default::default()
            })
    }

    fn persist(&self, settings: &SavedSettings) -> Result<(), StoreError> {
        let json = serde_json::to_string(settings)
            .map_err(|_| StoreError::Invalid("Cannot serialize hub PTT settings"))?;
        self.store
            .lock()
            .map_err(|_| StoreError::Invalid("storage lock poisoned"))?
            .set_setting(SETTINGS_KEY, &json)
    }

    pub fn configure(
        &self,
        request: proto::HubConnectionRequest,
    ) -> Result<proto::HubTalkgroups, StoreError> {
        if request.endpoint.len() > MAX_ENDPOINT_BYTES
            || request.credential.len() > MAX_CREDENTIAL_BYTES
        {
            return Err(StoreError::Invalid("Hub connection setting is too long"));
        }
        if request.enabled {
            let endpoint = tonic::transport::Endpoint::from_shared(request.endpoint.clone())
                .map_err(|_| StoreError::Invalid("Use an HTTP or HTTPS hub control endpoint"))?;
            if !matches!(endpoint.uri().scheme_str(), Some("http" | "https"))
                || endpoint
                    .uri()
                    .authority()
                    .is_none_or(|a| a.as_str().contains('@'))
                || endpoint
                    .uri()
                    .path_and_query()
                    .is_some_and(|p| p.as_str() != "/")
            {
                return Err(StoreError::Invalid(
                    "Hub endpoint must not contain credentials, a path, or a query",
                ));
            }
        }
        let reload = self
            .commands
            .try_reserve()
            .map_err(|_| StoreError::Invalid("Hub PTT worker is busy"))?;
        {
            let mut current = self
                .settings
                .lock()
                .map_err(|_| StoreError::Invalid("Hub settings lock poisoned"))?;
            let mut updated = current.clone();
            updated.enabled = request.enabled;
            updated.endpoint = request.endpoint.trim().to_owned();
            if !request.credential.is_empty() {
                updated.credential = request.credential.trim().to_owned();
            }
            if updated.enabled && updated.credential.is_empty() {
                return Err(StoreError::Invalid("Enter the site's hub PTT credential"));
            }
            self.persist(&updated)?;
            self.leases
                .lock()
                .map_err(|_| StoreError::Invalid("Hub PTT lease lock poisoned"))?
                .reset();
            *current = updated;
        }
        self.update_snapshot_settings()?;
        reload.send(Command::Reload);
        Ok(self.snapshot())
    }

    pub fn set_mapping(
        &self,
        mapping: proto::HubMapping,
    ) -> Result<proto::HubTalkgroups, StoreError> {
        if !(1..=MAX_GROUP_ID).contains(&mapping.local_group_id) {
            return Err(StoreError::Invalid(
                "Local talkgroup must be a nonzero 24-bit ID",
            ));
        }
        let hub_group_id = if mapping.enabled {
            Uuid::parse_str(&mapping.hub_group_id)
                .map_err(|_| StoreError::Invalid("Select a valid hub talkgroup"))?
                .to_string()
        } else {
            mapping.hub_group_id
        };
        let reload = self
            .commands
            .try_reserve()
            .map_err(|_| StoreError::Invalid("Hub PTT worker is busy"))?;
        {
            let mut current = self
                .settings
                .lock()
                .map_err(|_| StoreError::Invalid("Hub settings lock poisoned"))?;
            let mut updated = current.clone();
            updated
                .mappings
                .retain(|m| m.local_group_id != mapping.local_group_id);
            if mapping.enabled {
                if updated
                    .mappings
                    .iter()
                    .any(|m| m.hub_group_id == hub_group_id)
                {
                    return Err(StoreError::Invalid(
                        "This hub talkgroup is already mapped on this site",
                    ));
                }
                if updated.mappings.len() >= interconnect_ptt::MAX_SUBSCRIPTIONS {
                    return Err(StoreError::Invalid("Too many hub talkgroup mappings"));
                }
                updated.mappings.push(SavedMapping {
                    local_group_id: mapping.local_group_id,
                    hub_group_id,
                });
            }
            self.persist(&updated)?;
            self.leases
                .lock()
                .map_err(|_| StoreError::Invalid("Hub PTT lease lock poisoned"))?
                .reset();
            *current = updated;
        }
        self.update_snapshot_settings()?;
        reload.send(Command::Reload);
        Ok(self.snapshot())
    }

    pub fn mapped_group(&self, local_group: u32) -> Option<String> {
        self.settings
            .lock()
            .ok()?
            .mappings
            .iter()
            .find(|m| m.local_group_id == local_group)
            .map(|m| m.hub_group_id.clone())
    }
    pub fn local_group(&self, hub_group: &str) -> Option<u32> {
        self.settings
            .lock()
            .ok()?
            .mappings
            .iter()
            .find(|m| m.hub_group_id == hub_group)
            .map(|m| m.local_group_id)
    }
    pub fn set_radio_active(&self, active: bool) {
        if let Ok(mut leases) = self.leases.lock() {
            leases.set_radio_active(active);
        }
    }

    pub fn grant_valid(&self, grant: &str) -> bool {
        self.leases
            .lock()
            .is_ok_and(|leases| leases.valid(grant, Instant::now()))
    }

    pub fn generation(&self) -> u64 {
        self.leases
            .lock()
            .map(|leases| leases.generation())
            .unwrap_or_default()
    }

    pub fn request_floor(
        &self,
        local_group: u32,
        talker: u32,
        request_id: String,
        codec: VoiceCodec,
    ) -> Result<(), tonic::Status> {
        let group = self
            .mapped_group(local_group)
            .ok_or_else(|| tonic::Status::not_found("Talkgroup is not mapped"))?;
        if self.snapshot().state != proto::HubConnectionState::Connected as i32 {
            return Err(tonic::Status::unavailable("Hub PTT is disconnected"));
        }
        self.commands
            .try_send(Command::Control {
                generation: self.generation(),
                request: ControlRequest {
                    action: Action::RequestFloor as i32,
                    request_id,
                    group_id: group,
                    talker_id: talker,
                    audio_codec: codec_id(codec) as i32,
                    ..Default::default()
                },
            })
            .map_err(|_| tonic::Status::resource_exhausted("Hub PTT control queue full"))
    }
    pub fn receiver_ready(&self, group_id: String, grant_id: String, ready: bool) {
        let action = if ready {
            Action::ReceiverReady
        } else {
            Action::ReceiverUnavailable
        };
        if let Err(error) = self.commands.try_send(Command::Control {
            generation: self.generation(),
            request: ControlRequest {
                action: action as i32,
                group_id,
                grant_id,
                ..Default::default()
            },
        }) {
            log::warn!("Hub PTT receiver status unavailable: {error}");
        }
    }

    pub fn release(&self, group_id: String, grant_id: String) {
        if let Ok(mut leases) = self.leases.lock() {
            let generation = leases.generation();
            leases.remove(generation, &grant_id);
        }
        if let Err(error) = self.commands.try_send(Command::Control {
            generation: self.generation(),
            request: ControlRequest {
                action: Action::ReleaseFloor as i32,
                group_id,
                grant_id,
                ..Default::default()
            },
        }) {
            log::warn!("Hub PTT release unavailable: {error}");
        }
    }
    pub fn speech(
        &self,
        local_group: u32,
        codec: VoiceCodec,
        ntu: [i8; dimrs_coding::maps::NTU_RS],
    ) {
        if self
            .commands
            .try_send(Command::Speech {
                generation: self.generation(),
                local_group,
                codec,
                ntu,
                created: Instant::now(),
            })
            .is_err()
        {
            log::debug!("Hub PTT speech queue full");
        }
    }
    pub fn next_event(&self) -> Option<ControlEvent> {
        let generation = self.generation();
        while let Some(received) = self.events.pop() {
            if received.generation == generation {
                return Some(received.event);
            }
        }
        None
    }
    pub fn next_audio(&self) -> Option<ReceivedSpeech> {
        let generation = self.generation();
        while let Some(received) = self.audio.pop() {
            if received.generation == generation {
                return Some(received);
            }
        }
        None
    }
}

pub(crate) fn codec_id(codec: VoiceCodec) -> AudioCodec {
    match codec {
        VoiceCodec::Vselp8000 => AudioCodec::Vselp8000,
        VoiceCodec::Vselp4200 => AudioCodec::Vselp4200,
    }
}

#[cfg(test)]
mod tests;
