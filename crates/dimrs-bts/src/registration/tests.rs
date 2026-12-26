use super::*;
use crate::control::ControlPlane;
use crate::dedicated::DedicatedTx;
use dimrs_coding::SlotNumber;
use std::path::Path;

fn frame(control: u8, more: bool, bytes: &[u8]) -> DcchFrame {
    let mut raw = [0; DCCH_OCTETS];
    raw[0] = control;
    raw[1] = bytes.len() as u8 | if more { MORE_BIT } else { 0 };
    raw[2..2 + bytes.len()].copy_from_slice(bytes);
    DcchFrame::from_octets(SAPI_SIGNALLING, raw)
}
fn setup() -> (RegistrationController, DedicatedTx, Assignment) {
    setup_with(|_| {})
}
fn setup_with(
    adjust: impl FnOnce(&mut BtsConfig),
) -> (RegistrationController, DedicatedTx, Assignment) {
    let mut config = BtsConfig::parse(
        include_str!("../../tests/data/bts.example.yaml"),
        Path::new("bts.example.yaml"),
    )
    .unwrap();
    config.registration.request_imei = false;
    adjust(&mut config);
    let assignment = ControlPlane::new(&config)
        .unwrap()
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: dimrs_l3::SetupReason::Registration,
                random_reference: 1,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    let tx = DedicatedTx::new();
    let mut controller = RegistrationController::new(&config, tx.queue(), None).unwrap();
    controller.assigned(assignment).unwrap();
    (controller, tx, assignment)
}
fn next(tx: &mut DedicatedTx, assignment: Assignment) -> DcchFrame {
    tx.next(
        SlotNumber::new(u32::from(assignment.channel.channel.offset)).unwrap(),
        1,
    )
    .unwrap()
    .unwrap()
    .1
}
fn request(identity: MobileIdentity) -> Vec<u8> {
    let encoded = identity.encode().unwrap();
    let mut request = vec![
        wire::MM_PD,
        wire::US_REGISTRATION_REQUEST,
        5,
        encoded.len() as u8,
    ];
    request.extend(encoded);
    request
}
fn state(controller: &RegistrationController) -> proto::RegistrationState {
    proto::RegistrationState::try_from(controller.ledger.registrations().unwrap()[0].state).unwrap()
}
#[test]
fn dispatch_echo_accept_ack_and_completion_are_distinct_durable_states() {
    let (mut c, mut tx, a) = setup();
    let request = request(MobileIdentity::Imsi("316010123456789".into()));
    c.receive(a, frame(ECHO_CONTROL, false, &request), 0)
        .unwrap();
    assert_eq!(next(&mut tx, a).payload(), request);
    let accept = next(&mut tx, a);
    assert_eq!(accept.control, DcchControl::Information { ns: 0, nr: 0 });
    let parsed = DispatchAccept::parse(accept.payload()).unwrap();
    assert_eq!(parsed.groups, c.config.registration.group_ids);
    assert_eq!(state(&c), proto::RegistrationState::Requested);
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), 1)
        .unwrap();
    assert_eq!(state(&c), proto::RegistrationState::AcceptSent);
    c.receive(a, frame(1, false, &[wire::MM_PD, 0xC2]), 2)
        .unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Registered);
    assert!(!c.ledger.registrations().unwrap()[0].authenticated);
    assert_eq!(c.poll(2 + RELEASE_GRACE_SLOTS, &[a]).unwrap(), [a]);
}
#[test]
fn segmented_accept_waits_for_each_ack_and_retransmits_without_advancing_sequence() {
    let (mut c, mut tx, a) = setup();
    let mut session = c.sessions.remove(&a.channel.channel_identifier).unwrap();
    let raw = vec![0x55; DCCH_MAX_PAYLOAD_OCTETS + 4];
    c.enqueue(&mut session, raw.clone(), Purpose::Accept)
        .unwrap();
    c.transmit_next(&mut session, 0).unwrap();
    c.sessions.insert(a.channel.channel_identifier, session);
    let first = next(&mut tx, a);
    assert!(first.more);
    c.poll(c.acknowledgement_slots(), &[a]).unwrap();
    assert_eq!(next(&mut tx, a), first);
    c.receive(a, frame(RECEIVE_READY | 2, false, &[]), 49)
        .unwrap();
    assert_eq!(next(&mut tx, a), first);
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), 50)
        .unwrap();
    let last = next(&mut tx, a);
    assert!(!last.more);
    assert_eq!(last.control, DcchControl::Information { ns: 1, nr: 0 });
    assert_eq!([first.payload(), last.payload()].concat(), raw);
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), 51)
        .unwrap();
    assert_eq!(next(&mut tx, a), last);
}
#[test]
fn missing_ack_fails_and_duplicate_requests_do_not_allocate_twice() {
    let (mut c, mut tx, a) = setup();
    let f = frame(
        ECHO_CONTROL,
        false,
        &request(MobileIdentity::Imsi("316010123456789".into())),
    );
    c.receive(a, f, 0).unwrap();
    c.receive(a, f, 1).unwrap();
    assert_eq!(c.ledger.registrations().unwrap().len(), 1);
    for _ in 0..4 {
        next(&mut tx, a);
    }
    let interval = c.acknowledgement_slots();
    for retry in 1..=crate::protocol::REGISTRATION_MAX_RETRIES {
        c.poll(interval * u64::from(retry), &[a]).unwrap();
        tx.next(SlotNumber::new(1).unwrap(), 1).unwrap();
    }
    assert_eq!(state(&c), proto::RegistrationState::Failed);
    assert!(c.sessions.is_empty());
}
#[test]
fn unknown_tmsi_requests_identity_and_malformed_response_does_not_stop_cell() {
    let (mut c, mut tx, a) = setup();
    c.receive(
        a,
        frame(ECHO_CONTROL, false, &request(MobileIdentity::Tmsi(99))),
        0,
    )
    .unwrap();
    next(&mut tx, a);
    assert_eq!(
        next(&mut tx, a).payload(),
        [wire::MM_PD, wire::IDENTITY_REQUEST, MM_ID_IMEI]
    );
    c.receive(
        a,
        frame(1, false, &[wire::MM_PD, wire::IDENTITY_RESPONSE, 8, 0]),
        1,
    )
    .unwrap();
    assert_eq!(c.sessions.len(), 1);
    let encoded = MobileIdentity::Imei("123456789012345".into())
        .encode()
        .unwrap();
    let mut response = vec![wire::MM_PD, wire::IDENTITY_RESPONSE, encoded.len() as u8];
    response.extend(encoded);
    c.receive(a, frame(0x11, false, &response), 2).unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Requested);
    assert!(c.sessions[&a.channel.channel_identifier].pending.is_some());
    assert_eq!(c.discontinue("Cell stopped").unwrap(), [a]);
    assert_eq!(state(&c), proto::RegistrationState::Failed);
}
#[test]
fn interconnect_requires_tmsi_completion_and_transmits_channel_release() {
    let (mut c, mut tx, a) = setup();
    let identity = MobileIdentity::Imsi("316010123456789".into())
        .encode()
        .unwrap();
    let mut request = vec![
        wire::MM_PD,
        wire::LOCATION_UPDATE_REQUEST,
        0,
        0x13,
        0xF6,
        0x10,
        0,
        1,
        5,
        identity.len() as u8,
    ];
    request.extend(identity);
    c.receive(a, frame(ECHO_CONTROL, false, &request), 0)
        .unwrap();
    next(&mut tx, a);
    assert_eq!(
        next(&mut tx, a).payload()[..2],
        [wire::MM_PD, wire::LOCATION_UPDATE_ACCEPT]
    );
    c.receive(
        a,
        frame(1, false, &[wire::MM_PD, wire::TMSI_REALLOCATION_COMPLETE]),
        1,
    )
    .unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Registered);
    let mut release = None;
    for _ in 0..4 {
        let f = next(&mut tx, a);
        if f.payload() == [RR_PD, dimrs_l3::dcch::RR_CHANNEL_RELEASE, RR_CAUSE_NORMAL] {
            release = Some(f);
        }
    }
    assert!(release.is_some());
    assert!(c.poll(RELEASE_GRACE_SLOTS + 2, &[a]).unwrap().is_empty());
    c.receive(a, frame(RECEIVE_READY | 2, false, &[]), 30)
        .unwrap();
    assert_eq!(c.poll(30 + RELEASE_GRACE_SLOTS, &[a]).unwrap(), [a]);
}

#[test]
fn denied_subscriber_receives_rejection_and_never_gets_an_allocation() {
    let (mut c, mut tx, a) = setup();
    c.config.registration.allow_unknown = false;
    c.receive(
        a,
        frame(
            ECHO_CONTROL,
            false,
            &request(MobileIdentity::Imsi("316010123456789".into())),
        ),
        0,
    )
    .unwrap();
    next(&mut tx, a);
    assert_eq!(
        next(&mut tx, a).payload(),
        [wire::MM_PD, wire::US_REGISTRATION_REJECT, REJECT_ILLEGAL_MS]
    );
    assert!(c.ledger.registrations().unwrap().is_empty());
    c.receive(a, frame(1, false, &[wire::MM_PD, 0xC2]), 1)
        .unwrap();
    assert!(c.ledger.registrations().unwrap().is_empty());
}
#[test]
fn dispatch_completion_timer_requires_an_acknowledged_acceptance() {
    let (mut c, mut tx, a) = setup();
    c.receive(
        a,
        frame(
            ECHO_CONTROL,
            false,
            &request(MobileIdentity::Imsi("316010123456789".into())),
        ),
        0,
    )
    .unwrap();
    next(&mut tx, a);
    next(&mut tx, a);
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), 1)
        .unwrap();
    c.poll(c.completion_slots(), &[a]).unwrap();
    assert_eq!(state(&c), proto::RegistrationState::AcceptSent);
    c.poll(1 + c.completion_slots(), &[a]).unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Registered);
}

#[test]
fn piggybacked_acknowledgement_uses_the_new_receive_sequence_on_the_next_segment() {
    let (mut c, mut tx, a) = setup();
    let mut session = c.sessions.remove(&a.channel.channel_identifier).unwrap();
    session.phase = Phase::Accept;
    c.enqueue(
        &mut session,
        vec![0x55; DCCH_MAX_PAYLOAD_OCTETS + 4],
        Purpose::Accept,
    )
    .unwrap();
    c.transmit_next(&mut session, 0).unwrap();
    c.sessions.insert(a.channel.channel_identifier, session);
    next(&mut tx, a);
    c.receive(a, frame(1, false, &[0x0F, 0xEE]), 1).unwrap();
    for _ in 0..2 {
        assert_eq!(
            next(&mut tx, a).control,
            DcchControl::Information { ns: 1, nr: 1 }
        );
    }
}

#[test]
fn an_establishment_request_is_echoed_and_admitted_once() {
    let (mut controller, mut tx, assignment) = setup();
    let bytes = [
        0x05, 0x80, 0x05, 0x08, 0x39, 0x61, 0x10, 0x10, 0x32, 0x54, 0x00, 0x10, 0x01, 0xF1, 0x52,
        0x01, 0x06,
    ];
    let request = frame(0xC2, false, &bytes);
    assert_eq!(request.control, DcchControl::Establish);
    controller.receive(assignment, request, 0).unwrap();
    let echo = next(&mut tx, assignment);
    assert_eq!(echo.control, DcchControl::Echo);
    assert_eq!(echo.payload(), bytes);
    let accept = next(&mut tx, assignment);
    assert_eq!(accept.control, DcchControl::Information { ns: 0, nr: 0 });
    DispatchAccept::parse(accept.payload()).unwrap();
    let records = controller.ledger.registrations().unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].identity, "316010123450001");
    assert_eq!(state(&controller), proto::RegistrationState::Requested);
    controller.receive(assignment, request, 1).unwrap();
    assert_eq!(next(&mut tx, assignment), echo);
    assert_eq!(next(&mut tx, assignment), accept);
    controller
        .receive(assignment, frame(0x81, false, &[]), 2)
        .unwrap();
    controller.receive(assignment, request, 3).unwrap();
    for _ in 0..4 {
        assert_eq!(
            next(&mut tx, assignment).control,
            DcchControl::ReceiveReady { nr: 0 }
        );
    }
    assert_eq!(controller.ledger.registrations().unwrap().len(), 1);
}

#[test]
fn interconnect_completion_with_sequence_bit_marks_registration_complete() {
    let (mut c, mut tx, a) = setup();
    let request = [
        0x05, 0x08, 0x70, 0x13, 0xF6, 0x10, 0x00, 0x00, 0x05, 0x08, 0x39, 0x61, 0x10, 0x10, 0x32,
        0x54, 0x00, 0x10,
    ];
    c.receive(a, frame(0xC2, false, &request), 0).unwrap();
    next(&mut tx, a);
    let accept = next(&mut tx, a);
    wire::RegistrationControl::parse(accept.payload()).unwrap();
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), 1)
        .unwrap();
    assert_eq!(state(&c), proto::RegistrationState::AcceptSent);
    c.receive(a, frame(1, false, &[0x05, 0x5B]), 2).unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Registered);
}

#[test]
fn cm_service_requests_do_not_create_duplicate_registrations_and_voice_and_sms_are_accepted() {
    for (service, accept) in [(1, true), (2, false), (4, true)] {
        let (mut controller, mut tx, assignment) = setup();
        let Admission::Allowed(record) = controller
            .admit(&MobileIdentity::Imsi("316010123450001".into()))
            .unwrap()
        else {
            panic!("admitted")
        };
        let mut raw = vec![wire::MM_PD, 0x24, 0x70 | service, 2, 5, 8, 5, 0xF4];
        raw.extend(record.tmsi.to_be_bytes());
        let request = frame(0xC2, false, &raw);
        controller.receive(assignment, request, 0).unwrap();
        assert_eq!(next(&mut tx, assignment).control, DcchControl::Echo);
        let response = next(&mut tx, assignment);
        assert_eq!(
            response.payload(),
            if accept {
                vec![5, 0x21]
            } else {
                vec![5, 0x22, 32]
            }
        );
        assert!(controller.ledger.registrations().unwrap().is_empty());
        controller.receive(assignment, request, 1).unwrap();
        assert_eq!(next(&mut tx, assignment).control, DcchControl::Echo);
        assert_eq!(next(&mut tx, assignment), response);
        controller
            .receive(assignment, frame(RECEIVE_READY | 1, false, &[]), 2)
            .unwrap();
        if !accept {
            let release = next(&mut tx, assignment);
            assert_eq!(
                release.payload(),
                [RR_PD, dimrs_l3::dcch::RR_CHANNEL_RELEASE, RR_CAUSE_NORMAL]
            );
        }
        assert!(controller.ledger.registrations().unwrap().is_empty());
    }
}

#[test]
fn registration_completes_before_requesting_imei_and_stores_the_response() {
    let (mut c, mut tx, a) = setup();
    c.config.registration.request_imei = true;
    c.receive(
        a,
        frame(
            0xC2,
            false,
            &request(MobileIdentity::Imsi("316010123456789".into())),
        ),
        0,
    )
    .unwrap();
    next(&mut tx, a);
    DispatchAccept::parse(next(&mut tx, a).payload()).unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Requested);
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), 1)
        .unwrap();
    c.receive(
        a,
        frame(0x01, false, &[wire::MM_PD, wire::US_REGISTRATION_COMPLETE]),
        2,
    )
    .unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Registered);
    next(&mut tx, a);
    next(&mut tx, a);
    assert_eq!(
        next(&mut tx, a).payload(),
        [wire::MM_PD, wire::IDENTITY_REQUEST, MM_ID_IMEI]
    );
    let imei = MobileIdentity::Imei("123456789012345".into())
        .encode()
        .unwrap();
    let mut response = vec![wire::MM_PD, wire::IDENTITY_RESPONSE, imei.len() as u8];
    response.extend(imei);
    c.receive(a, frame(0x12, false, &response), 3).unwrap();
    let record = c.ledger.registrations().unwrap().remove(0);
    assert_eq!(record.state, proto::RegistrationState::Registered as i32);
    let mobiles = c.ledger.mobiles();
    assert_eq!(mobiles.len(), 1);
    assert_eq!(mobiles[0].imsi, record.imsi);
    assert_eq!(mobiles[0].imei, "123456789012345");
}

#[test]
fn unanswered_post_registration_imei_request_keeps_the_registered_result() {
    let (mut c, mut tx, a) = setup();
    c.config.registration.request_imei = true;
    c.receive(
        a,
        frame(
            0xC2,
            false,
            &request(MobileIdentity::Imsi("316010123456789".into())),
        ),
        0,
    )
    .unwrap();
    next(&mut tx, a);
    DispatchAccept::parse(next(&mut tx, a).payload()).unwrap();
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), 1)
        .unwrap();
    c.receive(
        a,
        frame(0x01, false, &[wire::MM_PD, wire::US_REGISTRATION_COMPLETE]),
        2,
    )
    .unwrap();
    next(&mut tx, a);
    next(&mut tx, a);
    assert_eq!(
        next(&mut tx, a).payload(),
        [wire::MM_PD, wire::IDENTITY_REQUEST, MM_ID_IMEI]
    );
    let now = 2 + c.completion_slots();
    assert!(c.poll(now, &[a]).unwrap().is_empty());
    assert_eq!(state(&c), proto::RegistrationState::Registered);
    let released = c.poll(now + RELEASE_GRACE_SLOTS, &[a]).unwrap();
    assert_eq!(released, [a]);
    assert_eq!(state(&c), proto::RegistrationState::Registered);
}

#[test]
fn incoming_call_uses_the_existing_sapi_zero_link_and_records_handset_alerting() {
    let (mut controller, mut tx, assignment) = setup();
    let imsi = "316010123450001";
    let Admission::Allowed(record) = controller
        .admit(&MobileIdentity::Imsi(imsi.into()))
        .unwrap()
    else {
        panic!("admission expected")
    };
    let call = controller
        .ledger
        .queue_call(proto::StartCallRequest {
            recipient_imsi: imsi.into(),
            caller_number: "1000".into(),
            request_id: "ring-phone".into(),
        })
        .unwrap();
    let scheduler = crate::downlink::DownlinkScheduler::new(&controller.config).unwrap();
    controller
        .poll_sms(&scheduler.ccch_queue(), &[assignment], 0)
        .unwrap();
    let mut page_response = vec![RR_PD, 0x27, 0, 1, 5];
    let identity = MobileIdentity::Tmsi(record.tmsi).encode().unwrap();
    page_response.push(identity.len() as u8);
    page_response.extend(identity);
    controller
        .receive(assignment, frame(0xC2, false, &page_response), 1)
        .unwrap();
    assert_eq!(next(&mut tx, assignment).control_octet(), ECHO_CONTROL);
    let setup = next(&mut tx, assignment);
    assert_eq!(setup.payload()[..2], [3, 5]);
    controller
        .receive(assignment, frame(0x81, false, &[]), 2)
        .unwrap();
    controller
        .receive(assignment, frame(0x01, false, &[0x83, 8]), 3)
        .unwrap();
    controller
        .receive(assignment, frame(0x11, false, &[0x83, 1]), 4)
        .unwrap();
    let store = &controller.ledger;
    assert_eq!(
        store.call(call.id).unwrap().state,
        proto::CallState::Ringing as i32
    );
    assert!(store.registrations().unwrap().is_empty());
    controller.ledger.cancel_call(call.id).unwrap();
    controller
        .poll_sms(&scheduler.ccch_queue(), &[assignment], 5)
        .unwrap();
    let frames = (0..8)
        .map(|_| next(&mut tx, assignment))
        .collect::<Vec<_>>();
    assert!(
        frames
            .iter()
            .any(|f| f.payload() == [3, 0x25, 2, 0x82, 0x90]),
        "{frames:?}"
    );
}

#[test]
fn traffic_preparation_queues_assignment_and_stops_tcch_when_the_source_is_released() {
    let (mut controller, mut tx, source) = setup();
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let owner = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    assert_eq!(owner, source);
    let transfer = control
        .reserve_transfer(source, 0x31, dimrs_l3::ie::ChannelType::TchSingleUser, 1)
        .unwrap();
    assert!(controller.prepare_transfer(transfer, 1).unwrap());
    let assignment = next(&mut tx, source);
    assert!(matches!(
        dimrs_l3::DcchL3Message::parse(assignment.payload())
            .unwrap()
            .body,
        dimrs_l3::DcchL3Body::AssignmentCommand(_)
    ));
    assert!(tx.next_tcch(SlotNumber::new(7).unwrap(), 1).is_some());
    controller.discontinue("test stop").unwrap();
    tx.next(SlotNumber::new(7).unwrap(), 2).unwrap();
    assert!(tx.next_tcch(SlotNumber::new(7).unwrap(), 2).is_none());
}

#[test]
fn traffic_transfer_waits_for_assignment_access_beyond_the_old_link_retry_budget() {
    let (mut controller, mut tx, source) = setup();
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let owner = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    let transfer = control
        .reserve_transfer(owner, 0x31, dimrs_l3::ie::ChannelType::TchSingleUser, 1)
        .unwrap();
    controller.prepare_transfer(transfer, 1).unwrap();
    next(&mut tx, source);
    let old_retry_limit = controller.acknowledgement_slots()
        * u64::from(crate::protocol::REGISTRATION_MAX_RETRIES)
        + 2;
    assert!(
        controller
            .poll(old_retry_limit, &[source])
            .unwrap()
            .is_empty()
    );
    assert!(
        tx.next_tcch(SlotNumber::new(7).unwrap(), old_retry_limit)
            .is_some()
    );
    let deadline = controller.completion_slots() + 1;
    assert_eq!(controller.poll(deadline, &[source]).unwrap(), [source]);
    tx.next(SlotNumber::new(7).unwrap(), deadline).unwrap();
    assert!(
        tx.next_tcch(SlotNumber::new(7).unwrap(), deadline)
            .is_none()
    );
}

#[test]
fn nonoverlapping_transfer_keeps_the_old_dcch_available_for_assignment_failure() {
    let (mut controller, mut tx, source) = setup();
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let owner = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    let transfer = control
        .reserve_transfer(owner, 0x62, dimrs_l3::ie::ChannelType::Dcch, 1)
        .unwrap();
    assert!(
        !transfer
            .source
            .channel
            .channel
            .overlaps(transfer.target.channel.channel)
    );
    assert!(controller.prepare_transfer(transfer, 1).unwrap());
    let first = next(&mut tx, source);
    let repeated = next(&mut tx, source);
    assert_eq!(first, repeated);
    assert!(tx.next_tcch(SlotNumber::new(14).unwrap(), 2).is_some());
    controller.discontinue("test stop").unwrap();
    assert!(tx.next(SlotNumber::new(13).unwrap(), 3).unwrap().is_none());
    assert!(tx.next_tcch(SlotNumber::new(14).unwrap(), 3).is_none());
}

#[test]
fn transfer_fallback_reestablishes_the_old_link_before_decoding_assignment_failure() {
    let (mut controller, mut tx, source) = setup();
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let owner = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    assert_eq!(owner, source);
    let transfer = control
        .reserve_transfer(source, 0x31, dimrs_l3::ie::ChannelType::TchSingleUser, 1)
        .unwrap();
    let session = controller
        .sessions
        .get_mut(&source.channel.channel_identifier)
        .unwrap();
    session.initial = Some(frame(0xC2, false, &[6, 0x27]));
    session.link_confirmed = true;
    session.tx_ns = 2;
    session.rx_nr = 1;
    controller.prepare_transfer(transfer, 1).unwrap();
    next(&mut tx, source);
    assert!(tx.next_tcch(SlotNumber::new(7).unwrap(), 1).is_some());
    controller
        .receive(source, frame(0xC2, false, &[]), 2)
        .unwrap();
    let echo = next(&mut tx, source);
    assert_eq!(echo.control, DcchControl::Echo);
    assert!(echo.payload().is_empty());
    assert!(tx.next_tcch(SlotNumber::new(7).unwrap(), 2).is_none());
    assert!(controller.prepared_transfers.is_empty());
    assert_eq!(controller.take_cancelled_transfers(), [transfer]);
    control.cancel_transfer(transfer);
    assert!(control.transfers().is_empty());
    controller
        .receive(source, frame(0, false, &[6, 0x2F, 0x80]), 3)
        .unwrap();
    let session = &controller.sessions[&source.channel.channel_identifier];
    assert_eq!(session.rx_nr, 1);
    assert!(matches!(session.phase, Phase::Release { .. }));
}

fn originated_call_waiting_for_transfer() -> (RegistrationController, DedicatedTx, Assignment) {
    let (mut controller, mut tx, assignment) = setup();
    let Admission::Allowed(record) = controller
        .admit(&MobileIdentity::Imsi("316010123450001".into()))
        .unwrap()
    else {
        panic!("admission expected");
    };
    let mut service = vec![wire::MM_PD, 0x24, 0x71, 2, 5, 8, 5, 0xF4];
    service.extend(record.tmsi.to_be_bytes());
    controller
        .receive(assignment, frame(0xC2, false, &service), 0)
        .unwrap();
    assert_eq!(next(&mut tx, assignment).control, DcchControl::Echo);
    assert_eq!(next(&mut tx, assignment).payload(), [5, 0x21]);
    let setup = dimrs_l3::dcch::Setup {
        ies: vec![dimrs_l3::dcch::SetupIe::called_party("1000".into(), vec![0x81]).unwrap()],
    }
    .encode(1)
    .unwrap();
    controller
        .receive(assignment, frame(1, false, &setup), 1)
        .unwrap();
    (controller, tx, assignment)
}

#[test]
fn traffic_request_survives_temporary_capacity_exhaustion() {
    let (mut controller, _, source) = originated_call_waiting_for_transfer();
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let owner = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    assert_eq!(owner, source);
    let first = control.reserve_dispatch(1, 1, 1).unwrap();
    let second = control.reserve_dispatch(2, 2, 1).unwrap();
    assert!(control.reserve_call_transfer(source, 2).is_none());
    assert_eq!(controller.pending_transfer_requests(), [source]);
    assert_eq!(controller.pending_transfer_requests(), [source]);
    control.release_dispatch(first);
    let transfer = control.reserve_call_transfer(source, 3).unwrap();
    assert!(controller.prepare_transfer(transfer, 3).unwrap());
    assert!(controller.pending_transfer_requests().is_empty());
    control.release_dispatch(second);
}

#[test]
fn a_hang_up_during_the_channel_change_is_released_on_the_new_channel() {
    const DISCONNECT: [u8; 5] = [0x13, 0x25, 2, 0xE0, 0x90];
    const RELEASE: [u8; 2] = [0x93, 0x2D];
    let (mut controller, mut tx, source) = originated_call_waiting_for_transfer();
    let mut control = ControlPlane::new(&controller.config).unwrap();
    control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap();
    let transfer = control
        .reserve_transfer(source, 0x19, dimrs_l3::ie::ChannelType::TchSingleUser, 2)
        .unwrap();
    assert!(controller.prepare_transfer(transfer, 2).unwrap());
    controller
        .receive(source, frame(0x11, false, &DISCONNECT), 3)
        .unwrap();
    assert!(controller.activate_transfer(transfer, 4).unwrap());
    let target = control.activate_transfer(transfer, 4).unwrap();
    let sent = next(&mut tx, target);
    assert_eq!(sent.control, DcchControl::Information { ns: 0, nr: 0 });
    assert_eq!(sent.payload(), RELEASE);
}

#[test]
fn cancelled_call_does_not_retry_a_waiting_traffic_request() {
    let (mut controller, _, source) = originated_call_waiting_for_transfer();
    let call = controller.ledger.calls().unwrap()[0].id;
    controller.ledger.cancel_call(call).unwrap();
    let scheduler = crate::downlink::DownlinkScheduler::new(&controller.config).unwrap();
    controller
        .poll_sms(&scheduler.ccch_queue(), &[source], 2)
        .unwrap();
    assert!(controller.pending_transfer_requests().is_empty());
}

#[test]
fn originated_setup_after_cm_service_accept_creates_one_call_and_requests_traffic_transfer() {
    let (mut controller, mut tx, assignment) = originated_call_waiting_for_transfer();
    assert_eq!(controller.transfer_requests, [assignment]);
    let frames = (0..4)
        .map(|_| next(&mut tx, assignment))
        .collect::<Vec<_>>();
    assert!(
        frames.iter().any(|frame| frame.payload() == [0x93, 2]),
        "{frames:?}"
    );
    let store = &controller.ledger;
    let records = store.calls().unwrap();
    assert_eq!(records.len(), 1);
    assert!(records[0].mobile_originated);
    assert_eq!(records[0].called_number, "1000");
    assert!(store.registrations().unwrap().is_empty());
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let source = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: assignment.setup_reason,
                random_reference: assignment.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    assert_eq!(source, assignment);
    let transfer = control
        .reserve_transfer(source, 0x62, dimrs_l3::ie::ChannelType::Dcch, 2)
        .unwrap();
    controller.prepare_transfer(transfer, 2).unwrap();
    next(&mut tx, assignment);
    assert!(tx.next_tcch(SlotNumber::new(14).unwrap(), 2).is_some());
    let mut session = controller
        .sessions
        .remove(&assignment.channel.channel_identifier)
        .unwrap();
    controller
        .message(&mut session, &[6, 0x2F, 0x80], 3)
        .unwrap();
    assert!(matches!(session.phase, Phase::Service { .. }));
    assert_eq!(controller.transfer_requests, [assignment]);
    let calls = controller.ledger.calls().unwrap();
    assert_ne!(calls[0].state, proto::CallState::Failed as i32);
    assert_eq!(
        calls[0].detail,
        "Handset assignment failure: RF cause 0x80. Retrying on another channel"
    );
    tx.next(SlotNumber::new(13).unwrap(), 3).unwrap();
    assert!(tx.next_tcch(SlotNumber::new(14).unwrap(), 3).is_none());

    controller
        .sessions
        .insert(assignment.channel.channel_identifier, session);
    control.cancel_transfer(transfer);
    let retry = control
        .reserve_transfer(source, 0x62, dimrs_l3::ie::ChannelType::Dcch, 4)
        .unwrap();
    controller.prepare_transfer(retry, 4).unwrap();
    let mut session = controller
        .sessions
        .remove(&assignment.channel.channel_identifier)
        .unwrap();
    controller
        .message(&mut session, &[6, 0x2F, 0x80], 5)
        .unwrap();
    assert!(matches!(session.phase, Phase::Release { .. }));
    let calls = controller.ledger.calls().unwrap();
    assert_eq!(calls[0].state, proto::CallState::Failed as i32);
    assert_eq!(calls[0].detail, "Handset assignment failure: RF cause 0x80");
}

#[test]
fn renewal_preserves_the_registered_identity_and_rejects_unknown_or_foreign_ids() {
    let (mut controller, _, _) = setup();
    let Admission::Allowed(mut record) = controller
        .admit(&MobileIdentity::Imsi("316010123450001".into()))
        .unwrap()
    else {
        panic!("admission expected");
    };
    record.service = proto::RegistrationService::Dispatch as i32;
    record.state = proto::RegistrationState::Registered as i32;
    record.authenticated = true;
    controller.ledger.registration(&record).unwrap();
    let request = dimrs_l3::renewal::RegistrationRenewal {
        network: dimrs_l3::ie::NetworkCode::from_digits(
            controller.config.cell.mcc,
            controller.config.cell.ndc,
            controller.config.cell.ndc_digits,
        )
        .unwrap(),
        local_lai: 63,
        individual_id: record.individual_id,
    };
    assert!(controller.renew_dispatch(request).unwrap());
    assert!(controller.renew_dispatch(request).unwrap());
    let registrations = controller.ledger.registrations().unwrap();
    assert_eq!(registrations.len(), 1);
    assert_eq!(registrations[0].id, record.id);
    assert_eq!(registrations[0].imsi, record.imsi);
    assert_eq!(registrations[0].tmsi, record.tmsi);
    assert_eq!(registrations[0].group_ids, record.group_ids);
    assert!(registrations[0].authenticated);
    assert!(
        !controller
            .renew_dispatch(dimrs_l3::renewal::RegistrationRenewal {
                individual_id: record.individual_id + 1,
                ..request
            })
            .unwrap()
    );
    assert!(
        !controller
            .renew_dispatch(dimrs_l3::renewal::RegistrationRenewal {
                network: dimrs_l3::ie::NetworkCode::from_digits(999, 99, 2).unwrap(),
                ..request
            })
            .unwrap()
    );
    controller.config.registration.enabled = false;
    assert!(!controller.renew_dispatch(request).unwrap());
    assert_eq!(controller.ledger.registrations().unwrap().len(), 1);
}

#[test]
fn six_to_one_assignment_uses_the_derived_channel_without_implicit_options() {
    let (mut controller, mut tx, source) = setup();
    controller.config.voice_codec = crate::VoiceCodec::Vselp4200;
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let source = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    controller.assigned(source).unwrap();
    let transfer = control.reserve_call_transfer(source, 1).unwrap();
    assert!(controller.prepare_transfer(transfer, 1).unwrap());
    assert_eq!(next(&mut tx, source).payload(), [6, 0x2E, 0x81, 0x59, 0x29]);
    assert_eq!(
        transfer.target.channel.channel.interleave,
        crate::VoiceCodec::Vselp4200.interleave()
    );
    assert_eq!(transfer.target.channel.channel.offset, 1);
}

#[test]
fn an_8000_bps_profile_emits_a_plain_three_slot_assignment() {
    let (mut controller, mut tx, source) = setup();
    controller.config.voice_codec = crate::VoiceCodec::Vselp8000;
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let source = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    let transfer = control.reserve_call_transfer(source, 1).unwrap();
    assert!(controller.prepare_transfer(transfer, 1).unwrap());
    assert_eq!(next(&mut tx, source).payload(), [6, 0x2E, 0x81, 0x59, 0x19]);
    assert_eq!(
        transfer.target.channel.channel,
        dimrs_l2::Channel {
            interleave: 3,
            offset: 1
        }
    );
}

#[test]
fn activated_traffic_preserves_call_identity_and_accepts_the_new_links_alerting_sequence() {
    let (mut controller, mut tx, source) = setup();
    let imsi = "316010123450001";
    let Admission::Allowed(record) = controller
        .admit(&MobileIdentity::Imsi(imsi.into()))
        .unwrap()
    else {
        panic!("admission expected")
    };
    let call = controller
        .ledger
        .queue_call(proto::StartCallRequest {
            recipient_imsi: imsi.into(),
            caller_number: "1000".into(),
            request_id: "traffic-ring-phone".into(),
        })
        .unwrap();
    let scheduler = crate::downlink::DownlinkScheduler::new(&controller.config).unwrap();
    controller
        .poll_sms(&scheduler.ccch_queue(), &[source], 0)
        .unwrap();
    let mut response = vec![RR_PD, 0x27, 0, 1, 5];
    let identity = MobileIdentity::Tmsi(record.tmsi).encode().unwrap();
    response.push(identity.len() as u8);
    response.extend(identity);
    controller
        .receive(source, frame(0xC2, false, &response), 1)
        .unwrap();
    next(&mut tx, source);
    next(&mut tx, source);
    controller
        .receive(source, frame(0x81, false, &[]), 2)
        .unwrap();
    controller
        .receive(source, frame(0x01, false, &[0x83, 8]), 3)
        .unwrap();
    assert_eq!(controller.pending_transfer_requests(), [source]);
    let mut control = ControlPlane::new(&controller.config).unwrap();
    let owner = control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap()
        .assignment()
        .unwrap();
    assert_eq!(owner, source);
    let transfer = control
        .reserve_transfer(source, 0x19, dimrs_l3::ie::ChannelType::TchSingleUser, 4)
        .unwrap();
    controller.prepare_transfer(transfer, 4).unwrap();
    assert!(controller.activate_transfer(transfer, 5).unwrap());
    assert!(!controller.activate_transfer(transfer, 5).unwrap());
    let target = control.activate_transfer(transfer, 5).unwrap();
    controller
        .receive(target, frame(0x00, false, &[0x83, 0x41]), 6)
        .unwrap();
    assert!(controller.poll(7, &[target]).unwrap().is_empty());
    assert!(
        !controller
            .sessions
            .contains_key(&source.channel.channel_identifier)
    );
    assert_eq!(
        controller.sessions[&target.channel.channel_identifier]
            .service_imsi
            .as_deref(),
        Some(imsi)
    );
    assert_eq!(
        controller.ledger.call(call.id).unwrap().state,
        proto::CallState::Ringing as i32
    );
    assert_eq!(
        tx.next(SlotNumber::new(7).unwrap(), 7)
            .unwrap()
            .unwrap()
            .1
            .control_octet(),
        0x81
    );
    controller.ledger.cancel_call(call.id).unwrap();
    controller
        .poll_sms(&scheduler.ccch_queue(), &[target], 8)
        .unwrap();
    tx.next(SlotNumber::new(10).unwrap(), 10).unwrap();
    let first = tx
        .next(SlotNumber::new(13).unwrap(), 13)
        .unwrap()
        .unwrap()
        .1;
    assert_eq!(first.payload(), [3, 0x25, 2, 0x82]);
    assert!(first.more);
    tx.next(SlotNumber::new(16).unwrap(), 16).unwrap();
    controller
        .receive(target, frame(0x81, false, &[]), 17)
        .unwrap();
    let last = tx
        .next(SlotNumber::new(19).unwrap(), 19)
        .unwrap()
        .unwrap()
        .1;
    assert_eq!(last.payload(), [0x90]);
    assert!(!last.more);
    assert_eq!(last.control_octet(), 0x11);
    controller.discontinue("test stop").unwrap();
    assert!(controller.sessions.is_empty());
}

#[test]
fn unacknowledged_post_registration_imei_exhausts_retries_without_registration_failure() {
    let (mut c, mut tx, a) = setup();
    c.config.registration.request_imei = true;
    c.receive(
        a,
        frame(
            0xC2,
            false,
            &request(MobileIdentity::Imsi("316010123456789".into())),
        ),
        0,
    )
    .unwrap();
    next(&mut tx, a);
    DispatchAccept::parse(next(&mut tx, a).payload()).unwrap();
    c.receive(
        a,
        frame(0x01, false, &[wire::MM_PD, wire::US_REGISTRATION_COMPLETE]),
        1,
    )
    .unwrap();
    let mut now = 1;
    for _ in 0..crate::protocol::REGISTRATION_MAX_RETRIES {
        now += c.acknowledgement_slots();
        assert!(c.poll(now, &[a]).unwrap().is_empty());
        tx.next(SlotNumber::new(1).unwrap(), 1).unwrap();
    }
    assert_eq!(state(&c), proto::RegistrationState::Registered);
    assert_eq!(c.poll(now + RELEASE_GRACE_SLOTS, &[a]).unwrap(), [a]);
    assert_eq!(state(&c), proto::RegistrationState::Registered);
}

#[test]
fn interconnect_completes_before_imei_request_and_releases_after_request_timeout() {
    let (mut c, mut tx, a) = setup();
    c.config.registration.request_imei = true;
    let identity = MobileIdentity::Imsi("316010123456789".into())
        .encode()
        .unwrap();
    let mut request = vec![
        wire::MM_PD,
        wire::LOCATION_UPDATE_REQUEST,
        0,
        0x13,
        0xF6,
        0x10,
        0,
        1,
        5,
        identity.len() as u8,
    ];
    request.extend(identity);
    c.receive(a, frame(ECHO_CONTROL, false, &request), 0)
        .unwrap();
    next(&mut tx, a);
    assert_eq!(
        &next(&mut tx, a).payload()[..2],
        &[wire::MM_PD, wire::LOCATION_UPDATE_ACCEPT]
    );
    c.receive(
        a,
        frame(1, false, &[wire::MM_PD, wire::TMSI_REALLOCATION_COMPLETE]),
        1,
    )
    .unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Registered);
    let sent = (0..4).map(|_| next(&mut tx, a)).collect::<Vec<_>>();
    assert!(
        sent.iter()
            .any(|frame| frame.payload() == [wire::MM_PD, wire::IDENTITY_REQUEST, MM_ID_IMEI])
    );
    assert!(!sent.iter().any(
        |frame| frame.payload() == [RR_PD, dimrs_l3::dcch::RR_CHANNEL_RELEASE, RR_CAUSE_NORMAL]
    ));
    let now = 1 + c.completion_slots();
    c.poll(now, &[a]).unwrap();
    let sent = (0..3).map(|_| next(&mut tx, a)).collect::<Vec<_>>();
    assert!(sent.iter().any(
        |frame| frame.payload() == [RR_PD, dimrs_l3::dcch::RR_CHANNEL_RELEASE, RR_CAUSE_NORMAL]
    ));
    assert_eq!(state(&c), proto::RegistrationState::Registered);
}

#[test]
fn only_a_dcch_still_in_request_counts_as_waiting_for_its_assignment() {
    let (mut controller, _, assignment) = setup();
    assert!(controller.in_request(assignment));
    let other = Assignment {
        assigned_at_slot: assignment.assigned_at_slot + 1,
        ..assignment
    };
    assert!(!controller.in_request(other));
    controller
        .sessions
        .get_mut(&assignment.channel.channel_identifier)
        .unwrap()
        .link_confirmed = true;
    assert!(!controller.in_request(assignment));
}

fn connected_call(now: u64) -> (RegistrationController, DedicatedTx, Assignment, i64) {
    const CAPTURE_SECONDS: u16 = 10;
    let (mut controller, mut tx, source) =
        setup_with(|config| config.calls.speech_capture_seconds = CAPTURE_SECONDS);
    let imsi = "316010123450001";
    let Admission::Allowed(record) = controller
        .admit(&MobileIdentity::Imsi(imsi.into()))
        .unwrap()
    else {
        panic!("admission expected")
    };
    let call = controller
        .ledger
        .queue_call(proto::StartCallRequest {
            recipient_imsi: imsi.into(),
            caller_number: "1000".into(),
            request_id: "connected-call".into(),
        })
        .unwrap();
    let scheduler = crate::downlink::DownlinkScheduler::new(&controller.config).unwrap();
    controller
        .poll_sms(&scheduler.ccch_queue(), &[source], 0)
        .unwrap();
    let mut response = vec![RR_PD, 0x27, 0, 1, 5];
    let identity = MobileIdentity::Tmsi(record.tmsi).encode().unwrap();
    response.push(identity.len() as u8);
    response.extend(identity);
    controller
        .receive(source, frame(0xC2, false, &response), 1)
        .unwrap();
    next(&mut tx, source);
    next(&mut tx, source);
    controller
        .receive(source, frame(0x81, false, &[]), 2)
        .unwrap();
    controller
        .receive(source, frame(0x01, false, &[0x83, 8]), 3)
        .unwrap();
    let mut control = ControlPlane::new(&controller.config).unwrap();
    control
        .on_channel_request(
            dimrs_l3::ChannelRequest {
                setup_reason: source.setup_reason,
                random_reference: source.random_reference,
            },
            SlotNumber::new(0).unwrap(),
            0,
            0,
        )
        .unwrap();
    let transfer = control
        .reserve_transfer(source, 0x19, dimrs_l3::ie::ChannelType::TchSingleUser, 4)
        .unwrap();
    controller.prepare_transfer(transfer, 4).unwrap();
    assert!(controller.activate_transfer(transfer, 5).unwrap());
    let target = control.activate_transfer(transfer, 5).unwrap();
    controller
        .receive(target, frame(0x00, false, &[0x83, 7]), now)
        .unwrap();
    assert!(controller.calls.connected(target));
    let session = &controller.sessions[&target.channel.channel_identifier];
    assert!(session.pending.is_some());
    (controller, tx, target, call.id)
}

#[test]
fn an_unacknowledged_message_does_not_end_a_connected_call() {
    let (mut c, _tx, a, call) = connected_call(6);
    let mut now = 6;
    for _ in 0..2 * crate::protocol::REGISTRATION_MAX_RETRIES {
        now += c.acknowledgement_slots();
        assert!(c.poll(now, &[a]).unwrap().is_empty());
    }
    assert!(c.calls.connected(a));
    assert_eq!(
        c.ledger.call(call).unwrap().state,
        proto::CallState::Capturing as i32
    );
}

#[test]
fn a_lost_radio_link_fails_the_call_and_sends_channel_release_before_freeing_the_channel() {
    let (mut c, mut tx, a, call) = connected_call(6);
    tx.next(SlotNumber::new(7).unwrap(), 7).unwrap();
    assert!(c.radio_link_lost(a, 8).unwrap());
    assert!(c.releasing(a));
    assert_eq!(
        c.ledger.call(call).unwrap().state,
        proto::CallState::Failed as i32
    );
    assert_eq!(c.ledger.call(call).unwrap().detail, "Radio link lost");
    let pending = c.sessions[&a.channel.channel_identifier]
        .pending
        .as_ref()
        .unwrap();
    assert!(pending.purpose == Purpose::Release);
    let mut now = 8;
    let mut released = Vec::new();
    for _ in 0..crate::protocol::REGISTRATION_MAX_RETRIES {
        assert!(released.is_empty());
        now += c.acknowledgement_slots();
        released = c.poll(now, &[a]).unwrap();
    }
    assert_eq!(released, [a]);
}

#[test]
fn a_channel_without_a_call_is_not_held_for_release() {
    let (mut c, _tx, a) = setup();
    assert!(!c.radio_link_lost(a, 1).unwrap());
    assert!(!c.releasing(a));
    assert_eq!(c.sessions.len(), 1);
}

#[test]
fn slots_without_samples_do_not_use_up_retries_or_registration_time() {
    let (mut c, _tx, a) = setup();
    let request = request(MobileIdentity::Imsi("316010123456789".into()));
    c.receive(a, frame(ECHO_CONTROL, false, &request), 0)
        .unwrap();
    const BLIND_SLOTS: u64 = 134;
    let timeout = c.acknowledgement_slots();
    c.extend_deadlines(BLIND_SLOTS);
    assert!(c.poll(timeout + BLIND_SLOTS - 1, &[a]).unwrap().is_empty());
    let id = a.channel.channel_identifier;
    assert_eq!(c.sessions[&id].pending.as_ref().unwrap().retries, 0);
    c.receive(a, frame(RECEIVE_READY | 1, false, &[]), BLIND_SLOTS + 1)
        .unwrap();
    c.receive(
        a,
        frame(1, false, &[wire::MM_PD, wire::US_REGISTRATION_COMPLETE]),
        BLIND_SLOTS + 2,
    )
    .unwrap();
    assert_eq!(state(&c), proto::RegistrationState::Registered);
}
