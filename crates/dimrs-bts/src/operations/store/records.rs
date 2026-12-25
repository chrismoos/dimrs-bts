use std::collections::BTreeSet;

use rusqlite::{Transaction, params, params_from_iter, types::Value};

use super::sms::{DELIVER_HANDSET, RECEIVED_HANDSET};
use super::{Store, StoreError, proto, validate_page};
use crate::operations::recent::Recent;
use proto::RecordKind;

/// `record_activity.kind` of a `call_log` row.
pub(crate) const ACTIVITY_CALL: i64 = 1;
/// `record_activity.kind` of an `sms` row.
pub(crate) const ACTIVITY_SMS: i64 = 2;
const MAX_STATE_FILTERS: usize = 16;
const DEFAULT_RECORD_LIMIT: u32 = 100;
const RELATED_CAPTURE_LIMIT: usize = 50;
const MAX_SCOPED_RECORDS: usize = 10_000;

pub(crate) fn activity(
    tx: &Transaction<'_>,
    kind: i64,
    id: i64,
    state: i32,
    detail: &str,
    run: &str,
    unix_ms: i64,
) -> Result<(), StoreError> {
    tx.execute(
        "INSERT INTO record_activity(kind,record_id,unix_ms,state,detail,run_id) VALUES (?1,?2,?3,?4,?5,?6)",
        params![kind, id, unix_ms, state, detail, run],
    )?;
    Ok(())
}

fn kind(value: i32) -> Result<RecordKind, StoreError> {
    RecordKind::try_from(value)
        .ok()
        .filter(|kind| *kind != RecordKind::Unspecified)
        .ok_or(StoreError::Invalid("unknown record kind"))
}

fn limit(value: u32) -> u32 {
    if value == 0 {
        DEFAULT_RECORD_LIMIT
    } else {
        value
    }
}

fn activity_kind(kind: RecordKind) -> i64 {
    match kind {
        RecordKind::Sms | RecordKind::IncomingSms => ACTIVITY_SMS,
        _ => ACTIVITY_CALL,
    }
}

/// The table, row condition and IMSI column of a record kind.
fn source(kind: RecordKind) -> (&'static str, String, &'static str) {
    match kind {
        RecordKind::Call => (
            "call_log",
            format!("r.kind={}", RecordKind::Call as i32),
            "r.imsi",
        ),
        RecordKind::Dispatch => (
            "call_log",
            format!("r.kind={}", RecordKind::Dispatch as i32),
            "",
        ),
        RecordKind::Sms => (
            "sms",
            format!("r.deliver_via={DELIVER_HANDSET}"),
            "r.recipient_imsi",
        ),
        RecordKind::IncomingSms => (
            "sms",
            format!("r.received_via={RECEIVED_HANDSET}"),
            "r.sender_imsi",
        ),
        RecordKind::Capture | RecordKind::Unspecified => unreachable!(),
    }
}

fn id_list(ids: &BTreeSet<i64>) -> String {
    if ids.is_empty() {
        "NULL".into()
    } else {
        ids.iter()
            .take(MAX_SCOPED_RECORDS)
            .map(i64::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }
}

impl Store {
    pub(crate) fn record_detail(
        &self,
        request: &proto::RecordRequest,
        recent: &Recent,
    ) -> Result<proto::RecordDetail, StoreError> {
        let record_kind = kind(request.kind)?;
        if request.id <= 0 {
            return Err(StoreError::Invalid("record ID must be positive"));
        }
        let limit = limit(request.limit);
        validate_page(limit, request.before_activity_id)?;
        let mut detail = proto::RecordDetail {
            kind: request.kind,
            id: request.id,
            ..Default::default()
        };
        let mut identities = BTreeSet::new();
        match record_kind {
            RecordKind::Call => {
                let call = self.call(request.id)?;
                identities.insert(call.recipient_imsi.clone());
                detail.call = Some(call);
            }
            RecordKind::Sms => {
                let sms = self.sms_message(request.id)?;
                identities.insert(sms.recipient_imsi.clone());
                detail.sms = Some(sms);
            }
            RecordKind::IncomingSms => {
                let sms = self.incoming_sms_message(request.id)?;
                identities.insert(sms.sender_imsi.clone());
                detail.incoming_sms = Some(sms);
            }
            RecordKind::Dispatch => detail.dispatch = Some(self.dispatch_call(request.id)?),
            RecordKind::Capture => {
                let capture = recent.capture(request.id)?;
                if !capture.run_id.is_empty() && !capture.session_id.is_empty() {
                    detail.sessions.push(proto::RecordSession {
                        run_id: capture.run_id.clone(),
                        session_id: capture.session_id.clone(),
                        role: "Capture".into(),
                        first_unix_ms: capture.unix_ms,
                    });
                }
                for (kind, id) in recent.records_of_capture(&capture) {
                    detail.links.push(proto::RecordLink {
                        kind,
                        id,
                        label: "Related record".into(),
                    });
                }
                detail.capture = Some(capture);
            }
            RecordKind::Unspecified => unreachable!(),
        }
        if matches!(record_kind, RecordKind::Call | RecordKind::Dispatch) {
            let media: Option<Vec<u8>> = self.connection.query_row(
                "SELECT media FROM call_log WHERE id=?1",
                [request.id],
                |r| r.get(0),
            )?;
            detail.media = media
                .as_deref()
                .map(super::calls::decode_media)
                .transpose()?
                .unwrap_or_default();
            detail.media.sort_by_key(|sample| -sample.sampled_unix_ms);
            let mut peers = self.connection.prepare(
                "SELECT peer_id FROM call_log WHERE id=?1 AND peer_id IS NOT NULL UNION SELECT id FROM call_log WHERE peer_id=?1",
            )?;
            for peer in peers.query_map([request.id], |r| r.get::<_, i64>(0))? {
                detail.links.push(proto::RecordLink {
                    kind: RecordKind::Call as i32,
                    id: peer?,
                    label: "Other call leg".into(),
                });
            }
        }
        if record_kind != RecordKind::Capture {
            let activity_kind = activity_kind(record_kind);
            let mut statement = self.connection.prepare(
                "SELECT id,unix_ms,state,detail,run_id FROM record_activity WHERE kind=?1 AND record_id=?2 AND (?3 IS NULL OR id<?3) ORDER BY id DESC LIMIT ?4",
            )?;
            detail.activity = statement
                .query_map(
                    params![
                        activity_kind,
                        request.id,
                        request.before_activity_id,
                        limit + 1
                    ],
                    |row| {
                        Ok(proto::RecordActivity {
                            id: row.get(0)?,
                            unix_ms: row.get(1)?,
                            state: row.get(2)?,
                            detail: row.get(3)?,
                            run_id: row.get(4)?,
                            historical: false,
                        })
                    },
                )?
                .collect::<Result<_, _>>()?;
            if detail.activity.len() > limit as usize {
                detail.activity.truncate(limit as usize);
                detail.next_before_activity_id = detail.activity.last().map(|entry| entry.id);
            }
            detail.history_complete = true;
        }
        if matches!(record_kind, RecordKind::Sms | RecordKind::IncomingSms) {
            let (run, session): (String, String) = self.connection.query_row(
                "SELECT run_id,session_id FROM sms WHERE id=?1",
                [request.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            if !run.is_empty() && !session.is_empty() {
                detail.sessions.push(proto::RecordSession {
                    run_id: run,
                    session_id: session,
                    role: "SMS submission".into(),
                    ..Default::default()
                });
            }
        }
        detail
            .sessions
            .extend(recent.record_sessions(request.kind, request.id));
        let mut seen_scopes = BTreeSet::new();
        detail
            .sessions
            .retain(|scope| seen_scopes.insert((scope.run_id.clone(), scope.session_id.clone())));
        if let Some(incoming) = &detail.incoming_sms
            && let Some(id) = incoming.forwarded_sms_id
        {
            detail.links.push(proto::RecordLink {
                kind: RecordKind::Sms as i32,
                id,
                label: "Forwarded message".into(),
            });
        }
        if record_kind == RecordKind::Sms {
            let mut incoming = self.connection.prepare(
                "SELECT id FROM sms WHERE received_via=?2 AND (id=?1 OR forwarded_id=?1) ORDER BY id",
            )?;
            for id in incoming.query_map(params![request.id, RECEIVED_HANDSET], |row| {
                row.get::<_, i64>(0)
            })? {
                detail.links.push(proto::RecordLink {
                    kind: RecordKind::IncomingSms as i32,
                    id: id?,
                    label: "Handset submission".into(),
                });
            }
        }
        let mut linked_phone_ids = BTreeSet::new();
        for scope in &detail.sessions {
            linked_phone_ids.extend(recent.session_phones(&scope.run_id, &scope.session_id));
        }
        detail.phones = self
            .phones(recent)?
            .into_iter()
            .filter(|phone| {
                linked_phone_ids.contains(&phone.id)
                    || (!phone.imsi.is_empty() && identities.contains(&phone.imsi))
            })
            .collect();
        let scopes: BTreeSet<(String, String)> = detail
            .sessions
            .iter()
            .map(|scope| (scope.run_id.clone(), scope.session_id.clone()))
            .collect();
        if record_kind != RecordKind::Capture {
            detail.related_captures = recent
                .captures()
                .filter(|capture| {
                    scopes.contains(&(capture.run_id.clone(), capture.session_id.clone()))
                })
                .take(RELATED_CAPTURE_LIMIT)
                .cloned()
                .collect();
            super::refresh_capture_files(&mut detail.related_captures);
        }
        if let Some(capture) = &mut detail.capture {
            super::refresh_capture_files(std::slice::from_mut(capture));
        }
        Ok(detail)
    }

    pub(crate) fn records(
        &self,
        q: &proto::RecordQuery,
        recent: &Recent,
    ) -> Result<proto::RecordPage, StoreError> {
        let record_kind = kind(q.kind)?;
        let limit = limit(q.limit);
        validate_page(limit, q.before_id)?;
        if [
            q.text.len(),
            q.run_id.len(),
            q.session_id.len(),
            q.imsi.len(),
            q.network.len(),
        ]
        .into_iter()
        .any(|length| length > super::MAX_FILTER_BYTES)
            || q.after_id.is_some_and(|id| id < 0)
            || q.phone_id.is_some_and(|id| id <= 0)
            || q.since_unix_ms
                .zip(q.until_unix_ms)
                .is_some_and(|(a, b)| a > b)
        {
            return Err(StoreError::Invalid("invalid record filter"));
        }
        if q.states.len() > MAX_STATE_FILTERS {
            return Err(StoreError::Invalid("too many record state filters"));
        }
        for &state in q.states.iter().chain(q.state.iter()) {
            let valid = match record_kind {
                RecordKind::Call => proto::CallState::try_from(state).is_ok(),
                RecordKind::Sms | RecordKind::IncomingSms => {
                    proto::SmsState::try_from(state).is_ok()
                }
                RecordKind::Dispatch => proto::DispatchState::try_from(state).is_ok(),
                _ => false,
            };
            if !valid {
                return Err(StoreError::Invalid("unknown record state"));
            }
        }
        if q.mobile_originated.is_some() && record_kind != RecordKind::Call {
            return Err(StoreError::Invalid("call direction filter requires calls"));
        }
        if q.group_id.is_some() && record_kind != RecordKind::Dispatch {
            return Err(StoreError::Invalid(
                "talkgroup filter requires dispatch records",
            ));
        }
        if q.related_id.is_some() && record_kind != RecordKind::Capture {
            return Err(StoreError::Invalid(
                "related record filter requires captures",
            ));
        }
        if record_kind == RecordKind::Capture {
            return captures(q, limit, recent);
        }
        let (table, base, imsi_column) = source(record_kind);
        let mut clauses = vec![base];
        let mut values: Vec<Value> = Vec::new();
        let mut add = |clause: String, value: Value| {
            clauses.push(clause);
            values.push(value);
        };
        if let Some(id) = q.before_id {
            add("r.id < ?".into(), id.into());
        }
        if let Some(id) = q.after_id {
            add("r.id > ?".into(), id.into());
        }
        if let Some(time) = q.since_unix_ms {
            add("r.created_unix_ms >= ?".into(), time.into());
        }
        if let Some(time) = q.until_unix_ms {
            add("r.created_unix_ms <= ?".into(), time.into());
        }
        let state_column = if record_kind == RecordKind::IncomingSms {
            format!(
                "CASE WHEN r.rp_cause IS NULL THEN {} ELSE {} END",
                proto::SmsState::Queued as i32,
                proto::SmsState::Failed as i32
            )
        } else {
            "r.state".to_owned()
        };
        if let Some(state) = q.state {
            add(format!("{state_column} = ?"), state.into());
        }
        if let Some(originated) = q.mobile_originated {
            add(
                "r.mobile_originated = ?".into(),
                i64::from(originated).into(),
            );
        }
        if !q.imsi.is_empty() {
            if imsi_column.is_empty() {
                return Err(StoreError::Invalid("this record kind has no IMSI filter"));
            }
            add(format!("{imsi_column} = ?"), q.imsi.clone().into());
        }
        if !q.network.is_empty() {
            if record_kind == RecordKind::IncomingSms {
                return Err(StoreError::Invalid(
                    "this record kind has no network filter",
                ));
            }
            add("r.network = ?".into(), q.network.clone().into());
        }
        if let Some(group) = q.group_id {
            add("r.group_id = ?".into(), group.into());
        }
        if !q.text.is_empty() {
            let columns = match record_kind {
                RecordKind::Call => {
                    "r.imsi||' '||r.caller_number||' '||r.called_number||' '||r.detail"
                }
                RecordKind::Sms => "r.recipient_imsi||' '||r.source||' '||r.text||' '||r.detail",
                RecordKind::IncomingSms => {
                    "r.sender_imsi||' '||r.destination||' '||r.text||' '||r.detail"
                }
                _ => "r.group_id||' '||r.talker_id||' '||r.detail",
            };
            add(
                format!("instr(lower({columns}),lower(?))>0"),
                q.text.clone().into(),
            );
        }
        let sms = matches!(record_kind, RecordKind::Sms | RecordKind::IncomingSms);
        if !q.run_id.is_empty() || !q.session_id.is_empty() {
            let scoped = id_list(&recent.records_in(q.kind, &q.run_id, &q.session_id));
            let mut alternatives = vec![format!("r.id IN ({scoped})")];
            if sms {
                alternatives.push("((?='' OR r.run_id=?) AND (?='' OR r.session_id=?))".into());
                values.extend([
                    q.run_id.clone().into(),
                    q.run_id.clone().into(),
                    q.session_id.clone().into(),
                    q.session_id.clone().into(),
                ]);
            }
            if q.session_id.is_empty() {
                alternatives.push(format!(
                    "EXISTS(SELECT 1 FROM record_activity a WHERE a.kind={} AND a.record_id=r.id AND a.run_id=?)",
                    activity_kind(record_kind)
                ));
                values.push(q.run_id.clone().into());
            }
            clauses.push(format!("({})", alternatives.join(" OR ")));
        }
        if let Some(phone) = q.phone_id {
            let scoped = id_list(&recent.records_of_phone(q.kind, phone));
            let imsi: Option<String> = self
                .connection
                .query_row("SELECT imsi FROM mobiles WHERE id=?1", [phone], |r| {
                    r.get(0)
                })
                .ok()
                .filter(|imsi: &String| !imsi.is_empty());
            match (imsi, imsi_column.is_empty()) {
                (Some(imsi), false) => {
                    clauses.push(format!("({imsi_column} = ? OR r.id IN ({scoped}))"));
                    values.push(imsi.into());
                }
                _ => clauses.push(format!("r.id IN ({scoped})")),
            }
        }
        if !q.states.is_empty() {
            let placeholders = vec!["?"; q.states.len()].join(",");
            clauses.push(format!("{state_column} IN ({placeholders})"));
            values.extend(q.states.iter().map(|state| Value::from(*state)));
        }
        let condition = clauses.join(" AND ");
        let count = self.connection.query_row(
            &format!("SELECT count(*) FROM {table} r WHERE {condition}"),
            params_from_iter(&values),
            |row| row.get::<_, i64>(0),
        )?;
        let mut statement = self.connection.prepare(&format!(
            "SELECT r.id FROM {table} r WHERE {condition} ORDER BY r.id DESC LIMIT {}",
            limit + 1
        ))?;
        let mut ids = statement
            .query_map(params_from_iter(&values), |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        let more = ids.len() > limit as usize;
        ids.truncate(limit as usize);
        let mut page = proto::RecordPage {
            total_matches: count as u64,
            next_before_id: if more { ids.last().copied() } else { None },
            ..Default::default()
        };
        for id in ids {
            match record_kind {
                RecordKind::Call => page.calls.push(self.call(id)?),
                RecordKind::Sms => page.sms.push(self.sms_message(id)?),
                RecordKind::IncomingSms => page.incoming_sms.push(self.incoming_sms_message(id)?),
                RecordKind::Dispatch => page.dispatch.push(self.dispatch_call(id)?),
                RecordKind::Capture | RecordKind::Unspecified => unreachable!(),
            }
        }
        Ok(page)
    }
}

fn captures(
    q: &proto::RecordQuery,
    limit: u32,
    recent: &Recent,
) -> Result<proto::RecordPage, StoreError> {
    if !q.imsi.is_empty() || !q.network.is_empty() || q.state.is_some() || !q.states.is_empty() {
        return Err(StoreError::Invalid(
            "captures have no IMSI, network or state filter",
        ));
    }
    let related = match q.related_id {
        Some(id) => {
            let related_kind = kind(q.related_kind)?;
            if id <= 0 {
                return Err(StoreError::Invalid(
                    "related record filter requires captures",
                ));
            }
            Some(
                recent
                    .record_sessions(related_kind as i32, id)
                    .into_iter()
                    .map(|scope| (scope.run_id, scope.session_id))
                    .collect::<BTreeSet<_>>(),
            )
        }
        None => None,
    };
    let phone_sessions = q.phone_id.map(|phone| {
        recent
            .captures()
            .filter(|capture| {
                recent
                    .session_phones(&capture.run_id, &capture.session_id)
                    .contains(&phone)
            })
            .map(|capture| capture.id)
            .collect::<BTreeSet<_>>()
    });
    let text = q.text.to_lowercase();
    let matches: Vec<&proto::Capture> = recent
        .captures()
        .filter(|c| {
            q.before_id.is_none_or(|id| c.id < id)
                && q.after_id.is_none_or(|id| c.id > id)
                && q.since_unix_ms.is_none_or(|t| c.unix_ms >= t)
                && q.until_unix_ms.is_none_or(|t| c.unix_ms <= t)
                && (q.run_id.is_empty() || c.run_id == q.run_id)
                && (q.session_id.is_empty() || c.session_id == q.session_id)
                && (text.is_empty()
                    || format!("{} {}", c.path, c.trigger)
                        .to_lowercase()
                        .contains(&text))
                && related
                    .as_ref()
                    .is_none_or(|scopes| scopes.contains(&(c.run_id.clone(), c.session_id.clone())))
                && phone_sessions
                    .as_ref()
                    .is_none_or(|ids| ids.contains(&c.id))
        })
        .collect();
    let more = matches.len() > limit as usize;
    let mut captures: Vec<proto::Capture> = matches
        .iter()
        .take(limit as usize)
        .map(|c| (*c).clone())
        .collect();
    super::refresh_capture_files(&mut captures);
    Ok(proto::RecordPage {
        total_matches: matches.len() as u64,
        next_before_id: if more {
            captures.last().map(|c| c.id)
        } else {
            None
        },
        captures,
        ..Default::default()
    })
}
