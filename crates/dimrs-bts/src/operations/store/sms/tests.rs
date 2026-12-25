use std::collections::HashSet;
use std::path::PathBuf;

use super::*;
use crate::operations::ledger::delivery_payload;

const NETWORK: &str = "316-01";
const RECIPIENT: &str = "316010123450001";

fn store() -> (Store, PathBuf) {
    let path = std::env::temp_dir()
        .join(format!("iden-sms-{}", super::super::super::unix_nanos()))
        .join("state.sqlite");
    (Store::open(&path).unwrap(), path)
}

fn recipient(store: &mut Store) {
    store
        .write_subscriber(proto::SubscriberWrite {
            name: "Recipient".into(),
            identity: RECIPIENT.into(),
            identity_kind: proto::IdentityKind::Imsi as i32,
            enabled: true,
            phone_number: "1000".into(),
            ..Default::default()
        })
        .unwrap();
}

fn message(text: &str) -> MessageBody {
    let (data_coding, text) = smpp_core::text::encode(text).unwrap();
    MessageBody {
        source: Address::unknown("2000"),
        destination: Address::unknown("1000"),
        text,
        data_coding,
        user_message_reference: Some(9),
        registered_delivery: smpp_core::REGISTERED_DELIVERY_RECEIPT,
        ..Default::default()
    }
}

fn submission(text: &str, recipient_imsi: Option<&str>, pdu: Vec<u8>) -> Submission {
    Submission {
        imsi: RECIPIENT.into(),
        network: NETWORK.into(),
        run: "run".into(),
        session: "session".into(),
        pdu,
        sender: "1000".into(),
        destination: "2000".into(),
        recipient_imsi: recipient_imsi.map(Into::into),
        text: text.into(),
        rp_cause: None,
        detail: String::new(),
        concatenation: None,
        coding: 0,
        unix_ms: super::super::super::unix_ms(),
    }
}

fn status(store: &mut Store, id: i64, state: SmsState) {
    store
        .transaction(|tx| apply_status(tx, id, "run", state, "test", 1, 0, 0, 1))
        .unwrap();
}

fn rows(store: &Store, sql: &str) -> i64 {
    store.connection.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn console_requests_are_idempotent_and_reach_the_cell_once() {
    let (mut store, path) = store();
    let mut index = super::super::mobiles::PhoneIndex::load(&store).unwrap();
    let mobile = crate::operations::ledger::Mobile {
        network: NETWORK.into(),
        identity_kind: proto::IdentityKind::Imsi,
        identity: RECIPIENT.into(),
        imsi: RECIPIENT.into(),
        tmsi: 9,
        individual_id: 5,
        imei: String::new(),
    };
    store
        .transaction(|tx| index.allocate(tx, &mobile, 1))
        .unwrap();
    let request = proto::SendSmsRequest {
        recipient_imsi: RECIPIENT.into(),
        sender: "1000".into(),
        text: "hello".into(),
        request_id: "console".into(),
    };
    let queued = store.queue_sms(request.clone()).unwrap();
    assert_eq!(store.queue_sms(request.clone()).unwrap().id, queued.id);
    assert!(matches!(
        store.queue_sms(proto::SendSmsRequest {
            text: "changed".into(),
            ..request
        }),
        Err(StoreError::Conflict)
    ));
    drop(store);
    let store = Store::open(&path).unwrap();
    let jobs = store
        .pending_air_sms(&queued.network, &HashSet::new())
        .unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].message.text, "hello");
    assert!(
        store
            .pending_air_sms(&queued.network, &HashSet::from([queued.id]))
            .unwrap()
            .is_empty()
    );
    drop(store);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn hub_text_is_queued_for_the_handset_and_its_receipt_follows_delivery() {
    let (mut store, path) = store();
    recipient(&mut store);
    let text = "Hello 世界 ".repeat(40);
    let body = message(&text);
    let remote = store.receive_hub_sms(NETWORK, "peer", &body).unwrap();
    assert_eq!(
        remote,
        store.receive_hub_sms(NETWORK, "peer", &body).unwrap()
    );
    let messages = store.sms_messages().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].text, text);
    assert_eq!(messages[0].network, NETWORK);
    let id = messages[0].id;
    let (_, first) = delivery_payload(&messages[0], 0, None).unwrap();
    let (_, second) = delivery_payload(&messages[0], 1, None).unwrap();
    assert_ne!(first, second);
    drop(store);
    let mut store = Store::open(&path).unwrap();
    assert_eq!(
        store.pending_air_sms(NETWORK, &HashSet::new()).unwrap()[0]
            .message
            .id,
        id
    );
    store.queue_hub_reports(NETWORK).unwrap();
    assert!(store.next_hub_sms(NETWORK, true).unwrap().is_none());
    status(&mut store, id, SmsState::Delivered);
    store.queue_hub_reports(NETWORK).unwrap();
    store.queue_hub_reports(NETWORK).unwrap();
    let receipt = store.next_hub_sms(NETWORK, true).unwrap().unwrap();
    assert!(receipt.body.is_delivery_receipt());
    assert_eq!(
        receipt.body.receipted_message_id.as_deref(),
        Some(remote.as_str())
    );
    assert_eq!(receipt.body.message_state, Some(SMPP_DELIVERED));
    assert!(store.next_hub_sms(NETWORK, false).unwrap().is_none());
    assert_eq!(
        rows(
            &store,
            "SELECT count(*) FROM sms WHERE request_id LIKE 'hub-receipt:%'"
        ),
        1
    );
    drop(store);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn sar_parts_are_durable_deduplicated_and_each_receipt_uses_its_submit_id() {
    let (mut store, path) = store();
    recipient(&mut store);
    let mut first = message("世界");
    first.sar_reference = Some(77);
    first.sar_total = Some(2);
    first.sar_sequence = Some(1);
    let first_id = store.receive_hub_sms(NETWORK, "peer", &first).unwrap();
    assert_eq!(
        first_id,
        store.receive_hub_sms(NETWORK, "peer", &first).unwrap()
    );
    assert!(store.sms_messages().unwrap().is_empty());
    drop(store);
    let mut store = Store::open(&path).unwrap();
    let mut last = message(" hello");
    last.sar_reference = Some(77);
    last.sar_total = Some(2);
    last.sar_sequence = Some(2);
    last.data_coding = first.data_coding;
    last.text = " hello".encode_utf16().flat_map(u16::to_be_bytes).collect();
    let last_id = store.receive_hub_sms(NETWORK, "peer", &last).unwrap();
    let messages = store.sms_messages().unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].text, "世界 hello");
    assert_eq!(
        last_id,
        store.receive_hub_sms(NETWORK, "peer", &last).unwrap()
    );
    status(&mut store, messages[0].id, SmsState::Delivered);
    store.queue_hub_reports(NETWORK).unwrap();
    let mut receipts = Vec::new();
    while let Some(job) = store.next_hub_sms(NETWORK, true).unwrap() {
        receipts.push(job.body.receipted_message_id.clone().unwrap());
        store
            .hub_sms_result(job.id, smpp_core::CommandStatus::Ok, "")
            .unwrap();
    }
    receipts.sort();
    let mut expected = vec![first_id, last_id];
    expected.sort();
    assert_eq!(receipts, expected);
    drop(store);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn outbound_messages_retry_after_restart_and_unknown_destinations_never_ack() {
    let (mut store, path) = store();
    assert!(
        store
            .receive_hub_sms(NETWORK, "peer", &message("hello"))
            .is_err()
    );
    let id = store
        .transaction(|tx| apply_submission(tx, &submission("hello 世界", None, vec![0])))
        .unwrap();
    let job = store.next_hub_sms(NETWORK, true).unwrap().unwrap();
    assert_eq!(job.id, id);
    assert_eq!(smpp_core::text::decode(&job.body).unwrap(), "hello 世界");
    store.hub_sms_sending(id).unwrap();
    assert!(store.next_hub_sms(NETWORK, true).unwrap().is_none());
    drop(store);
    let mut store = Store::open(&path).unwrap();
    store.recover_hub_sms(NETWORK).unwrap();
    assert_eq!(store.next_hub_sms(NETWORK, true).unwrap().unwrap().id, id);
    store
        .hub_sms_result(id, smpp_core::CommandStatus::Ok, "remote-1")
        .unwrap();
    assert!(store.next_hub_sms(NETWORK, true).unwrap().is_none());
    assert_eq!(store.incoming_sms_message(id).unwrap().text, "hello 世界");
    drop(store);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn handset_report_preserves_submit_reference_for_text_and_tlv_receipts() {
    use dimrs_l3::sms as wire;
    let (mut store, path) = store();
    recipient(&mut store);
    let tpdu = [
        1 | TP_STATUS_REQUEST,
        7,
        4,
        0x81,
        0x00,
        0x20,
        0x1f,
        0xf7,
        2,
        b'o',
        b'k',
    ];
    let mut rp = vec![wire::RP_DATA_MS, 7, 0, 0, tpdu.len() as u8];
    rp.extend(tpdu);
    let raw = wire::cp_data(wire::PD, &rp).unwrap();
    let job = store
        .transaction(|tx| apply_submission(tx, &submission("ok", None, raw)))
        .unwrap();
    store
        .hub_sms_result(job, smpp_core::CommandStatus::Ok, "remote")
        .unwrap();
    let receipt = MessageBody {
        source: Address::unknown("2000"),
        destination: Address::unknown("1000"),
        esm_class: smpp_core::esm_class::DELIVERY_RECEIPT,
        receipted_message_id: Some("remote".into()),
        message_state: Some(SMPP_DELIVERED),
        ..Default::default()
    };
    let mut text_receipt = MessageBody {
        receipted_message_id: None,
        message_state: None,
        data_coding: smpp_core::text::IA5,
        text: b"id:remote sub:001 dlvrd:001 stat:DELIVRD err:000 text:ok".to_vec(),
        ..receipt.clone()
    };
    text_receipt.source.digits = "9999".into();
    assert!(
        store
            .receive_hub_sms(NETWORK, "peer", &text_receipt)
            .is_err()
    );
    text_receipt.source.digits = "2000".into();
    store
        .receive_hub_sms(NETWORK, "peer", &text_receipt)
        .unwrap();
    store.receive_hub_sms(NETWORK, "peer", &receipt).unwrap();
    store.transaction(queue_handset_reports).unwrap();
    store.transaction(queue_handset_reports).unwrap();
    let reports = store.pending_air_sms(NETWORK, &HashSet::new()).unwrap();
    assert_eq!(reports.len(), 1);
    let (_, payload) = delivery_payload(
        &reports[0].message,
        reports[0].part_index,
        reports[0].report_tpdu.as_deref(),
    )
    .unwrap();
    assert!(
        matches!(wire::parse(&payload).unwrap(), wire::CpMessage::Data { rp: wire::RpMessage::StatusReport { report, .. }, .. } if report.message_reference == 7 && report.status == TP_STATUS_DELIVERED)
    );
    drop(store);
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn handset_segments_join_into_one_message_and_conflicts_fail_the_segment() {
    let mut store = Store::open(std::path::Path::new(":memory:")).unwrap();
    let part = |part: u8, text: &str| Submission {
        concatenation: Some(Concatenation {
            reference: 5,
            width: CONCATENATION_8_BITS,
            total: 2,
            sequence: part,
        }),
        ..submission(text, Some(RECIPIENT), vec![0])
    };
    let first = store
        .transaction(|tx| apply_submission(tx, &part(1, "hello ")))
        .unwrap();
    let conflict = store
        .transaction(|tx| apply_submission(tx, &part(1, "other ")))
        .unwrap();
    let last = store
        .transaction(|tx| apply_submission(tx, &part(2, "world")))
        .unwrap();
    let joined = store.incoming_sms_message(first).unwrap().forwarded_sms_id;
    assert!(joined.is_some());
    assert_eq!(
        store.incoming_sms_message(last).unwrap().forwarded_sms_id,
        joined
    );
    assert_eq!(
        store.sms_message(joined.unwrap()).unwrap().text,
        "hello world"
    );
    assert_eq!(
        rows(
            &store,
            &format!("SELECT state FROM sms WHERE id={conflict}")
        ),
        SmsState::Failed as i64
    );
}
