//! Layer 3 messages, operator events, captures and record sessions of the running process.
//!
//! None of this is written to the database. It is cleared when the process restarts.

use std::collections::{BTreeSet, HashMap, VecDeque};

use super::StoreError;
use super::proto::{self, Capture, Event, L3Message, RecordKind};

pub(crate) const MESSAGE_CAPACITY: usize = 20_000;
const EVENT_CAPACITY: usize = 5_000;
const CAPTURE_CAPACITY: usize = 10_000;
const MAX_COUNTED_MATCHES: u64 = 1000;
const BROADCAST_CHANNELS: [&str; 3] = ["BCCH", "PCCH", "TCCH"];

type Session = (String, String);

#[derive(Default)]
pub(crate) struct Recent {
    messages: VecDeque<L3Message>,
    next_message: i64,
    events: VecDeque<Event>,
    next_event: i64,
    captures: VecDeque<Capture>,
    next_capture: i64,
    record_sessions: HashMap<(i32, i64), Vec<proto::RecordSession>>,
    session_records: HashMap<Session, BTreeSet<(i32, i64)>>,
    session_phones: HashMap<Session, BTreeSet<i64>>,
    phone_messages: HashMap<i64, u64>,
    phone_uplink: HashMap<i64, (String, i64)>,
    broadcasts: HashMap<(String, String, String), Vec<u8>>,
    revision: u64,
}

/// SMS submissions and deliveries share one table row, so their sessions are shared too.
fn scope(kind: i32) -> i32 {
    if kind == RecordKind::IncomingSms as i32 {
        RecordKind::Sms as i32
    } else {
        kind
    }
}

impl Recent {
    /// Bumped on every change the console lists show.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns false for a broadcast message identical to the last one on its channel in this run.
    pub fn is_new_broadcast(&mut self, message: &L3Message) -> bool {
        if !BROADCAST_CHANNELS.contains(&message.channel.as_str()) {
            return true;
        }
        let key = (
            message.run_id.clone(),
            message.channel.clone(),
            message.name.clone(),
        );
        if self
            .broadcasts
            .get(&key)
            .is_some_and(|raw| *raw == message.raw_pdu)
        {
            return false;
        }
        self.broadcasts.insert(key, message.raw_pdu.clone());
        true
    }

    /// Stores a message. `decoded` is dropped and restored from the raw PDU when read.
    pub fn push_message(&mut self, mut message: L3Message) -> i64 {
        self.next_message += 1;
        message.id = self.next_message;
        message.decoded = None;
        let session = (message.run_id.clone(), message.session_id.clone());
        if !message.session_id.is_empty() {
            let phones = self.session_phones.get(&session);
            if message.phone_id.is_none() {
                message.phone_id = phones
                    .filter(|phones| phones.len() == 1)
                    .and_then(|phones| phones.first().copied());
            }
        }
        if let Some(phone) = message.phone_id {
            *self.phone_messages.entry(phone).or_default() += 1;
            if message.direction == proto::Direction::Uplink as i32 {
                self.phone_uplink
                    .insert(phone, (message.run_id.clone(), message.unix_ms));
            }
        }
        let id = message.id;
        self.messages.push_back(message);
        while self.messages.len() > MESSAGE_CAPACITY {
            if let Some(old) = self.messages.pop_front()
                && let Some(phone) = old.phone_id
                && let Some(count) = self.phone_messages.get_mut(&phone)
            {
                *count = count.saturating_sub(1);
            }
        }
        self.revision += 1;
        id
    }

    /// Associates a phone with a radio session and assigns it to the session's earlier messages.
    /// A session that more than one phone used keeps its messages unassigned.
    pub fn link_session(&mut self, run: &str, session: &str, phone: i64) {
        if run.is_empty() || session.is_empty() {
            return;
        }
        let key = (run.to_owned(), session.to_owned());
        let phones = self.session_phones.entry(key).or_default();
        if !phones.insert(phone) {
            return;
        }
        let unique = (phones.len() == 1).then_some(phone);
        for message in self.messages.iter_mut().rev() {
            if message.run_id != run || message.session_id != session {
                continue;
            }
            match unique {
                Some(phone) if message.phone_id.is_none() => {
                    message.phone_id = Some(phone);
                    *self.phone_messages.entry(phone).or_default() += 1;
                }
                None if message.sent_identity.is_empty() => {
                    if let Some(previous) = message.phone_id.take()
                        && let Some(count) = self.phone_messages.get_mut(&previous)
                    {
                        *count = count.saturating_sub(1);
                    }
                }
                _ => {}
            }
        }
        self.revision += 1;
    }

    /// Copies the phone of one session to another, for a handset moved to a new channel.
    pub fn transfer_session(&mut self, run: &str, source: &str, target: &str) {
        let Some(phone) = self
            .session_phones
            .get(&(run.to_owned(), source.to_owned()))
            .filter(|phones| phones.len() == 1)
            .and_then(|phones| phones.first().copied())
        else {
            return;
        };
        if self
            .session_phones
            .get(&(run.to_owned(), target.to_owned()))
            .is_some_and(|phones| phones.iter().any(|other| *other != phone))
        {
            return;
        }
        self.link_session(run, target, phone);
    }

    pub fn session_phones(&self, run: &str, session: &str) -> Vec<i64> {
        self.session_phones
            .get(&(run.to_owned(), session.to_owned()))
            .map(|phones| phones.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn phone_messages(&self, phone: i64) -> u64 {
        self.phone_messages.get(&phone).copied().unwrap_or(0)
    }

    pub fn last_uplink(&self, phone: i64, run: &str) -> Option<i64> {
        self.phone_uplink
            .get(&phone)
            .filter(|(seen_run, _)| seen_run == run)
            .map(|(_, unix_ms)| *unix_ms)
    }

    pub fn link_record(&mut self, kind: RecordKind, id: i64, run: &str, session: &str, role: &str) {
        if id <= 0 || run.is_empty() || session.is_empty() {
            return;
        }
        let key = (scope(kind as i32), id);
        let sessions = self.record_sessions.entry(key).or_default();
        if sessions
            .iter()
            .any(|scope| scope.run_id == run && scope.session_id == session)
        {
            return;
        }
        sessions.push(proto::RecordSession {
            run_id: run.into(),
            session_id: session.into(),
            role: role.into(),
            first_unix_ms: super::unix_ms(),
        });
        self.session_records
            .entry((run.into(), session.into()))
            .or_default()
            .insert(key);
        self.revision += 1;
    }

    pub fn record_sessions(&self, kind: i32, id: i64) -> Vec<proto::RecordSession> {
        self.record_sessions
            .get(&(scope(kind), id))
            .cloned()
            .unwrap_or_default()
    }

    /// Records of the kind with a session that matches the run, the session, or both.
    pub fn records_in(&self, kind: i32, run: &str, session: &str) -> BTreeSet<i64> {
        self.session_records
            .iter()
            .filter(|((r, s), _)| {
                (run.is_empty() || r == run) && (session.is_empty() || s == session)
            })
            .flat_map(|(_, records)| records.iter())
            .filter(|(record_kind, _)| *record_kind == scope(kind))
            .map(|(_, id)| *id)
            .collect()
    }

    /// Records of the kind with a session the phone used.
    pub fn records_of_phone(&self, kind: i32, phone: i64) -> BTreeSet<i64> {
        self.session_phones
            .iter()
            .filter(|(_, phones)| phones.contains(&phone))
            .filter_map(|(session, _)| self.session_records.get(session))
            .flat_map(|records| records.iter())
            .filter(|(record_kind, _)| *record_kind == scope(kind))
            .map(|(_, id)| *id)
            .collect()
    }

    /// Records with a session the capture was taken in.
    pub fn records_of_capture(&self, capture: &Capture) -> Vec<(i32, i64)> {
        self.session_records
            .get(&(capture.run_id.clone(), capture.session_id.clone()))
            .map(|records| records.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn push_event(&mut self, mut event: Event) {
        self.next_event += 1;
        event.id = self.next_event;
        self.events.push_back(event);
        while self.events.len() > EVENT_CAPACITY {
            self.events.pop_front();
        }
        self.revision += 1;
    }

    /// Adds a capture, or replaces the one saved at the same path.
    pub fn push_capture(&mut self, mut capture: Capture) {
        if let Some(existing) = self.captures.iter_mut().find(|c| c.path == capture.path) {
            capture.id = existing.id;
            *existing = capture;
        } else {
            self.next_capture += 1;
            capture.id = self.next_capture;
            self.captures.push_back(capture);
            while self.captures.len() > CAPTURE_CAPACITY {
                self.captures.pop_front();
            }
        }
        self.revision += 1;
    }

    pub fn capture(&self, id: i64) -> Result<Capture, StoreError> {
        self.captures
            .iter()
            .find(|capture| capture.id == id)
            .cloned()
            .ok_or(StoreError::NotFound)
    }

    /// Captures, newest first.
    pub fn captures(&self) -> impl Iterator<Item = &Capture> {
        self.captures.iter().rev()
    }

    pub fn message(&self, id: i64) -> Result<L3Message, StoreError> {
        let message = self
            .messages
            .binary_search_by_key(&id, |message| message.id)
            .ok()
            .map(|index| self.messages[index].clone())
            .ok_or(StoreError::NotFound)?;
        Ok(with_decoded(message))
    }

    pub fn messages(&self, q: &proto::MessageQuery) -> Result<proto::MessagePage, StoreError> {
        super::store::validate_page(q.limit, q.before_id)?;
        if q.phone_id.is_some_and(|id| id <= 0)
            || q.after_id.is_some_and(|id| id < 0)
            || [
                q.text.len(),
                q.run_id.len(),
                q.session_id.len(),
                q.channel.len(),
            ]
            .into_iter()
            .any(|length| length > super::store::MAX_FILTER_BYTES)
        {
            return Err(StoreError::Invalid("invalid message filter"));
        }
        if let Some(direction) = q.direction {
            proto::Direction::try_from(direction)
                .map_err(|_| StoreError::Invalid("unknown direction"))?;
        }
        if let Some(status) = q.decode_status {
            proto::DecodeStatus::try_from(status)
                .map_err(|_| StoreError::Invalid("unknown decode status"))?;
        }
        if q.since_unix_ms
            .zip(q.until_unix_ms)
            .is_some_and(|(since, until)| since > until)
        {
            return Err(StoreError::Invalid("invalid time range"));
        }
        let protocol = if q.protocol.is_empty() {
            None
        } else {
            Some(q.protocol.parse::<u32>().map_err(|_| {
                StoreError::Invalid("protocol filter must be its numeric discriminator")
            })?)
        };
        let scopes = match q.record_id {
            Some(record_id) => {
                let kind = RecordKind::try_from(q.record_kind)
                    .map_err(|_| StoreError::Invalid("unknown record kind"))?;
                if record_id <= 0 || kind == RecordKind::Unspecified {
                    return Err(StoreError::Invalid("invalid record scope"));
                }
                Some(
                    self.record_sessions(q.record_kind, record_id)
                        .into_iter()
                        .map(|scope| (scope.run_id, scope.session_id))
                        .collect::<BTreeSet<_>>(),
                )
            }
            None => None,
        };
        let text = q.text.to_lowercase();
        let matches = |m: &&L3Message| {
            q.before_id.is_none_or(|id| m.id < id)
                && q.after_id.is_none_or(|id| m.id > id)
                && q.phone_id.is_none_or(|id| m.phone_id == Some(id))
                && (!q.unassociated_only || m.phone_id.is_none())
                && q.direction.is_none_or(|d| m.direction == d)
                && q.decode_status.is_none_or(|s| m.decode_status == s)
                && (text.is_empty() || m.name.to_lowercase().contains(&text))
                && protocol.is_none_or(|p| m.protocol_discriminator == Some(p))
                && (q.run_id.is_empty() || m.run_id == q.run_id)
                && (q.session_id.is_empty() || m.session_id == q.session_id)
                && (q.channel.is_empty() || m.channel == q.channel)
                && (!q.hide_broadcasts || !BROADCAST_CHANNELS.contains(&m.channel.as_str()))
                && q.since_unix_ms.is_none_or(|t| m.unix_ms >= t)
                && q.until_unix_ms.is_none_or(|t| m.unix_ms <= t)
                && scopes
                    .as_ref()
                    .is_none_or(|scopes| scopes.contains(&(m.run_id.clone(), m.session_id.clone())))
        };
        let mut total_matches = 0;
        let mut messages = Vec::new();
        for message in self.messages.iter().rev().filter(matches) {
            if messages.len() <= q.limit as usize {
                messages.push(message.clone());
            }
            total_matches += 1;
            if total_matches >= MAX_COUNTED_MATCHES && messages.len() > q.limit as usize {
                break;
            }
        }
        let more = messages.len() > q.limit as usize;
        messages.truncate(q.limit as usize);
        let messages: Vec<L3Message> = messages.into_iter().map(with_decoded).collect();
        Ok(proto::MessagePage {
            next_before_id: if more {
                messages.last().map(|m| m.id)
            } else {
                None
            },
            messages,
            total_matches,
        })
    }

    pub fn events(&self, q: &proto::EventQuery) -> Result<proto::EventPage, StoreError> {
        super::store::validate_page(q.limit, q.before_id)?;
        if [q.text.len(), q.component.len(), q.run_id.len()]
            .into_iter()
            .any(|length| length > super::store::MAX_FILTER_BYTES)
            || q.after_id.is_some_and(|id| id < 0)
            || q.phone_id.is_some_and(|id| id <= 0)
        {
            return Err(StoreError::Invalid("invalid event filter"));
        }
        if let Some(level) = q.level {
            proto::EventLevel::try_from(level)
                .map_err(|_| StoreError::Invalid("unknown severity"))?;
        }
        if q.since_unix_ms
            .zip(q.until_unix_ms)
            .is_some_and(|(since, until)| since > until)
        {
            return Err(StoreError::Invalid("invalid time range"));
        }
        let text = q.text.to_lowercase();
        let matches = |e: &&Event| {
            q.before_id.is_none_or(|id| e.id < id)
                && q.after_id.is_none_or(|id| e.id > id)
                && q.level.is_none_or(|level| {
                    if q.minimum_level {
                        e.level >= level
                    } else {
                        e.level == level
                    }
                })
                && q.phone_id.is_none_or(|id| e.phone_id == Some(id))
                && (text.is_empty() || e.message.to_lowercase().contains(&text))
                && (q.component.is_empty() || e.component == q.component)
                && (q.run_id.is_empty() || e.run_id == q.run_id)
                && q.since_unix_ms.is_none_or(|t| e.unix_ms >= t)
                && q.until_unix_ms.is_none_or(|t| e.unix_ms <= t)
        };
        let mut total_matches = 0;
        let mut events = Vec::new();
        for event in self.events.iter().rev().filter(matches) {
            if events.len() <= q.limit as usize {
                events.push(event.clone());
            }
            total_matches += 1;
            if total_matches >= MAX_COUNTED_MATCHES && events.len() > q.limit as usize {
                break;
            }
        }
        let more = events.len() > q.limit as usize;
        events.truncate(q.limit as usize);
        Ok(proto::EventPage {
            next_before_id: if more {
                events.last().map(|e| e.id)
            } else {
                None
            },
            events,
            total_matches,
        })
    }
}

fn with_decoded(message: L3Message) -> L3Message {
    let (id, phone_id, sequence) = (message.id, message.phone_id, message.sequence);
    let sent = (message.sent_identity_kind, message.sent_identity.clone());
    let mut decoded = super::decode::decode(message).message;
    decoded.id = id;
    decoded.phone_id = phone_id;
    decoded.sequence = sequence;
    (decoded.sent_identity_kind, decoded.sent_identity) = sent;
    decoded
}
