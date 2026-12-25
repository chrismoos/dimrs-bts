use std::path::{Path, PathBuf};

use super::*;
use crate::operations::ledger::{Mobile, RecordIds};
use crate::operations::recent::Recent;
use proto::{CallState, Registration, RegistrationService, RegistrationState};

fn directory(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("iden-{name}-{}", super::super::unix_nanos()))
}

fn record(identity: &str) -> proto::SubscriberWrite {
    proto::SubscriberWrite {
        name: "Handset".into(),
        identity_kind: IdentityKind::Tmsi as i32,
        identity: identity.into(),
        enabled: true,
        ..Default::default()
    }
}

fn mobile(imsi: &str, tmsi: u32, individual_id: u32) -> Mobile {
    Mobile {
        network: "316-01".into(),
        identity_kind: IdentityKind::Imsi,
        identity: imsi.into(),
        imsi: imsi.into(),
        tmsi,
        individual_id,
        imei: String::new(),
    }
}

fn allocate(store: &mut Store, imsi: &str) {
    let mut index = mobiles::PhoneIndex::load(store).unwrap();
    store
        .transaction(|tx| index.allocate(tx, &mobile(imsi, 9, 5), 1))
        .unwrap();
}

#[test]
fn a_second_process_cannot_open_a_database_in_use() {
    let directory = directory("lock");
    let path = directory.join("state.sqlite");
    let store = Store::open(&path).unwrap();
    assert!(matches!(
        Store::open(&path),
        Err(StoreError::Configuration(_))
    ));
    drop(store);
    drop(Store::open(&path).unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            DATABASE_MODE
        );
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_database_with_an_unsupported_schema_is_refused_and_left_unchanged() {
    let directory = directory("unsupported-schema");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("state.sqlite");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch("CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY)")
        .unwrap();
    drop(connection);
    let Err(StoreError::Configuration(message)) = Store::open(&path) else {
        panic!("an unsupported database must be refused");
    };
    assert!(message.contains("Move it aside"));
    let connection = Connection::open(&path).unwrap();
    let version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, 0);
    drop(connection);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_reader_sees_commits_from_the_writer() {
    let directory = directory("reader");
    let path = directory.join("state.sqlite");
    let mut store = Store::open(&path).unwrap();
    let reader = Store::reader(&path).unwrap().unwrap();
    let before = reader.revision().unwrap();
    store.write_subscriber(record("40CF91C9")).unwrap();
    assert_eq!(reader.subscribers().unwrap().len(), 1);
    assert_ne!(reader.revision().unwrap(), before);
    assert!(Store::reader(Path::new(":memory:")).unwrap().is_none());
    drop((store, reader));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn allocations_and_registrations_written_by_operations_seed_the_next_run() {
    let directory = directory("seed");
    let path = directory.join("state.sqlite");
    let mut store = Store::open(&path).unwrap();
    let mut index = mobiles::PhoneIndex::load(&store).unwrap();
    let allocated = mobile("316010123450001", 0x40CF91C9, 0x0005);
    let registration = Registration {
        network: allocated.network.clone(),
        imsi: allocated.imsi.clone(),
        tmsi: allocated.tmsi,
        individual_id: allocated.individual_id,
        group_ids: vec![1, 2],
        service: RegistrationService::Dispatch as i32,
        state: RegistrationState::Registered as i32,
        ..Default::default()
    };
    store
        .transaction(|tx| {
            let id = index.allocate(tx, &allocated, 1)?;
            mobiles::save_registration(tx, id, &registration)
        })
        .unwrap();
    drop(store);
    let store = Store::open(&path).unwrap();
    let seed = store.seed("316-01").unwrap();
    assert_eq!(seed.mobiles.len(), 1);
    assert_eq!(seed.mobiles[0].tmsi, allocated.tmsi);
    assert_eq!(seed.registrations.len(), 1);
    assert_eq!(seed.registrations[0].group_ids, [1, 2]);
    assert_eq!(store.dispatch_members("316-01", 2).unwrap().len(), 1);
    assert!(store.individual_allocated("316-01", 0x0005).unwrap());
    assert!(store.seed("316-02").unwrap().mobiles.is_empty());
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_sighting_and_an_allocation_of_the_same_imsi_are_one_phone() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    let mut index = mobiles::PhoneIndex::load(&store).unwrap();
    let seen = store
        .transaction(|tx| index.observe(tx, "316-01", IdentityKind::Imsi, "316010123450001", 1))
        .unwrap();
    let allocated = store
        .transaction(|tx| index.allocate(tx, &mobile("316010123450001", 9, 5), 2))
        .unwrap();
    assert_eq!(seen, allocated);
    assert_eq!(
        index.find("316-01", IdentityKind::Tmsi, "00000009"),
        Some(seen)
    );
    let phones = store.phones(&Recent::default()).unwrap();
    assert_eq!(phones.len(), 1);
}

#[test]
fn calls_left_open_by_a_crash_are_failed_when_the_database_opens() {
    let directory = directory("crash");
    let path = directory.join("state.sqlite");
    let mut store = Store::open(&path).unwrap();
    allocate(&mut store, "316010123450001");
    let ids = RecordIds::starting_at(store.next_record_id().unwrap());
    let request = proto::StartCallRequest {
        recipient_imsi: "316010123450001".into(),
        caller_number: "1000".into(),
        request_id: "crash".into(),
    };
    let (call, new) = store.queue_call(request.clone(), &ids).unwrap();
    assert!(new);
    let (again, new) = store.queue_call(request.clone(), &ids).unwrap();
    assert!(!new);
    assert_eq!(again, call);
    let changed = proto::StartCallRequest {
        caller_number: "1001".into(),
        ..request
    };
    assert!(matches!(
        store.queue_call(changed, &ids),
        Err(StoreError::Conflict)
    ));
    drop(store);
    let store = Store::open(&path).unwrap();
    assert_eq!(store.call(call.id).unwrap().state, CallState::Failed as i32);
    assert!(store.next_record_id().unwrap() > call.id);
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn subscriber_numbers_persist_and_route_edits() {
    let directory = directory("subscriber-numbers");
    let path = directory.join("state.sqlite");
    let mut store = Store::open(&path).unwrap();
    let mut write = proto::SubscriberWrite {
        name: "Existing".into(),
        identity_kind: IdentityKind::Imsi as i32,
        identity: "316010123450001".into(),
        enabled: true,
        phone_number: " +12025550123 ".into(),
        ..Default::default()
    };
    let saved = store.write_subscriber(write.clone()).unwrap();
    assert_eq!(saved.phone_number, "+12025550123");
    assert_eq!(
        store.imsi_for_number("12025550123").unwrap().as_deref(),
        Some("316010123450001")
    );
    drop(store);
    let mut store = Store::open(&path).unwrap();
    let mut duplicate = proto::SubscriberWrite {
        name: "Other".into(),
        identity_kind: IdentityKind::Imsi as i32,
        identity: "316010123450003".into(),
        enabled: true,
        phone_number: "12025550123".into(),
        ..Default::default()
    };
    assert!(matches!(
        store.write_subscriber(duplicate.clone()),
        Err(StoreError::Conflict)
    ));
    write.id = saved.id;
    write.expected_revision = saved.revision;
    write.phone_number = "1001".into();
    let saved = store.write_subscriber(write.clone()).unwrap();
    assert!(store.imsi_for_number("12025550123").unwrap().is_none());
    assert_eq!(
        store.imsi_for_number("+1001").unwrap().as_deref(),
        Some("316010123450001")
    );
    write.expected_revision = saved.revision;
    write.phone_number.clear();
    store.write_subscriber(write).unwrap();
    assert!(store.imsi_for_number("1001").unwrap().is_none());
    duplicate.phone_number = "1001".into();
    let other = store.write_subscriber(duplicate).unwrap();
    store.delete_subscriber(other.id, other.revision).unwrap();
    assert!(store.imsi_for_number("1001").unwrap().is_none());
    drop(store);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn subscriber_number_rejects_malformed_values_and_unroutable_owners() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    let mut write = proto::SubscriberWrite {
        name: "Handset".into(),
        identity_kind: IdentityKind::Imsi as i32,
        identity: "316010123450001".into(),
        enabled: true,
        ..Default::default()
    };
    for number in ["+", "1+2", "12 34", "abc", "123456789012345678901"] {
        write.phone_number = number.into();
        assert!(matches!(
            store.write_subscriber(write.clone()),
            Err(StoreError::Invalid(_))
        ));
    }
    write.phone_number = "1001".into();
    write.identity_kind = IdentityKind::Tmsi as i32;
    write.identity = "40CF91C9".into();
    assert!(matches!(
        store.write_subscriber(write),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn subscriber_pages_list_newest_first_and_search_on_the_server() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    for index in 0..5 {
        let mut write = record(&format!("40CF91C{index}"));
        write.name = format!("Handset {index}");
        store.write_subscriber(write).unwrap();
    }
    let query = |limit, offset, text: &str| proto::DirectoryQuery {
        limit,
        offset,
        text: text.into(),
        ..Default::default()
    };
    let names = |page: &proto::SubscriberList| {
        page.subscribers
            .iter()
            .map(|s| s.name.clone())
            .collect::<Vec<_>>()
    };
    let first = store.subscriber_page(&query(2, 0, "")).unwrap();
    assert_eq!(names(&first), ["Handset 4", "Handset 3"]);
    assert_eq!((first.next_offset, first.total_matches), (Some(2), 5));
    let last = store.subscriber_page(&query(2, 4, "")).unwrap();
    assert_eq!(names(&last), ["Handset 0"]);
    assert_eq!(last.next_offset, None);
    let found = store.subscriber_page(&query(2, 0, "handset 1")).unwrap();
    assert_eq!(
        (names(&found), found.total_matches),
        (vec!["Handset 1".to_string()], 1)
    );
    assert_eq!(
        store
            .subscriber_page(&query(0, 0, ""))
            .unwrap()
            .subscribers
            .len(),
        5
    );
    assert!(
        store
            .subscriber_page(&query(MAX_PAGE_SIZE + 1, 0, ""))
            .is_err()
    );
}

#[test]
fn subscriber_versions_uniqueness_and_tombstones_preserve_phone_links() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    let first = store.write_subscriber(record("0xabcdef10")).unwrap();
    assert_eq!(first.identity, "ABCDEF10");
    assert!(matches!(
        store.write_subscriber(record("ABCDEF10")),
        Err(StoreError::Conflict)
    ));
    let mut update = record("ABCDEF10");
    update.id = first.id;
    update.expected_revision = first.revision;
    update.name = "Renamed".into();
    let saved = store.write_subscriber(update.clone()).unwrap();
    assert_eq!(saved.revision, 2);
    assert!(matches!(
        store.write_subscriber(update),
        Err(StoreError::Conflict)
    ));
    let mut index = mobiles::PhoneIndex::load(&store).unwrap();
    store
        .transaction(|tx| index.observe(tx, "316-01", IdentityKind::Tmsi, "ABCDEF10", 1))
        .unwrap();
    let recent = Recent::default();
    let phone = store.phones(&recent).unwrap().remove(0);
    assert_eq!(phone.subscriber_id, Some(first.id));
    assert!(matches!(
        store.delete_subscriber(first.id, first.revision),
        Err(StoreError::Conflict)
    ));
    store.delete_subscriber(first.id, saved.revision).unwrap();
    assert!(store.subscribers().unwrap().is_empty());
    let phone = store.phones(&recent).unwrap().remove(0);
    assert!(phone.subscriber_deleted);
    assert_eq!(phone.subscriber_name, "Renamed");
    assert!(store.write_subscriber(record("ABCDEF10")).is_ok());
}
