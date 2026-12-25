pub(crate) mod calls;
pub(crate) mod mobiles;
mod records;
pub(crate) mod sms;

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};
use thiserror::Error;

use super::proto::{self, Capture, IdentityKind, Subscriber};

const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_MOBILE_ID_DIGITS: usize = 15;
pub(crate) const MAX_FILTER_BYTES: usize = 512;
const MAX_INDIVIDUAL_ID: u32 = 0xFF_FFFF;
const MAX_NAME_BYTES: usize = 128;
const MAX_NOTES_BYTES: usize = 4096;
pub(crate) const MAX_PAGE_SIZE: u32 = 200;
const SCHEMA: &str = include_str!("../../../../migrations/001_schema.sql");
/// `PRAGMA user_version` of a database with the current schema. Later schema changes append to
/// `MIGRATIONS` and raise it.
const SCHEMA_VERSION: u32 = 1;
const MIGRATIONS: &[&str] = &[];
#[cfg(unix)]
const DATABASE_MODE: u32 = 0o600;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("configuration: {0}")]
    Configuration(String),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("record not found")]
    NotFound,
    #[error("The record changed or conflicts with an existing record. Reload and retry")]
    Conflict,
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Decode(#[from] prost::DecodeError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub(crate) struct Store {
    connection: Connection,
    _lock: Option<File>,
}

fn lock_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

fn configure(connection: &mut Connection) -> Result<(), StoreError> {
    connection.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
    connection.set_transaction_behavior(rusqlite::TransactionBehavior::Immediate);
    Ok(())
}

impl Store {
    /// Opens the state database for writing. One process at a time may hold it: a second open
    /// fails while the first process holds its lock file.
    pub(crate) fn open(path: &Path) -> Result<Self, StoreError> {
        let memory = path.as_os_str() == ":memory:";
        let lock = if memory {
            None
        } else {
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)?;
            }
            let lock = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(lock_path(path))?;
            lock.try_lock().map_err(|_| {
                StoreError::Configuration(format!(
                    "{} is in use by another dimrs-bts process",
                    path.display()
                ))
            })?;
            Some(lock)
        };
        let mut connection = Connection::open(path)?;
        configure(&mut connection)?;
        #[cfg(unix)]
        if !memory {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(DATABASE_MODE))?;
        }
        // Under WAL, NORMAL keeps the database consistent after a crash. A power loss can
        // drop the last few commits.
        connection.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;",
        )?;
        let tx = connection.transaction()?;
        let version: u32 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version == 0 {
            let tables: i64 = tx.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type='table'",
                [],
                |row| row.get(0),
            )?;
            if tables > 0 {
                return Err(StoreError::Configuration(format!(
                    "{} has an unsupported schema. Move it aside to start with an empty database",
                    path.display()
                )));
            }
            tx.execute_batch(SCHEMA)?;
        } else if version > SCHEMA_VERSION + MIGRATIONS.len() as u32 {
            return Err(StoreError::Configuration(format!(
                "{} was written by a newer dimrs-bts",
                path.display()
            )));
        }
        for migration in MIGRATIONS
            .iter()
            .skip(version.saturating_sub(SCHEMA_VERSION) as usize)
        {
            tx.execute_batch(migration)?;
        }
        tx.execute_batch(&format!(
            "PRAGMA user_version={}",
            SCHEMA_VERSION + MIGRATIONS.len() as u32
        ))?;
        calls::fail_open(&tx, &[])?;
        tx.commit()?;
        Ok(Self {
            connection,
            _lock: lock,
        })
    }

    /// A read-only connection to the same file. Returns None for an in-memory database, which a
    /// second connection cannot see.
    pub(crate) fn reader(path: &Path) -> Result<Option<Self>, StoreError> {
        if path.as_os_str() == ":memory:" {
            return Ok(None);
        }
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
        Ok(Some(Self {
            connection,
            _lock: None,
        }))
    }

    /// Changes whenever this connection or another one commits.
    pub(super) fn revision(&self) -> Result<u64, rusqlite::Error> {
        let external: u32 = self
            .connection
            .query_row("PRAGMA data_version", [], |row| row.get(0))?;
        Ok(u64::from(external).wrapping_add(self.connection.total_changes()))
    }

    pub(crate) fn transaction<T>(
        &mut self,
        action: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let tx = self.connection.transaction()?;
        let result = action(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    pub(crate) fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .connection
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub(crate) fn set_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO settings(key,value) VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub(crate) fn subscribers(&self) -> Result<Vec<Subscriber>, StoreError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT {columns} FROM subscribers s WHERE s.deleted=0 ORDER BY s.id",
            columns = subscriber_columns()
        ))?;
        Ok(statement
            .query_map([], subscriber_row)?
            .collect::<Result<_, _>>()?)
    }

    pub(crate) fn subscriber(&self, id: i64) -> Result<Subscriber, StoreError> {
        self.connection
            .query_row(
                &format!(
                    "SELECT {columns} FROM subscribers s WHERE s.id=?1",
                    columns = subscriber_columns()
                ),
                [id],
                subscriber_row,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub(crate) fn subscriber_page(
        &self,
        q: &proto::DirectoryQuery,
    ) -> Result<proto::SubscriberList, StoreError> {
        validate_directory_query(q)?;
        if q.limit == 0 {
            let subscribers = self.subscribers()?;
            return Ok(proto::SubscriberList {
                total_matches: subscribers.len() as u64,
                subscribers,
                next_offset: None,
            });
        }
        const CONDITION: &str = "s.deleted=0 AND (?1='' OR instr(lower(s.name||' '||s.phone_number||' '||s.identity),lower(?1))>0)";
        let total_matches: i64 = self.connection.query_row(
            &format!("SELECT count(*) FROM subscribers s WHERE {CONDITION}"),
            [&q.text],
            |row| row.get(0),
        )?;
        let mut statement = self.connection.prepare(&format!(
            "SELECT {columns} FROM subscribers s WHERE {CONDITION} ORDER BY s.id DESC LIMIT ?2 OFFSET ?3",
            columns = subscriber_columns()
        ))?;
        let subscribers = statement
            .query_map(params![q.text, q.limit, q.offset], subscriber_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(proto::SubscriberList {
            next_offset: next_offset(q, total_matches),
            subscribers,
            total_matches: total_matches as u64,
        })
    }

    /// The IMSI a dialed number reaches. An IMEI subscriber is reached through the IMSI most
    /// recently reported with that IMEI, so it has no route until the phone has reported both.
    pub(crate) fn imsi_for_number(&self, number: &str) -> Result<Option<String>, StoreError> {
        Ok(self.connection.query_row(
            "SELECT CASE WHEN s.identity_kind=?1 THEN s.identity ELSE (SELECT m.imsi FROM mobiles m WHERE m.imei=s.identity AND m.imsi<>'' ORDER BY m.last_unix_ms DESC LIMIT 1) END FROM subscribers s WHERE s.deleted=0 AND s.identity_kind IN (?1,?2) AND s.phone_number<>'' AND ltrim(s.phone_number,'+')=?3",
            params![IdentityKind::Imsi as i32, IdentityKind::Imei as i32, number.strip_prefix('+').unwrap_or(number)],
            |row| row.get::<_, Option<String>>(0),
        ).optional()?.flatten())
    }

    pub(crate) fn write_subscriber(
        &mut self,
        mut write: proto::SubscriberWrite,
    ) -> Result<Subscriber, StoreError> {
        validate_subscriber(&mut write)?;
        let now = super::unix_ms();
        let tx = self.connection.transaction()?;
        let id = if write.id == 0 {
            if write.expected_revision != 0 {
                return Err(StoreError::Invalid("new records must have revision zero"));
            }
            tx.execute("INSERT INTO subscribers(name,identity_kind,identity,enabled,notes,created_unix_ms,updated_unix_ms,phone_number) VALUES (?1,?2,?3,?4,?5,?6,?6,?7)", params![write.name,write.identity_kind,write.identity,write.enabled,write.notes,now,write.phone_number]).map_err(constraint)?;
            tx.last_insert_rowid()
        } else {
            let revision = i64::try_from(write.expected_revision)
                .map_err(|_| StoreError::Invalid("invalid record version"))?;
            let changed = tx.execute("UPDATE subscribers SET name=?1,identity_kind=?2,identity=?3,enabled=?4,notes=?5,revision=revision+1,updated_unix_ms=?6,phone_number=?9 WHERE id=?7 AND revision=?8 AND deleted=0", params![write.name,write.identity_kind,write.identity,write.enabled,write.notes,now,write.id,revision,write.phone_number]).map_err(constraint)?;
            if changed == 0 {
                return Err(record_conflict(&tx, write.id)?);
            }
            write.id
        };
        let record = tx.query_row(
            &format!(
                "SELECT {columns} FROM subscribers s WHERE s.id=?1",
                columns = subscriber_columns()
            ),
            [id],
            subscriber_row,
        )?;
        tx.commit()?;
        Ok(record)
    }

    pub(crate) fn delete_subscriber(
        &mut self,
        id: i64,
        revision: u64,
    ) -> Result<Subscriber, StoreError> {
        let revision =
            i64::try_from(revision).map_err(|_| StoreError::Invalid("invalid record version"))?;
        let tx = self.connection.transaction()?;
        let changed = tx.execute(
            "UPDATE subscribers SET deleted=1,enabled=0,revision=revision+1,updated_unix_ms=?1 WHERE id=?2 AND revision=?3 AND deleted=0",
            params![super::unix_ms(), id, revision],
        )?;
        if changed == 0 {
            return Err(record_conflict(&tx, id)?);
        }
        tx.commit()?;
        self.subscriber(id)
    }
}

pub(crate) fn refresh_capture_files(captures: &mut [Capture]) {
    for capture in captures {
        let metadata = std::fs::metadata(&capture.path)
            .ok()
            .filter(|metadata| metadata.is_file());
        capture.file_available = metadata.is_some();
        capture.file_size_bytes = metadata.map(|metadata| metadata.len());
    }
}

fn subscriber_row(r: &Row<'_>) -> rusqlite::Result<Subscriber> {
    Ok(Subscriber {
        id: r.get(0)?,
        name: r.get(1)?,
        identity_kind: r.get(2)?,
        identity: r.get(3)?,
        enabled: r.get(4)?,
        notes: r.get(5)?,
        revision: r.get::<_, u32>(6)?.into(),
        created_unix_ms: r.get(7)?,
        updated_unix_ms: r.get(8)?,
        deleted: r.get(9)?,
        phone_number: r.get(10)?,
        imsi: r.get(11)?,
    })
}

fn subscriber_columns() -> String {
    format!(
        "s.id,s.name,s.identity_kind,s.identity,s.enabled,s.notes,s.revision,s.created_unix_ms,s.updated_unix_ms,s.deleted,s.phone_number,CASE WHEN s.identity_kind={imsi} THEN s.identity WHEN s.identity_kind={imei} THEN COALESCE((SELECT m.imsi FROM mobiles m WHERE m.imei=s.identity AND m.imsi<>'' ORDER BY m.last_unix_ms DESC LIMIT 1),'') ELSE '' END",
        imsi = IdentityKind::Imsi as i32,
        imei = IdentityKind::Imei as i32
    )
}

pub(crate) fn constraint(e: rusqlite::Error) -> StoreError {
    if matches!(e,rusqlite::Error::SqliteFailure(ref e,_) if e.code==rusqlite::ErrorCode::ConstraintViolation)
    {
        StoreError::Conflict
    } else {
        StoreError::Sql(e)
    }
}

fn record_conflict(connection: &Connection, id: i64) -> Result<StoreError, StoreError> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM subscribers WHERE id=?1 AND deleted=0)",
        [id],
        |r| r.get(0),
    )?;
    Ok(if exists {
        StoreError::Conflict
    } else {
        StoreError::NotFound
    })
}

fn validate_subscriber(w: &mut proto::SubscriberWrite) -> Result<(), StoreError> {
    w.name = w.name.trim().to_owned();
    w.identity = w.identity.trim().to_uppercase();
    w.phone_number = w.phone_number.trim().to_owned();
    if !w.phone_number.is_empty() {
        if !crate::sip::config::valid_number(&w.phone_number) {
            return Err(StoreError::Invalid(
                "Phone number requires digits with an optional leading +, at most 20 characters",
            ));
        }
        let routable = w.identity_kind == IdentityKind::Imsi as i32
            || w.identity_kind == IdentityKind::Imei as i32;
        if !routable || w.identity.len() != MAX_MOBILE_ID_DIGITS {
            return Err(StoreError::Invalid(
                "A subscriber phone number requires a full 15-digit IMSI or IMEI",
            ));
        }
    }
    if w.name.is_empty()
        || w.name.len() > MAX_NAME_BYTES
        || w.notes.len() > MAX_NOTES_BYTES
        || w.id < 0
    {
        return Err(StoreError::Invalid("invalid subscriber name, notes or ID"));
    }
    let kind = IdentityKind::try_from(w.identity_kind)
        .map_err(|_| StoreError::Invalid("unknown identity kind"))?;
    match kind {
        IdentityKind::Tmsi => {
            let value =
                u32::from_str_radix(w.identity.trim_start_matches("0X"), 16).map_err(|_| {
                    StoreError::Invalid("TMSI must be at most eight hexadecimal digits")
                })?;
            w.identity = format!("{value:08X}");
        }
        IdentityKind::Opaque => {
            if w.identity.is_empty()
                || w.identity.len() > 64
                || !w.identity.len().is_multiple_of(2)
                || !w.identity.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err(StoreError::Invalid(
                    "opaque identity must contain 1–32 hexadecimal octets",
                ));
            }
        }
        IdentityKind::Imsi | IdentityKind::Imei => {
            if w.identity.is_empty()
                || w.identity.len() > MAX_MOBILE_ID_DIGITS
                || !w.identity.bytes().all(|b| b.is_ascii_digit())
                || (kind == IdentityKind::Imei && w.identity.len() != MAX_MOBILE_ID_DIGITS)
            {
                return Err(StoreError::Invalid(
                    "IMSI must contain 1–15 digits and IMEI exactly 15 digits",
                ));
            }
        }
        IdentityKind::Individual => {
            let value = u32::from_str_radix(&w.identity, 16)
                .map_err(|_| StoreError::Invalid("individual ID must be hexadecimal"))?;
            if value > MAX_INDIVIDUAL_ID {
                return Err(StoreError::Invalid("individual ID must fit in 24 bits"));
            }
            w.identity = format!("{value:06X}");
        }
        IdentityKind::Unspecified => return Err(StoreError::Invalid("identity kind is required")),
    }
    Ok(())
}

pub(crate) fn validate_directory_query(q: &proto::DirectoryQuery) -> Result<(), StoreError> {
    if q.limit > MAX_PAGE_SIZE || q.text.len() > MAX_FILTER_BYTES {
        return Err(StoreError::Invalid(
            "page size must be at most 200 and search at most 512 bytes",
        ));
    }
    Ok(())
}

pub(crate) fn next_offset(q: &proto::DirectoryQuery, total: i64) -> Option<u32> {
    let next = q.offset.saturating_add(q.limit);
    (i64::from(next) < total).then_some(next)
}

pub(crate) fn validate_page(limit: u32, before: Option<i64>) -> Result<(), StoreError> {
    if limit == 0 || limit > MAX_PAGE_SIZE || before.is_some_and(|id| id <= 0) {
        return Err(StoreError::Invalid(
            "page size must be 1–200 and cursor positive",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
