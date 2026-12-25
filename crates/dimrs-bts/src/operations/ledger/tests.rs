use std::path::Path;

use super::*;
use proto::StartDispatchRequest;

pub(crate) struct Fixture {
    pub ledger: Ledger,
    pub config: BtsConfig,
    pub member: Registration,
}

impl Fixture {
    pub fn request(&self, id: &str) -> StartDispatchRequest {
        StartDispatchRequest {
            network: self.member.network.clone(),
            group_id: 1,
            talker_id: 2,
            duration_ms: 1000,
            request_id: id.into(),
        }
    }
}

pub(crate) fn config() -> BtsConfig {
    BtsConfig::parse(
        include_str!("../../../tests/data/bts.example.yaml"),
        Path::new("bts.example.yaml"),
    )
    .unwrap()
}

pub(crate) fn fixture() -> Fixture {
    let config = config();
    let mut ledger = Ledger::detached();
    let mut member = admitted(
        &mut ledger,
        &config,
        MobileIdentity::Imsi("316010123450001".into()),
    );
    member.group_ids = vec![1, 2, 3];
    member.service = RegistrationService::Dispatch as i32;
    member.state = RegistrationState::Registered as i32;
    ledger.registration(&member).unwrap();
    Fixture {
        ledger,
        config,
        member,
    }
}

pub(crate) fn admitted(
    ledger: &mut Ledger,
    config: &BtsConfig,
    identity: MobileIdentity,
) -> Registration {
    match ledger.admit_registration(config, &identity).unwrap() {
        Admission::Allowed(record) => *record,
        _ => panic!("expected admission"),
    }
}

#[test]
fn individual_spare_headers_reuse_allocations_and_detach_without_creating_aliases() {
    let mut ledger = Ledger::detached();
    let config = config();
    let record = admitted(
        &mut ledger,
        &config,
        MobileIdentity::Imsi("316010123450001".into()),
    );
    for spare in 0..=0x0F {
        let mut octets = vec![spare << 4 | 5];
        octets.extend(&record.individual_id.to_be_bytes()[1..]);
        let identity = MobileIdentity::parse(&octets).unwrap();
        assert_eq!(
            identity_key(&identity),
            (
                IdentityKind::Individual,
                format!("{:06X}", record.individual_id)
            )
        );
        let mut alias = admitted(&mut ledger, &config, identity.clone());
        assert_eq!(alias.id, record.id);
        assert_eq!(alias.imsi, record.imsi);
        alias.service = RegistrationService::Dispatch as i32;
        alias.state = RegistrationState::Registered as i32;
        ledger.registration(&alias).unwrap();
        assert_eq!(
            ledger
                .detach_registration(
                    &alias.network,
                    &identity,
                    RegistrationService::Dispatch,
                    "individual-header-test"
                )
                .unwrap(),
            1
        );
        let unknown = MobileIdentity::parse(&[spare << 4 | 5, 0x12, 0x34, 0x56]).unwrap();
        assert!(matches!(
            ledger.admit_registration(&config, &unknown).unwrap(),
            Admission::IdentityRequired
        ));
    }
    assert_eq!(ledger.mobiles().len(), 1);
}

#[test]
fn alternate_tmsi_widths_reuse_allocations_and_require_identity_when_unknown() {
    let mut ledger = Ledger::detached();
    let config = config();
    let record = admitted(
        &mut ledger,
        &config,
        MobileIdentity::Imsi("316010123450001".into()),
    );
    ledger.set_tmsi(&record.imsi, 18);
    for header in [4, 0xF4] {
        for width in 1..=4 {
            let mut octets = vec![header];
            octets.extend(vec![0; width - 1]);
            octets.push(18);
            let identity = MobileIdentity::parse(&octets).unwrap();
            assert_eq!(
                identity_key(&identity),
                (IdentityKind::Tmsi, "00000012".into())
            );
            let alias = admitted(&mut ledger, &config, identity);
            assert_eq!(alias.id, record.id);
            assert_eq!(alias.imsi, record.imsi);
            assert_eq!(alias.tmsi, 18);
            let mut registered = alias;
            registered.service = RegistrationService::Interconnect as i32;
            registered.state = RegistrationState::Registered as i32;
            ledger.registration(&registered).unwrap();
            let identity = MobileIdentity::parse(&octets).unwrap();
            assert_eq!(
                ledger
                    .detach_registration(
                        &registered.network,
                        &identity,
                        RegistrationService::Interconnect,
                        "tmsi-width-test"
                    )
                    .unwrap(),
                1
            );
            *octets.last_mut().unwrap() = 19;
            let unknown = MobileIdentity::parse(&octets).unwrap();
            assert!(matches!(
                ledger.admit_registration(&config, &unknown).unwrap(),
                Admission::IdentityRequired
            ));
        }
    }
    assert_eq!(ledger.mobiles().len(), 1);
}

#[test]
fn disabled_subscribers_override_open_admission_including_tmsi_aliases() {
    let mut ledger = Ledger::detached();
    let mut config = config();
    let identity = MobileIdentity::Imsi("316010123456789".into());
    config.registration.allow_unknown = false;
    assert!(matches!(
        ledger.admit_registration(&config, &identity).unwrap(),
        Admission::Rejected(_)
    ));
    let subscriber = ledger
        .write_subscriber(proto::SubscriberWrite {
            name: "Test phone".into(),
            identity_kind: IdentityKind::Imsi as i32,
            identity: "316010123456789".into(),
            enabled: true,
            ..Default::default()
        })
        .unwrap();
    let record = admitted(&mut ledger, &config, identity.clone());
    assert_eq!(record.subscriber_id, Some(subscriber.id));
    ledger
        .write_subscriber(proto::SubscriberWrite {
            id: subscriber.id,
            expected_revision: subscriber.revision,
            name: subscriber.name,
            identity_kind: subscriber.identity_kind,
            identity: subscriber.identity,
            enabled: false,
            ..Default::default()
        })
        .unwrap();
    config.registration.allow_unknown = true;
    assert!(matches!(
        ledger.admit_registration(&config, &identity).unwrap(),
        Admission::Rejected(_)
    ));
    assert!(matches!(
        ledger
            .admit_registration(&config, &MobileIdentity::Tmsi(record.tmsi))
            .unwrap(),
        Admission::Rejected(_)
    ));
    assert!(matches!(
        ledger
            .admit_registration(&config, &MobileIdentity::Tmsi(12))
            .unwrap(),
        Admission::IdentityRequired
    ));
}

#[test]
fn console_subscriber_changes_reach_a_running_ledger() {
    let config = config();
    let link = CellLink::default();
    let mut ledger = Ledger::new(
        "run".into(),
        None,
        false,
        Seed::default(),
        RecordIds::starting_at(1),
        None,
        Some(link.clone()),
    );
    let mut strict = config.clone();
    strict.registration.allow_unknown = false;
    let identity = MobileIdentity::Imsi("316010123456789".into());
    assert!(matches!(
        ledger.admit_registration(&strict, &identity).unwrap(),
        Admission::Rejected(_)
    ));
    assert!(link.send(Command::Subscriber(Box::new(Subscriber {
        id: 7,
        name: "Phone".into(),
        identity_kind: IdentityKind::Imsi as i32,
        identity: "316010123456789".into(),
        enabled: true,
        revision: 1,
        ..Default::default()
    }))));
    ledger.sync();
    assert_eq!(
        admitted(&mut ledger, &strict, identity).subscriber_id,
        Some(7)
    );
    ledger.close();
    assert!(!link.is_attached());
}

#[test]
fn detach_changes_only_the_known_network_and_service_and_is_idempotent() {
    let mut ledger = Ledger::detached();
    let config = config();
    let mut record = admitted(
        &mut ledger,
        &config,
        MobileIdentity::Imsi("316010123450001".into()),
    );
    record.state = RegistrationState::Registered as i32;
    for service in [
        RegistrationService::Dispatch,
        RegistrationService::Interconnect,
    ] {
        record.service = service as i32;
        ledger.registration(&record).unwrap();
    }
    let detach = |ledger: &mut Ledger, network: &str, identity, service| {
        ledger
            .detach_registration(network, &identity, service, "run-b")
            .unwrap()
    };
    let tmsi = MobileIdentity::Tmsi(record.tmsi);
    assert_eq!(
        detach(
            &mut ledger,
            "other-network",
            tmsi.clone(),
            RegistrationService::Interconnect
        ),
        0
    );
    assert_eq!(
        detach(
            &mut ledger,
            &record.network,
            tmsi.clone(),
            RegistrationService::Interconnect
        ),
        1
    );
    assert_eq!(
        detach(
            &mut ledger,
            &record.network,
            tmsi,
            RegistrationService::Interconnect
        ),
        0
    );
    let records = ledger.registrations().unwrap();
    let state = |service: RegistrationService| {
        records
            .iter()
            .find(|r| r.service == service as i32)
            .unwrap()
            .state
    };
    assert_eq!(
        state(RegistrationService::Interconnect),
        RegistrationState::Detached as i32
    );
    assert_eq!(
        state(RegistrationService::Dispatch),
        RegistrationState::Registered as i32
    );
    assert_eq!(
        detach(
            &mut ledger,
            &record.network,
            MobileIdentity::Individual(record.individual_id),
            RegistrationService::Dispatch
        ),
        1
    );
    assert_eq!(ledger.registrations().unwrap().len(), 2);
    assert_eq!(
        admitted(&mut ledger, &config, MobileIdentity::Tmsi(record.tmsi)).imsi,
        record.imsi
    );
}

#[test]
fn a_network_talker_cannot_reuse_a_registered_phone_id() {
    let mut fixture = fixture();
    let colliding = StartDispatchRequest {
        talker_id: fixture.member.individual_id,
        ..fixture.request("colliding")
    };
    assert!(matches!(
        fixture.ledger.queue_dispatch(colliding),
        Err(StoreError::Invalid(_))
    ));
    let network = StartDispatchRequest {
        talker_id: crate::control::NETWORK_TALKER_ID,
        ..fixture.request("network")
    };
    assert!(fixture.ledger.queue_dispatch(network).is_ok());
}

#[test]
fn mobile_dispatch_claims_serialize_each_group() {
    let mut fixture = fixture();
    let network = fixture.member.network.clone();
    let member = fixture.member.individual_id;
    let ledger = &mut fixture.ledger;
    assert!(
        ledger
            .claim_mobile_dispatch("foreign", "a", member, 1, 12)
            .unwrap()
            .is_none()
    );
    assert!(
        ledger
            .claim_mobile_dispatch(&network, "a", member + 1, 1, 12)
            .unwrap()
            .is_none()
    );
    let first = ledger
        .claim_mobile_dispatch(&network, "a", member, 1, 12)
        .unwrap()
        .unwrap();
    assert_eq!(first.talker_id, member);
    assert_eq!(
        first.duration_ms,
        crate::dispatch::controller::UNTIL_ENDED_MS
    );
    assert!(
        ledger
            .claim_mobile_dispatch(&network, "a", member, 1, 13)
            .unwrap()
            .is_none()
    );
    let mut ended = first.clone();
    ended.state = DispatchState::Ended as i32;
    ledger.update_dispatch(&ended, "a").unwrap();
    assert!(matches!(
        ledger.update_dispatch(&ended, "a"),
        Err(StoreError::Conflict)
    ));
    let next = ledger
        .claim_mobile_dispatch(&network, "a", member, 1, 20)
        .unwrap()
        .unwrap();
    assert_ne!(first.id, next.id);
}

#[test]
fn dispatch_requests_are_idempotent_and_reject_changed_content() {
    let mut fixture = fixture();
    let request = fixture.request("persistent");
    let queued = fixture.ledger.queue_dispatch(request.clone()).unwrap();
    assert_eq!(
        fixture.ledger.queue_dispatch(request.clone()).unwrap(),
        queued
    );
    let mut conflicting = request;
    conflicting.talker_id += 1;
    assert!(matches!(
        fixture.ledger.queue_dispatch(conflicting),
        Err(StoreError::Conflict)
    ));
}

#[test]
fn dispatch_claims_serialize_each_group_and_enforce_the_network() {
    let mut fixture = fixture();
    let network = fixture.member.network.clone();
    let first = fixture
        .ledger
        .queue_dispatch(fixture.request("first"))
        .unwrap();
    let second = fixture
        .ledger
        .queue_dispatch(fixture.request("second"))
        .unwrap();
    let ledger = &mut fixture.ledger;
    assert!(ledger.claim_dispatch("foreign", "a", 3).unwrap().is_empty());
    let claimed = ledger.claim_dispatch(&network, "a", 3).unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].id, first.id);
    assert!(ledger.claim_dispatch(&network, "a", 3).unwrap().is_empty());
    let mut ended = claimed[0].clone();
    ended.state = DispatchState::Ended as i32;
    ledger.update_dispatch(&ended, "a").unwrap();
    let next = ledger.claim_dispatch(&network, "a", 3).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].id, second.id);
    assert!(matches!(
        ledger.update_dispatch(&ended, "a"),
        Err(StoreError::Conflict)
    ));
}

#[test]
fn invalid_group_requests_and_cancelled_queued_jobs_never_reach_paging() {
    let mut fixture = fixture();
    let valid = fixture.request("validation");
    for invalid in [
        StartDispatchRequest {
            group_id: 0,
            ..valid.clone()
        },
        StartDispatchRequest {
            talker_id: 0,
            ..valid.clone()
        },
        StartDispatchRequest {
            group_id: crate::control::MAX_DISPATCH_ID + 1,
            ..valid.clone()
        },
        StartDispatchRequest {
            duration_ms: MIN_DISPATCH_DURATION_MS - 1,
            ..valid.clone()
        },
        StartDispatchRequest {
            network: "foreign".into(),
            ..valid.clone()
        },
        StartDispatchRequest {
            group_id: 4,
            ..valid.clone()
        },
    ] {
        assert!(matches!(
            fixture.ledger.queue_dispatch(invalid),
            Err(StoreError::Invalid(_))
        ));
    }
    let queued = fixture.ledger.queue_dispatch(valid).unwrap();
    let cancelled = fixture.ledger.cancel_dispatch(queued.id).unwrap();
    assert_eq!(cancelled.state, DispatchState::Ended as i32);
    assert!(
        fixture
            .ledger
            .claim_dispatch(&fixture.member.network, "owner", 3)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        fixture.ledger.cancel_dispatch(queued.id).unwrap(),
        cancelled
    );
}

#[test]
fn stopping_fails_open_requests_and_reports_every_change() {
    let (sender, receiver) = outcome_channel();
    let config = config();
    let mut ledger = Ledger::new(
        "run".into(),
        Some(network_code(&config)),
        false,
        Seed::default(),
        RecordIds::starting_at(40),
        Some(sender),
        None,
    );
    let mut member = admitted(
        &mut ledger,
        &config,
        MobileIdentity::Imsi("316010123450001".into()),
    );
    member.group_ids = vec![1];
    member.service = RegistrationService::Dispatch as i32;
    member.state = RegistrationState::Registered as i32;
    ledger.registration(&member).unwrap();
    let call = ledger
        .queue_call(proto::StartCallRequest {
            recipient_imsi: member.imsi.clone(),
            caller_number: "100".into(),
            request_id: "a".into(),
        })
        .unwrap();
    assert_eq!(call.id, 40);
    ledger.close();
    let outcomes: Vec<Outcome> = receiver.try_iter().collect();
    assert!(matches!(outcomes[0], Outcome::Run { .. }));
    assert!(matches!(outcomes[1], Outcome::Mobile(_)));
    assert!(matches!(outcomes[2], Outcome::Registration(_)));
    assert!(matches!(&outcomes[3], Outcome::Call(c) if c.state == CallState::Queued as i32));
    assert!(matches!(&outcomes[4], Outcome::Call(c)
        if c.state == CallState::Failed as i32 && c.detail == "Cell stopped"));
}
