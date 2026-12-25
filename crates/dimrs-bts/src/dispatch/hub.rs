use interconnect_ptt::proto::{ControlEvent, EventKind};

use super::{
    DispatchController, FloorRequest, GRANT_INTERVAL_SLOTS, GROUP_MODIFIER, HANG_TIME_SLOTS,
    Outcome, Phase, REMOTE_INDIVIDUAL_ID,
};
use crate::{BtsError, control::ControlPlane, downlink::CcchQueue, operations::ledger::Ledger};
use log::{info, warn};

use crate::control::NETWORK_TALKER_ID;
const MAX_AUDIO_AGE: std::time::Duration = std::time::Duration::from_millis(180);

pub(super) struct HubJob {
    pub generation: u64,
    pub group: String,
    pub grant: String,
    pub remote: bool,
    pub preparing: bool,
    pub talker: u32,
}
pub(super) struct Pending {
    pub generation: u64,
    pub id: i64,
    pub kind: PendingKind,
}
#[derive(Clone, Copy)]
pub(super) enum PendingKind {
    Start { individual_id: u32 },
    Retarget(FloorRequest),
}

impl DispatchController {
    pub fn with_hub(mut self, hub: Option<crate::hub_ptt::HubPtt>) -> Self {
        if let Some(link) = &hub {
            link.set_radio_active(true);
        }
        self.hub = hub;
        self
    }

    pub(super) fn request_hub(
        &mut self,
        id: i64,
        kind: PendingKind,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
    ) -> Result<(), BtsError> {
        if self.hub_pending.values().any(|pending| pending.id == id) {
            return Ok(());
        }
        let Some(link) = self.hub.clone() else {
            return Ok(());
        };
        let record = &self.jobs[&id].record;
        let talker = match kind {
            PendingKind::Start { .. } => record.talker_id,
            PendingKind::Retarget(request) => request.individual_id,
        };
        let request_id = uuid::Uuid::new_v4().to_string();
        match link.request_floor(record.group_id, talker, request_id.clone(), self.codec) {
            Ok(()) => {
                self.hub_pending.insert(
                    request_id,
                    Pending {
                        generation: link.generation(),
                        id,
                        kind,
                    },
                );
            }
            Err(error) => {
                warn!("Hub PTT floor unavailable dispatch={id} status={error}");
                self.finish(ledger, control, ccch, id, Outcome::HubUnavailable)?;
            }
        }
        Ok(())
    }

    pub(super) fn release_hub_floor(&mut self, id: i64) {
        if let Some(job) = self.hub_jobs.remove(&id)
            && let Some(link) = &self.hub
        {
            if !job.remote {
                link.release(job.group, job.grant);
            } else if job.preparing {
                link.receiver_ready(job.group, job.grant, false);
            }
        }
    }

    pub(super) fn hub_receiver_ready(&self, id: i64) {
        if let Some(job) = self
            .hub_jobs
            .get(&id)
            .filter(|job| job.remote && job.preparing)
            && let Some(link) = &self.hub
        {
            link.receiver_ready(job.group.clone(), job.grant.clone(), true);
        }
    }

    pub(super) fn poll_hub(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
        now: u64,
    ) -> Result<(), BtsError> {
        let Some(link) = self.hub.clone() else {
            return Ok(());
        };
        let connected =
            link.snapshot().state == crate::operations::proto::HubConnectionState::Connected as i32;
        let ids = self
            .jobs
            .values()
            .filter(|job| {
                let mapping = link.mapped_group(job.record.group_id);
                let active = self.hub_jobs.get(&job.record.id);
                let pending = self
                    .hub_pending
                    .values()
                    .any(|pending| pending.id == job.record.id);
                let stale_pending = self.hub_pending.values().any(|pending| {
                    pending.id == job.record.id && pending.generation != link.generation()
                });
                (!connected && (mapping.is_some() || active.is_some() || pending))
                    || active.is_some_and(|active| {
                        active.generation != link.generation()
                            || mapping.as_deref() != Some(active.group.as_str())
                            || (!active.remote && !link.grant_valid(&active.grant))
                    })
                    || stale_pending
                    || (pending && mapping.is_none())
            })
            .map(|job| job.record.id)
            .collect::<Vec<_>>();
        for id in ids {
            self.finish(ledger, control, ccch, id, Outcome::HubUnavailable)?;
        }
        while let Some(event) = link.next_event() {
            let kind = EventKind::try_from(event.kind).unwrap_or(EventKind::Unspecified);
            match kind {
                EventKind::FloorGranted => {
                    let Some(pending) = self.hub_pending.remove(&event.request_id) else {
                        link.release(event.group_id, event.grant_id);
                        continue;
                    };
                    if !self.jobs.contains_key(&pending.id) || !link.grant_valid(&event.grant_id) {
                        link.release(event.group_id, event.grant_id);
                        continue;
                    }
                    self.hub_jobs.insert(
                        pending.id,
                        HubJob {
                            generation: link.generation(),
                            group: event.group_id,
                            grant: event.grant_id,
                            remote: false,
                            preparing: false,
                            talker: event.talker_id,
                        },
                    );
                    match pending.kind {
                        PendingKind::Start { individual_id }
                            if individual_id != REMOTE_INDIVIDUAL_ID =>
                        {
                            self.start_grant(ledger, control, ccch, pending.id, individual_id, now)?
                        }
                        PendingKind::Start { .. } => {
                            self.jobs
                                .get_mut(&pending.id)
                                .expect("pending job exists")
                                .next_message_slot = now;
                        }
                        PendingKind::Retarget(mut request) => {
                            request.now = now;
                            self.on_floor_request(ledger, control, ccch, request)?;
                        }
                    }
                }
                EventKind::FloorPreparing | EventKind::FloorTaken => {
                    self.remote_hub_floor(ledger, control, ccch, &link, event, now)?
                }
                EventKind::FloorReleased => {
                    if let Some(id) = self
                        .hub_jobs
                        .iter()
                        .find_map(|(id, job)| (job.grant == event.grant_id).then_some(*id))
                    {
                        if let Some(reservation) =
                            self.jobs.get(&id).and_then(|job| job.phase.reservation())
                        {
                            self.on_end_transmission(ledger, reservation, now)?;
                        } else {
                            self.finish(ledger, control, ccch, id, Outcome::TransmissionEnded)?;
                        }
                    }
                }
                EventKind::Denied => {
                    if let Some(pending) = self.hub_pending.remove(&event.request_id) {
                        warn!(
                            "Hub PTT denied dispatch={} detail={}",
                            pending.id, event.detail
                        );
                        self.finish(ledger, control, ccch, pending.id, Outcome::HubUnavailable)?;
                    }
                }
                EventKind::Left => {
                    let ids = self
                        .jobs
                        .values()
                        .filter(|job| {
                            link.mapped_group(job.record.group_id).as_deref()
                                == Some(&event.group_id)
                        })
                        .map(|job| job.record.id)
                        .collect::<Vec<_>>();
                    for id in ids {
                        self.finish(ledger, control, ccch, id, Outcome::HubUnavailable)?;
                    }
                }
                _ => {}
            }
        }
        while let Some(speech) = link.next_audio() {
            if speech.created.elapsed() > MAX_AUDIO_AGE {
                continue;
            }
            let Some((&id, _)) = self
                .hub_jobs
                .iter()
                .find(|(_, job)| job.remote && job.grant == speech.grant)
            else {
                continue;
            };
            let Some(job) = self
                .jobs
                .get(&id)
                .filter(|job| job.record.group_id == speech.local_group)
            else {
                continue;
            };
            if let Phase::Talking {
                reservation,
                talking_until_slot,
            } = job.phase
                && now < talking_until_slot
            {
                self.monitor_speech(id, reservation, now, speech.ntu);
                self.queue.speech(reservation, now, speech.ntu);
            }
        }
        Ok(())
    }

    fn remote_hub_floor(
        &mut self,
        ledger: &mut Ledger,
        control: &mut ControlPlane,
        ccch: &CcchQueue,
        link: &crate::hub_ptt::HubPtt,
        event: ControlEvent,
        now: u64,
    ) -> Result<(), BtsError> {
        let Some(local_group) = link.local_group(&event.group_id) else {
            return Ok(());
        };
        if let Some(job) = self
            .hub_jobs
            .values_mut()
            .find(|job| job.grant == event.grant_id)
        {
            if event.kind == EventKind::FloorTaken as i32 {
                job.preparing = false;
            }
            return Ok(());
        }
        let previous = self
            .jobs
            .iter()
            .find_map(|(&id, job)| (job.record.group_id == local_group).then_some((id, job.phase)));
        if let Some((id, Phase::HangTime { reservation, .. })) = previous {
            let duration_slots = crate::control::OPEN_ENDED_SLOT;
            if let Some(replacement) = control.retarget_dispatch(
                reservation,
                NETWORK_TALKER_ID,
                now,
                duration_slots.saturating_add(HANG_TIME_SLOTS),
            ) {
                let talking_until_slot = now
                    .saturating_add(duration_slots)
                    .min(replacement.expires_at_slot.saturating_sub(HANG_TIME_SLOTS));
                if !self
                    .queue
                    .replace_until(reservation, replacement, talking_until_slot)
                {
                    return Err(BtsError::ControlQueueFull);
                }
                let _ = ccch.push(replacement.grant(GROUP_MODIFIER)?);
                let job = self
                    .jobs
                    .get_mut(&id)
                    .expect("selected dispatch job exists");
                job.phase = Phase::Talking {
                    reservation: replacement,
                    talking_until_slot,
                };
                job.last_speech_slot.set(now);
                job.next_message_slot = now + GRANT_INTERVAL_SLOTS;
                job.record.current_talker_id = Some(NETWORK_TALKER_ID);
                job.record.detail = format!("Hub speaker: {}", event.speaker);
                job.record = ledger.update_dispatch(&job.record, &self.run)?;
                ledger.link_dispatch_session(id, &self.run, replacement)?;
                self.hub_jobs.insert(
                    id,
                    HubJob {
                        generation: link.generation(),
                        group: event.group_id,
                        grant: event.grant_id,
                        remote: true,
                        preparing: event.kind == EventKind::FloorPreparing as i32,
                        talker: event.talker_id,
                    },
                );
                self.hub_receiver_ready(id);
                return Ok(());
            }
        }
        if let Some((id, _)) = previous {
            self.finish(ledger, control, ccch, id, Outcome::TransmissionEnded)?;
        }
        let request = crate::operations::proto::StartDispatchRequest {
            network: self.network.clone(),
            group_id: local_group,
            talker_id: NETWORK_TALKER_ID,
            duration_ms: super::UNTIL_ENDED_MS,
            request_id: format!("hub:{}", event.grant_id),
        };
        match ledger.queue_dispatch(request) {
            Ok(record) => {
                self.hub_jobs.insert(
                    record.id,
                    HubJob {
                        generation: link.generation(),
                        group: event.group_id,
                        grant: event.grant_id,
                        remote: true,
                        preparing: event.kind == EventKind::FloorPreparing as i32,
                        talker: event.talker_id,
                    },
                );
            }
            Err(crate::operations::StoreError::Invalid(detail)) => {
                link.receiver_ready(event.group_id, event.grant_id, false);
                info!("Hub PTT receiver unavailable group={local_group} detail={detail}");
            }
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::downlink::DownlinkScheduler;
    use crate::hub_ptt::HubPtt;
    use crate::operations::ledger::tests::fixture;
    use crate::operations::proto::{DispatchState, HubMapping};
    use dimrs_l3::RachMessage;

    #[test]
    fn disconnected_shared_group_fails_closed_while_unmapped_group_still_grants() {
        let mut fixture = fixture();
        let link =
            HubPtt::start(crate::hub_ptt::memory_store(), fixture.config.voice_codec).unwrap();
        link.set_mapping(HubMapping {
            local_group_id: 1,
            hub_group_id: uuid::Uuid::new_v4().to_string(),
            enabled: true,
        })
        .unwrap();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into())
                .with_hub(Some(link));
        let mapped = fixture
            .ledger
            .queue_dispatch(fixture.request("shared-offline"))
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 10)
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 11)
            .unwrap();
        assert_eq!(
            fixture.ledger.dispatch_call(mapped.id).unwrap().state,
            DispatchState::Failed as i32
        );
        assert!(control.dispatch_reservations().is_empty());
        let mut request = fixture.request("local-online");
        request.group_id = 2;
        let local = fixture.ledger.queue_dispatch(request).unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 20)
            .unwrap();
        controller
            .on_response(
                &mut fixture.ledger,
                &mut control,
                &ccch,
                RachMessage::GroupCallIncomingResponse {
                    individual_id: 1,
                    group_id: 2,
                    modifier: 0,
                },
                21,
            )
            .unwrap();
        assert_eq!(
            fixture.ledger.dispatch_call(local.id).unwrap().state,
            DispatchState::Granted as i32
        );
        assert_eq!(control.dispatch_reservations().len(), 1);
    }

    #[test]
    fn removed_mapping_releases_existing_shared_radio_grant() {
        let mut fixture = fixture();
        let link =
            HubPtt::start(crate::hub_ptt::memory_store(), fixture.config.voice_codec).unwrap();
        let scheduler = DownlinkScheduler::new(&fixture.config).unwrap();
        let ccch = scheduler.ccch_queue();
        let mut control = ControlPlane::new(&fixture.config).unwrap();
        let mut controller =
            DispatchController::new(&fixture.config, scheduler.dispatch_queue(), "owner".into());
        let call = fixture
            .ledger
            .queue_dispatch(fixture.request("mapping-removed"))
            .unwrap();
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 10)
            .unwrap();
        controller
            .on_response(
                &mut fixture.ledger,
                &mut control,
                &ccch,
                RachMessage::GroupCallIncomingResponse {
                    individual_id: 1,
                    group_id: 1,
                    modifier: 0,
                },
                20,
            )
            .unwrap();
        assert_eq!(control.dispatch_reservations().len(), 1);
        controller.hub_jobs.insert(
            call.id,
            HubJob {
                generation: link.generation(),
                group: uuid::Uuid::new_v4().to_string(),
                grant: uuid::Uuid::new_v4().to_string(),
                remote: false,
                preparing: false,
                talker: 2,
            },
        );
        controller.hub = Some(link);
        controller
            .poll(&mut fixture.ledger, &mut control, &ccch, 21)
            .unwrap();
        assert!(control.dispatch_reservations().is_empty());
        assert!(controller.hub_jobs.is_empty());
        assert_eq!(
            fixture.ledger.dispatch_call(call.id).unwrap().state,
            DispatchState::Failed as i32
        );
    }
    #[tokio::test]
    #[ignore = "Requires an isolated running hub and PTT_TEST_ENDPOINT, PTT_TEST_GROUP, PTT_TEST_SITE_A and PTT_TEST_SITE_B"]
    async fn two_dispatch_controllers_prepare_receivers_relay_and_reuse_channels_through_real_hub()
    {
        use crate::hub_ptt::HubPtt;
        use crate::operations::proto::{HubConnectionRequest, HubConnectionState};
        use crate::voice::{Encoder, VoiceCodec};
        use dimrs_coding::SlotNumber;
        use std::time::{Duration, Instant};

        let endpoint = std::env::var("PTT_TEST_ENDPOINT").unwrap();
        let group = std::env::var("PTT_TEST_GROUP").unwrap();
        let a = HubPtt::start(crate::hub_ptt::memory_store(), VoiceCodec::Vselp8000).unwrap();
        let b = HubPtt::start(crate::hub_ptt::memory_store(), VoiceCodec::Vselp8000).unwrap();
        for (link, variable) in [(&a, "PTT_TEST_SITE_A"), (&b, "PTT_TEST_SITE_B")] {
            link.set_mapping(HubMapping {
                local_group_id: 1,
                hub_group_id: group.clone(),
                enabled: true,
            })
            .unwrap();
            link.configure(HubConnectionRequest {
                enabled: true,
                endpoint: endpoint.clone(),
                credential: std::env::var(variable).unwrap(),
            })
            .unwrap();
        }
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if [&a, &b].iter().all(|link| {
                    let snapshot = link.snapshot();
                    snapshot.state == HubConnectionState::Connected as i32
                        && snapshot.groups.iter().any(|g| g.id == group && g.joined)
                }) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let mut fa = fixture();
        let mut fb = fixture();
        let sa = DownlinkScheduler::new(&fa.config).unwrap();
        let sb = DownlinkScheduler::new(&fb.config).unwrap();
        let qa = sa.ccch_queue();
        let qb = sb.ccch_queue();
        let mut ta = crate::dispatch::DispatchTx::new(fa.config.cell.carrier);
        let mut tb = crate::dispatch::DispatchTx::new(fb.config.cell.carrier);
        let mut ca = ControlPlane::new(&fa.config).unwrap();
        let mut cb = ControlPlane::new(&fb.config).unwrap();
        let mut da =
            DispatchController::new(&fa.config, ta.queue(), "owner-a".into()).with_hub(Some(a));
        let mut db =
            DispatchController::new(&fb.config, tb.queue(), "owner-b".into()).with_hub(Some(b));
        let mut now = 10;
        da.on_response(
            &mut fa.ledger,
            &mut ca,
            &qa,
            RachMessage::GroupCallRequest {
                individual_id: 1,
                group_id: 1,
                service_area_id: 255,
                modifier: 0,
            },
            now,
        )
        .unwrap();
        assert!(ca.dispatch_reservations().is_empty());
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            now += 1;
            da.poll(&mut fa.ledger, &mut ca, &qa, now).unwrap();
            db.poll(&mut fb.ledger, &mut cb, &qb, now).unwrap();
            if db
                .jobs
                .values()
                .any(|job| matches!(job.phase, Phase::Paging { .. }))
            {
                assert!(ca.dispatch_reservations().is_empty());
                db.on_response(
                    &mut fb.ledger,
                    &mut cb,
                    &qb,
                    RachMessage::GroupCallIncomingResponse {
                        individual_id: 1,
                        group_id: 1,
                        modifier: 0,
                    },
                    now,
                )
                .unwrap();
            }
            if !ca.dispatch_reservations().is_empty() && !cb.dispatch_reservations().is_empty() {
                break;
            }
            assert!(Instant::now() < until, "receiver preparation timed out");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let ra = ca.dispatch_reservations()[0];
        let rb = cb.dispatch_reservations()[0];
        let pcm = (0..VoiceCodec::Vselp8000.samples())
            .map(|n| (std::f32::consts::TAU * n as f32 / 40.0).sin() * 0.3)
            .collect::<Vec<_>>();
        let unit = Encoder::new(VoiceCodec::Vselp8000).encode(&pcm).unwrap();
        da.on_speech(ra, now, now, unit.ntu());
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            now += 1;
            db.poll(&mut fb.ledger, &mut cb, &qb, now).unwrap();
            let sn = SlotNumber::new(u32::from(rb.channel.channel.offset)).unwrap();
            tb.next(sn, now).unwrap();
            if let Some(ntu) = tb.forwarded(sn, now) {
                assert_eq!(ntu, unit.ntu());
                break;
            }
            assert!(Instant::now() < until, "native controller relay timed out");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        da.on_end_transmission(&mut fa.ledger, ra, now).unwrap();
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            now += 1;
            da.poll(&mut fa.ledger, &mut ca, &qa, now).unwrap();
            db.poll(&mut fb.ledger, &mut cb, &qb, now).unwrap();
            if db
                .jobs
                .values()
                .any(|job| matches!(job.phase, Phase::HangTime { .. }))
            {
                break;
            }
            assert!(Instant::now() < until, "remote floor release timed out");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        db.on_floor_request(
            &mut fb.ledger,
            &mut cb,
            &qb,
            FloorRequest {
                reservation: rb,
                individual_id: 1,
                modifier: Some(GROUP_MODIFIER),
                received_slot: now,
                now,
            },
        )
        .unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            now += 1;
            da.poll(&mut fa.ledger, &mut ca, &qa, now).unwrap();
            db.poll(&mut fb.ledger, &mut cb, &qb, now).unwrap();
            if db.hub_jobs.values().any(|job| !job.remote)
                && da.hub_jobs.values().any(|job| job.remote && !job.preparing)
            {
                break;
            }
            assert!(
                Instant::now() < until,
                "reverse controller floor handoff timed out"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(ca.dispatch_reservations()[0].channel, ra.channel);
        assert_eq!(cb.dispatch_reservations()[0].channel, rb.channel);
        let new_rb = cb.dispatch_reservations()[0];
        db.on_speech(new_rb, now, now, unit.ntu());
        let until = Instant::now() + Duration::from_secs(2);
        loop {
            now += 1;
            da.poll(&mut fa.ledger, &mut ca, &qa, now).unwrap();
            let sn = SlotNumber::new(u32::from(ra.channel.channel.offset)).unwrap();
            ta.next(sn, now).unwrap();
            if let Some(ntu) = ta.forwarded(sn, now) {
                assert_eq!(ntu, unit.ntu());
                break;
            }
            assert!(Instant::now() < until, "reverse native relay timed out");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        da.stop(&mut fa.ledger, &mut ca, &qa).unwrap();
        db.stop(&mut fb.ledger, &mut cb, &qb).unwrap();
        assert!(ca.dispatch_reservations().is_empty());
        assert!(cb.dispatch_reservations().is_empty());
        drop(da);
        drop(db);
    }
}
