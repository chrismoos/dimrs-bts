use super::*;

fn saved_json(link: &HubPtt) -> Option<String> {
    link.store.lock().unwrap().setting(SETTINGS_KEY).unwrap()
}

fn link() -> (HubPtt, mpsc::Receiver<Command>) {
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    let link = HubPtt {
        settings: Arc::new(Mutex::new(SavedSettings::default())),
        leases: Arc::new(Mutex::new(Default::default())),
        snapshot: Arc::new(Mutex::new(Default::default())),
        store: memory_store(),
        commands,
        events: Arc::new(ArrayQueue::new(COMMAND_CAPACITY)),
        audio: Arc::new(ArrayQueue::new(AUDIO_CAPACITY)),
    };
    (link, receiver)
}

#[test]
fn configuration_persists_privately_and_invalidates_old_connection_without_returning_credentials() {
    let (link, mut receiver) = link();
    let configured = link
        .configure(proto::HubConnectionRequest {
            enabled: true,
            endpoint: "http://127.0.0.1:7443".into(),
            credential: "site-secret".into(),
        })
        .unwrap();
    assert!(configured.credential_set);
    assert!(!format!("{configured:?}").contains("site-secret"));
    assert_eq!(
        configured.state,
        proto::HubConnectionState::Connecting as i32
    );
    assert!(matches!(receiver.try_recv(), Ok(Command::Reload)));
    {
        let mut status = link.snapshot.lock().unwrap();
        status.state = proto::HubConnectionState::Connected as i32;
        status.media_ready = true;
    }
    let group = Uuid::new_v4().to_string();
    let mapped = link
        .set_mapping(proto::HubMapping {
            local_group_id: 1,
            hub_group_id: group.clone(),
            enabled: true,
        })
        .unwrap();
    assert!(!mapped.media_ready);
    assert_eq!(mapped.state, proto::HubConnectionState::Connecting as i32);
    assert_eq!(link.mapped_group(1), Some(group.clone()));
    let saved: SavedSettings = serde_json::from_str(&saved_json(&link).unwrap()).unwrap();
    assert_eq!(saved.credential, "site-secret");
    assert_eq!(saved.mappings[0].hub_group_id, group);
    link.configure(proto::HubConnectionRequest {
        enabled: false,
        endpoint: "http://127.0.0.1:7443".into(),
        credential: String::new(),
    })
    .unwrap();
    assert!(link.snapshot().credential_set);
    assert_eq!(
        link.snapshot().state,
        proto::HubConnectionState::Disabled as i32
    );
}

#[test]
fn invalid_settings_and_full_worker_queue_leave_persisted_configuration_unchanged() {
    let (link, _receiver) = link();
    for endpoint in [
        "http://user:password@127.0.0.1:7443",
        "http://127.0.0.1:7443/path",
        "http://127.0.0.1:7443?secret=x",
    ] {
        assert!(
            link.configure(proto::HubConnectionRequest {
                enabled: true,
                endpoint: endpoint.into(),
                credential: "secret".into(),
            })
            .is_err()
        );
    }
    assert!(
        link.set_mapping(proto::HubMapping {
            local_group_id: 0,
            hub_group_id: Uuid::new_v4().to_string(),
            enabled: true
        })
        .is_err()
    );
    assert!(saved_json(&link).is_none());
    for _ in 0..COMMAND_CAPACITY {
        link.commands.try_send(Command::Reload).unwrap();
    }
    assert!(
        link.configure(proto::HubConnectionRequest {
            enabled: true,
            endpoint: "http://127.0.0.1:7443".into(),
            credential: "secret".into(),
        })
        .is_err()
    );
    assert!(saved_json(&link).is_none());
    assert!(!link.settings.lock().unwrap().enabled);
}

#[test]
fn configuration_generation_discards_queued_events_and_audio_from_the_old_connection() {
    let (link, _receiver) = link();
    let generation = link.generation();
    link.events
        .push(ReceivedEvent {
            generation,
            event: ControlEvent::default(),
        })
        .ok()
        .unwrap();
    link.audio
        .push(ReceivedSpeech {
            generation,
            local_group: 1,
            grant: String::new(),
            ntu: [0; dimrs_coding::maps::NTU_RS],
            created: Instant::now(),
        })
        .ok()
        .unwrap();
    link.configure(proto::HubConnectionRequest::default())
        .unwrap();
    assert!(link.next_event().is_none());
    assert!(link.next_audio().is_none());
}

async fn wait_until(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !ready() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("hub integration condition timed out");
}

#[tokio::test]
#[ignore = "Requires an isolated running hub and PTT_TEST_ENDPOINT, PTT_TEST_GROUP, PTT_TEST_SITE_A and PTT_TEST_SITE_B"]
async fn two_sites_relay_native_speech_and_handoff_through_real_hub() {
    use interconnect_ptt::proto::EventKind;
    let endpoint = std::env::var("PTT_TEST_ENDPOINT").unwrap();
    let group = std::env::var("PTT_TEST_GROUP").unwrap();
    let a = HubPtt::start(memory_store(), VoiceCodec::Vselp8000).unwrap();
    let b = HubPtt::start(memory_store(), VoiceCodec::Vselp8000).unwrap();
    for (link, variable) in [(&a, "PTT_TEST_SITE_A"), (&b, "PTT_TEST_SITE_B")] {
        link.set_radio_active(true);
        link.set_mapping(proto::HubMapping {
            local_group_id: 1,
            hub_group_id: group.clone(),
            enabled: true,
        })
        .unwrap();
        link.configure(proto::HubConnectionRequest {
            enabled: true,
            endpoint: endpoint.clone(),
            credential: std::env::var(variable).unwrap(),
        })
        .unwrap();
    }
    wait_until(|| {
        [&a, &b].iter().all(|link| {
            let state = link.snapshot();
            state.state == proto::HubConnectionState::Connected as i32
                && state.media_ready
                && state.groups.iter().any(|g| g.id == group && g.joined)
        })
    })
    .await;
    for (source, receiver, talker) in [(&a, &b, 1), (&b, &a, 2)] {
        while source.next_event().is_some() {}
        while receiver.next_event().is_some() {}
        source.commands.try_send(Command::Reload).unwrap();
        let request = Uuid::new_v4().to_string();
        source
            .request_floor(1, talker, request.clone(), VoiceCodec::Vselp8000)
            .unwrap();
        let mut prepared_grant = None;
        wait_until(|| {
            while let Some(event) = receiver.next_event() {
                if event.kind == EventKind::FloorPreparing as i32 {
                    prepared_grant = Some(event.grant_id);
                }
            }
            prepared_grant.is_some()
        })
        .await;
        while let Some(event) = source.next_event() {
            assert_ne!(event.kind, EventKind::FloorGranted as i32);
        }
        receiver.receiver_ready(group.clone(), prepared_grant.unwrap(), true);
        let mut grant = None;
        wait_until(|| {
            while let Some(event) = source.next_event() {
                if event.kind == EventKind::FloorGranted as i32 && event.request_id == request {
                    grant = Some(event);
                }
            }
            grant.is_some()
        })
        .await;
        let grant = grant.unwrap();
        wait_until(|| {
            while let Some(event) = receiver.next_event() {
                if event.kind == EventKind::FloorTaken as i32 && event.grant_id == grant.grant_id {
                    return true;
                }
            }
            false
        })
        .await;
        let competing = Uuid::new_v4().to_string();
        receiver
            .request_floor(1, 3, competing.clone(), VoiceCodec::Vselp8000)
            .unwrap();
        wait_until(|| {
            while let Some(event) = receiver.next_event() {
                if event.kind == EventKind::Denied as i32 && event.request_id == competing {
                    return true;
                }
            }
            false
        })
        .await;
        let codec = VoiceCodec::Vselp8000;
        let pcm = (0..codec.samples())
            .map(|n| (std::f32::consts::TAU * n as f32 / 40.0).sin() * 0.3)
            .collect::<Vec<_>>();
        let unit = crate::voice::Encoder::new(codec).encode(&pcm).unwrap();
        source.speech(1, codec, unit.ntu());
        let mut received = None;
        wait_until(|| {
            received = receiver.next_audio();
            received.is_some()
        })
        .await;
        let received = received.unwrap();
        assert_eq!(received.grant, grant.grant_id);
        assert_eq!(received.ntu, unit.ntu());
        source.release(group.clone(), grant.grant_id.clone());
        wait_until(|| {
            while let Some(event) = receiver.next_event() {
                if event.kind == EventKind::FloorReleased as i32 && event.grant_id == grant.grant_id
                {
                    return true;
                }
            }
            false
        })
        .await;
    }
    b.set_radio_active(false);
    let request = Uuid::new_v4().to_string();
    a.request_floor(1, 1, request.clone(), VoiceCodec::Vselp8000)
        .unwrap();
    let mut grant = None;
    wait_until(|| {
        while let Some(event) = a.next_event() {
            if event.kind == EventKind::FloorGranted as i32 && event.request_id == request {
                grant = Some(event.grant_id);
            }
        }
        grant.is_some()
    })
    .await;
    a.release(group, grant.unwrap());
    drop(a);
    drop(b);
}
