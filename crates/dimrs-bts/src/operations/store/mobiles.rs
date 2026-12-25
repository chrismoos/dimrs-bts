use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row, Transaction, params};

use super::{Store, StoreError, next_offset, proto, validate_directory_query};
use crate::operations::ledger::{Mobile, Seed};
use crate::operations::recent::Recent;
use proto::{IdentityKind, Phone, Registration, RegistrationService, RegistrationState};

const MAX_PHONES: usize = 1000;
const LINK_OPERATOR: i64 = 1;
const LINK_OPERATOR_CLEARED: i64 = 2;
const ACTIVITY_WINDOW_MS: i64 = 15 * 60 * 1_000;

#[derive(Clone, Debug)]
pub(crate) struct MobileRow {
    pub id: i64,
    pub network: String,
    pub identity_kind: i32,
    pub identity: String,
    pub imsi: String,
    pub tmsi: Option<u32>,
    pub individual_id: Option<u32>,
    pub imei: String,
}

fn mobile_row(r: &Row<'_>) -> rusqlite::Result<MobileRow> {
    Ok(MobileRow {
        id: r.get(0)?,
        network: r.get(1)?,
        identity_kind: r.get(2)?,
        identity: r.get(3)?,
        imsi: r.get(4)?,
        tmsi: r.get(5)?,
        individual_id: r.get(6)?,
        imei: r.get(7)?,
    })
}

const MOBILE_COLUMNS: &str = "id,network,identity_kind,identity,imsi,tmsi,individual_id,imei";

/// Finds the phone a decoded identity belongs to, without reading the database.
#[derive(Default)]
pub(crate) struct PhoneIndex {
    rows: HashMap<i64, MobileRow>,
    next_id: i64,
}

impl PhoneIndex {
    pub fn load(store: &Store) -> Result<Self, StoreError> {
        let mut statement = store
            .connection
            .prepare(&format!("SELECT {MOBILE_COLUMNS} FROM mobiles"))?;
        let rows: HashMap<i64, MobileRow> = statement
            .query_map([], mobile_row)?
            .map(|row| row.map(|row| (row.id, row)))
            .collect::<Result<_, _>>()?;
        let next_id = rows.keys().copied().max().unwrap_or(0) + 1;
        Ok(Self { rows, next_id })
    }

    pub fn find(&self, network: &str, kind: IdentityKind, value: &str) -> Option<i64> {
        let numeric = u32::from_str_radix(value, 16).ok();
        let kind_value = kind as i32;
        let mut found = self.rows.values().filter(|row| {
            row.network == network
                && ((row.identity_kind == kind_value && row.identity == value)
                    || (kind == IdentityKind::Imsi && row.imsi == value)
                    || (kind == IdentityKind::Imei && row.imei == value)
                    || (kind == IdentityKind::Tmsi && numeric.is_some() && row.tmsi == numeric)
                    || (kind == IdentityKind::Individual
                        && numeric.is_some()
                        && row.individual_id == numeric))
        });
        let first = found.next()?;
        let prefer_allocated = |row: &MobileRow| row.tmsi.is_some();
        Some(
            std::iter::once(first)
                .chain(found)
                .max_by_key(|row| (prefer_allocated(row), -row.id))
                .expect("one row matched")
                .id,
        )
    }

    pub fn by_individual(&self, network: &str, individual_id: u32) -> Option<i64> {
        self.rows
            .values()
            .find(|row| row.network == network && row.individual_id == Some(individual_id))
            .map(|row| row.id)
    }

    pub fn imsi(&self, id: i64) -> Option<&str> {
        self.rows
            .get(&id)
            .map(|row| row.imsi.as_str())
            .filter(|imsi| !imsi.is_empty())
    }

    /// Adds a phone seen on air that has no allocation.
    pub fn observe(
        &mut self,
        tx: &Transaction<'_>,
        network: &str,
        kind: IdentityKind,
        value: &str,
        now: i64,
    ) -> Result<i64, StoreError> {
        let id = self.next_id;
        let imsi = if kind == IdentityKind::Imsi {
            value
        } else {
            ""
        };
        let imei = if kind == IdentityKind::Imei {
            value
        } else {
            ""
        };
        tx.execute(
            "INSERT INTO mobiles(id,network,identity_kind,identity,imsi,imei,first_unix_ms,last_unix_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,?7)",
            params![id, network, kind as i32, value, imsi, imei, now],
        )?;
        self.next_id += 1;
        self.rows.insert(
            id,
            MobileRow {
                id,
                network: network.into(),
                identity_kind: kind as i32,
                identity: value.into(),
                imsi: imsi.into(),
                tmsi: None,
                individual_id: None,
                imei: imei.into(),
            },
        );
        Ok(id)
    }

    /// Records the IMEI reported by the IMSI phone of a session.
    pub fn set_imei(
        &mut self,
        tx: &Transaction<'_>,
        id: i64,
        imei: &str,
    ) -> Result<(), StoreError> {
        if let Some(row) = self.rows.get_mut(&id)
            && row.imei != imei
        {
            tx.execute("UPDATE mobiles SET imei=?1 WHERE id=?2", params![imei, id])?;
            row.imei = imei.into();
        }
        Ok(())
    }

    /// Stores a handset allocation reported by the cell, merging it with a phone already seen.
    pub fn allocate(
        &mut self,
        tx: &Transaction<'_>,
        mobile: &Mobile,
        now: i64,
    ) -> Result<i64, StoreError> {
        let existing = self
            .rows
            .values()
            .find(|row| {
                row.network == mobile.network
                    && ((row.identity_kind == mobile.identity_kind as i32
                        && row.identity == mobile.identity)
                        || row.individual_id == Some(mobile.individual_id))
            })
            .map(|row| row.id);
        let id = match existing {
            Some(id) => {
                tx.execute(
                    "UPDATE mobiles SET imsi=?1,tmsi=?2,individual_id=?3,imei=CASE WHEN ?4='' THEN imei ELSE ?4 END WHERE id=?5",
                    params![mobile.imsi, mobile.tmsi, mobile.individual_id, mobile.imei, id],
                )?;
                id
            }
            None => {
                let id = self.next_id;
                tx.execute(
                    "INSERT INTO mobiles(id,network,identity_kind,identity,imsi,tmsi,individual_id,imei,first_unix_ms,last_unix_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?9)",
                    params![id, mobile.network, mobile.identity_kind as i32, mobile.identity, mobile.imsi, mobile.tmsi, mobile.individual_id, mobile.imei, now],
                )?;
                self.next_id += 1;
                id
            }
        };
        let imei = if mobile.imei.is_empty() {
            self.rows
                .get(&id)
                .map(|row| row.imei.clone())
                .unwrap_or_default()
        } else {
            mobile.imei.clone()
        };
        self.rows.insert(
            id,
            MobileRow {
                id,
                network: mobile.network.clone(),
                identity_kind: mobile.identity_kind as i32,
                identity: mobile.identity.clone(),
                imsi: mobile.imsi.clone(),
                tmsi: Some(mobile.tmsi),
                individual_id: Some(mobile.individual_id),
                imei,
            },
        );
        Ok(id)
    }
}

/// When and where a phone was last seen, written in batches.
pub(crate) struct Sighting {
    pub unix_ms: i64,
    pub channel: String,
    pub run: String,
    pub session: String,
}

pub(crate) fn touch(
    tx: &Transaction<'_>,
    sightings: &HashMap<i64, Sighting>,
) -> Result<(), StoreError> {
    let mut statement = tx.prepare(
        "UPDATE mobiles SET last_unix_ms=max(last_unix_ms,?1),first_unix_ms=min(first_unix_ms,?1),channel=?2,run_id=?3,session_id=?4 WHERE id=?5",
    )?;
    for (id, sighting) in sightings {
        statement.execute(params![
            sighting.unix_ms,
            sighting.channel,
            sighting.run,
            sighting.session,
            id
        ])?;
    }
    Ok(())
}

fn group_ids(text: &str) -> Vec<u32> {
    text.split(',')
        .filter_map(|group| group.parse().ok())
        .collect()
}

pub(crate) fn save_registration(
    tx: &Transaction<'_>,
    mobile_id: i64,
    record: &Registration,
) -> Result<(), StoreError> {
    let groups = record
        .group_ids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    tx.execute(
        "INSERT INTO registrations(mobile_id,service,state,group_ids,subscriber_id,authenticated,detail,run_id,session_id,unix_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(mobile_id,service) DO UPDATE SET state=excluded.state,group_ids=excluded.group_ids,subscriber_id=excluded.subscriber_id,authenticated=excluded.authenticated,detail=excluded.detail,run_id=excluded.run_id,session_id=excluded.session_id,unix_ms=excluded.unix_ms",
        params![
            mobile_id,
            record.service,
            record.state,
            groups,
            record.subscriber_id,
            record.authenticated,
            record.detail,
            record.run_id,
            record.session_id,
            record.unix_ms
        ],
    )?;
    Ok(())
}

const REGISTRATION_COLUMNS: &str = "r.id,m.identity_kind,m.identity,m.network,m.imsi,COALESCE(m.tmsi,0),COALESCE(m.individual_id,0),r.group_ids,r.subscriber_id,r.service,r.state,r.run_id,r.session_id,r.unix_ms,r.detail,r.authenticated";

fn registration_row(r: &Row<'_>) -> rusqlite::Result<Registration> {
    Ok(Registration {
        id: r.get(0)?,
        identity_kind: r.get(1)?,
        identity: r.get(2)?,
        network: r.get(3)?,
        imsi: r.get(4)?,
        tmsi: r.get(5)?,
        individual_id: r.get(6)?,
        group_ids: group_ids(&r.get::<_, String>(7)?),
        subscriber_id: r.get(8)?,
        service: r.get(9)?,
        state: r.get(10)?,
        run_id: r.get(11)?,
        session_id: r.get(12)?,
        unix_ms: r.get(13)?,
        detail: r.get(14)?,
        authenticated: r.get(15)?,
    })
}

impl Store {
    pub(crate) fn registrations(&self) -> Result<Vec<Registration>, StoreError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {REGISTRATION_COLUMNS} FROM registrations r JOIN mobiles m ON m.id=r.mobile_id ORDER BY r.unix_ms DESC,r.id DESC LIMIT 1000"
        ))?;
        Ok(statement
            .query_map([], registration_row)?
            .collect::<Result<_, _>>()?)
    }

    pub(crate) fn dispatch_members(
        &self,
        network: &str,
        group_id: u32,
    ) -> Result<Vec<u32>, StoreError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {REGISTRATION_COLUMNS} FROM registrations r JOIN mobiles m ON m.id=r.mobile_id WHERE m.network=?1 AND r.service=?2 AND r.state=?3"
        ))?;
        let mut members: Vec<u32> = statement
            .query_map(
                params![
                    network,
                    RegistrationService::Dispatch as i32,
                    RegistrationState::Registered as i32
                ],
                registration_row,
            )?
            .filter_map(Result::ok)
            .filter(|record| record.group_ids.contains(&group_id))
            .map(|record| record.individual_id)
            .collect();
        members.sort_unstable();
        members.dedup();
        Ok(members)
    }

    pub(crate) fn individual_allocated(
        &self,
        network: &str,
        individual_id: u32,
    ) -> Result<bool, StoreError> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM mobiles WHERE network=?1 AND individual_id=?2)",
            params![network, individual_id],
            |row| row.get(0),
        )?)
    }

    /// The network of the only allocation that holds the IMSI.
    pub(crate) fn unique_network(&self, imsi: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT min(network) FROM mobiles WHERE imsi=?1 AND tmsi IS NOT NULL HAVING count(DISTINCT network)=1",
                [imsi],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    }

    /// What a starting cell needs to admit handsets and deliver queued SMS.
    pub(crate) fn seed(&self, network: &str) -> Result<Seed, StoreError> {
        let mut seed = Seed {
            subscribers: self.subscribers()?,
            ..Default::default()
        };
        let mut statement = self.connection.prepare(
            "SELECT network,identity_kind,identity,imsi,tmsi,individual_id,imei FROM mobiles WHERE network=?1 AND tmsi IS NOT NULL ORDER BY last_unix_ms,id",
        )?;
        seed.mobiles = statement
            .query_map([network], |r| {
                Ok(Mobile {
                    network: r.get(0)?,
                    identity_kind: IdentityKind::try_from(r.get::<_, i32>(1)?)
                        .unwrap_or(IdentityKind::Opaque),
                    identity: r.get(2)?,
                    imsi: r.get(3)?,
                    tmsi: r.get(4)?,
                    individual_id: r.get(5)?,
                    imei: r.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let mut statement = self.connection.prepare(&format!(
            "SELECT {REGISTRATION_COLUMNS} FROM registrations r JOIN mobiles m ON m.id=r.mobile_id WHERE m.network=?1"
        ))?;
        seed.registrations = statement
            .query_map([network], registration_row)?
            .collect::<Result<_, _>>()?;
        seed.sms = self.pending_air_sms(network, &Default::default())?;
        Ok(seed)
    }

    fn phone_rows(&self, condition: &str, value: Option<i64>) -> Result<Vec<Phone>, StoreError> {
        let sql = format!(
            "SELECT m.id,m.run_id,m.session_id,m.identity,m.identity_kind,s.id,m.subscriber_link,m.first_unix_ms,m.last_unix_ms,m.channel,COALESCE(s.deleted,0),COALESCE(s.name,''),COALESCE(s.phone_number,''),m.imei,m.imsi FROM mobiles m LEFT JOIN subscribers s ON s.id=CASE m.subscriber_link WHEN {LINK_OPERATOR} THEN m.subscriber_id WHEN {LINK_OPERATOR_CLEARED} THEN NULL ELSE (SELECT x.id FROM subscribers x WHERE (x.identity_kind=m.identity_kind AND x.identity=m.identity) OR (x.identity_kind={imsi} AND m.imsi<>'' AND x.identity=m.imsi) OR (x.identity_kind={imei} AND m.imei<>'' AND x.identity=m.imei) ORDER BY x.deleted,x.id DESC LIMIT 1) END WHERE {condition} ORDER BY m.last_unix_ms DESC,m.id DESC LIMIT {MAX_PHONES}",
            imsi = IdentityKind::Imsi as i32,
            imei = IdentityKind::Imei as i32,
        );
        let mut statement = self.connection.prepare(&sql)?;
        let map = |r: &Row<'_>| {
            let link: i64 = r.get(6)?;
            let imei: String = r.get(13)?;
            Ok(Phone {
                id: r.get(0)?,
                run_id: r.get(1)?,
                session_id: r.get(2)?,
                identity: r.get(3)?,
                identity_kind: r.get(4)?,
                subscriber_id: r.get(5)?,
                association_evidence: match link {
                    LINK_OPERATOR => "operator linked",
                    LINK_OPERATOR_CLEARED => "operator unlinked",
                    _ => "decoded identity with scoped session evidence",
                }
                .into(),
                first_unix_ms: r.get(7)?,
                last_unix_ms: r.get(8)?,
                channel: r.get(9)?,
                subscriber_deleted: r.get(10)?,
                subscriber_name: r.get(11)?,
                subscriber_phone_number: r.get(12)?,
                imeis: if imei.is_empty() {
                    Vec::new()
                } else {
                    vec![imei]
                },
                imsi: r.get(14)?,
                messages: 0,
            })
        };
        let rows: rusqlite::Result<Vec<Phone>> = match value {
            Some(value) => statement.query_map([value], map)?.collect(),
            None => statement.query_map([], map)?.collect(),
        };
        Ok(rows?)
    }

    pub(crate) fn phones(&self, recent: &Recent) -> Result<Vec<Phone>, StoreError> {
        let mut phones = self.phone_rows("1", None)?;
        for phone in &mut phones {
            phone.messages = recent.phone_messages(phone.id);
        }
        Ok(phones)
    }

    pub(crate) fn phone(&self, id: i64, recent: &Recent) -> Result<Phone, StoreError> {
        let mut phone = self
            .phone_rows("m.id=?1", Some(id))?
            .pop()
            .ok_or(StoreError::NotFound)?;
        phone.messages = recent.phone_messages(phone.id);
        Ok(phone)
    }

    pub(crate) fn phone_page(
        &self,
        q: &proto::DirectoryQuery,
        cell: &proto::Snapshot,
        recent: &Recent,
    ) -> Result<proto::PhoneList, StoreError> {
        validate_directory_query(q)?;
        let activity = proto::PhoneActivity::try_from(q.phone_activity)
            .map_err(|_| StoreError::Invalid("Unknown phone activity filter"))?;
        let mut phones = self.phones(recent)?;
        if q.limit == 0 {
            if activity != proto::PhoneActivity::Unspecified {
                return Err(StoreError::Invalid(
                    "Phone activity filters require a page limit",
                ));
            }
            return Ok(proto::PhoneList {
                total_matches: phones.len() as u64,
                phones,
                next_offset: None,
            });
        }
        let since = (cell.lifecycle == proto::Lifecycle::Running as i32)
            .then(|| cell.unix_ms.saturating_sub(ACTIVITY_WINDOW_MS));
        let text = q.text.to_lowercase();
        phones.retain(|phone| {
            let searchable = format!(
                "{} {} {} {} {}",
                phone.identity,
                phone.subscriber_name,
                phone.subscriber_phone_number,
                phone.imsi,
                phone.imeis.join(" ")
            )
            .to_lowercase();
            let active = since.is_some_and(|since| {
                recent
                    .last_uplink(phone.id, &cell.run_id)
                    .is_some_and(|seen| seen >= since)
            });
            (text.is_empty() || searchable.contains(&text))
                && match activity {
                    proto::PhoneActivity::Active => active,
                    proto::PhoneActivity::Inactive => !active,
                    proto::PhoneActivity::Unspecified => true,
                }
        });
        let total = phones.len() as i64;
        let phones = phones
            .into_iter()
            .skip(q.offset as usize)
            .take(q.limit as usize)
            .collect();
        Ok(proto::PhoneList {
            next_offset: next_offset(q, total),
            phones,
            total_matches: total as u64,
        })
    }

    pub(crate) fn link_phone(
        &mut self,
        phone_id: i64,
        subscriber_id: Option<i64>,
        recent: &Recent,
    ) -> Result<Phone, StoreError> {
        if let Some(id) = subscriber_id {
            let exists: bool = self.connection.query_row(
                "SELECT EXISTS(SELECT 1 FROM subscribers WHERE id=?1 AND deleted=0)",
                [id],
                |r| r.get(0),
            )?;
            if !exists {
                return Err(StoreError::NotFound);
            }
        }
        let changed = self.connection.execute(
            "UPDATE mobiles SET subscriber_id=?1,subscriber_link=?2 WHERE id=?3",
            params![
                subscriber_id,
                if subscriber_id.is_some() {
                    LINK_OPERATOR
                } else {
                    LINK_OPERATOR_CLEARED
                },
                phone_id
            ],
        )?;
        if changed == 0 {
            return Err(StoreError::NotFound);
        }
        self.phone(phone_id, recent)
    }
}
