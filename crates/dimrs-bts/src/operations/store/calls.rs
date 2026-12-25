use prost::Message;
use rusqlite::{OptionalExtension, Row, Transaction, params};

use super::records::{ACTIVITY_CALL, activity};
use super::{Store, StoreError, proto};
use crate::operations::ledger::{self, RecordIds};
use proto::{CallRecord, CallState, DispatchCall, DispatchState, RecordKind};

const MAX_LIST: usize = 100;
const CALL_COLUMNS: &str = "id,imsi,caller_number,state,detail,created_unix_ms,updated_unix_ms,network,mobile_originated,called_number,cancellation_requested";
const DISPATCH_COLUMNS: &str = "id,network,group_id,talker_id,duration_ms,state,detail,created_unix_ms,updated_unix_ms,channel_identifier,responding_individual_id,current_talker_id,cancellation_requested";

fn call_row(r: &Row<'_>) -> rusqlite::Result<CallRecord> {
    Ok(CallRecord {
        id: r.get(0)?,
        recipient_imsi: r.get(1)?,
        caller_number: r.get(2)?,
        state: r.get(3)?,
        detail: r.get(4)?,
        created_unix_ms: r.get(5)?,
        updated_unix_ms: r.get(6)?,
        network: r.get(7)?,
        mobile_originated: r.get(8)?,
        called_number: r.get(9)?,
        cancellation_requested: r.get(10)?,
    })
}

fn dispatch_row(r: &Row<'_>) -> rusqlite::Result<DispatchCall> {
    Ok(DispatchCall {
        id: r.get(0)?,
        network: r.get(1)?,
        group_id: r.get(2)?,
        talker_id: r.get(3)?,
        duration_ms: r.get(4)?,
        state: r.get(5)?,
        detail: r.get(6)?,
        created_unix_ms: r.get(7)?,
        updated_unix_ms: r.get(8)?,
        channel_identifier: r.get(9)?,
        responding_individual_id: r.get(10)?,
        current_talker_id: r.get(11)?,
        cancellation_requested: r.get(12)?,
    })
}

/// Stores the latest state of a call and adds a timeline entry when its state or detail changed.
pub(crate) fn apply_call(
    tx: &Transaction<'_>,
    call: &CallRecord,
    request_id: Option<&str>,
    run: &str,
) -> Result<(), StoreError> {
    let previous: Option<(i32, String)> = tx
        .query_row(
            "SELECT state,detail FROM call_log WHERE id=?1",
            [call.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    tx.execute(
        "INSERT INTO call_log(id,kind,request_id,network,state,detail,mobile_originated,imsi,caller_number,called_number,created_unix_ms,updated_unix_ms,cancellation_requested) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13) ON CONFLICT(id) DO UPDATE SET state=excluded.state,detail=excluded.detail,updated_unix_ms=excluded.updated_unix_ms,cancellation_requested=excluded.cancellation_requested",
        params![call.id, RecordKind::Call as i32, request_id, call.network, call.state, call.detail, call.mobile_originated, call.recipient_imsi, call.caller_number, call.called_number, call.created_unix_ms, call.updated_unix_ms, call.cancellation_requested],
    )?;
    if previous.is_none_or(|(state, detail)| state != call.state || detail != call.detail) {
        activity(
            tx,
            ACTIVITY_CALL,
            call.id,
            call.state,
            &call.detail,
            run,
            call.updated_unix_ms,
        )?;
    }
    Ok(())
}

/// Stores the latest state of a dispatch call and adds a timeline entry when its state or detail
/// changed.
pub(crate) fn apply_dispatch(
    tx: &Transaction<'_>,
    call: &DispatchCall,
    request_id: Option<&str>,
    run: &str,
) -> Result<(), StoreError> {
    let previous: Option<(i32, String)> = tx
        .query_row(
            "SELECT state,detail FROM call_log WHERE id=?1",
            [call.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    tx.execute(
        "INSERT INTO call_log(id,kind,request_id,network,state,detail,group_id,talker_id,duration_ms,channel_identifier,responding_individual_id,current_talker_id,created_unix_ms,updated_unix_ms,cancellation_requested) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15) ON CONFLICT(id) DO UPDATE SET state=excluded.state,detail=excluded.detail,channel_identifier=excluded.channel_identifier,responding_individual_id=excluded.responding_individual_id,current_talker_id=excluded.current_talker_id,updated_unix_ms=excluded.updated_unix_ms,cancellation_requested=excluded.cancellation_requested",
        params![call.id, RecordKind::Dispatch as i32, request_id, call.network, call.state, call.detail, call.group_id, call.talker_id, call.duration_ms, call.channel_identifier, call.responding_individual_id, call.current_talker_id, call.created_unix_ms, call.updated_unix_ms, call.cancellation_requested],
    )?;
    if previous.is_none_or(|(state, detail)| state != call.state || detail != call.detail) {
        activity(
            tx,
            ACTIVITY_CALL,
            call.id,
            call.state,
            &call.detail,
            run,
            call.updated_unix_ms,
        )?;
    }
    Ok(())
}

/// Keeps the newest media sample of each session of a call.
pub(crate) fn apply_media(
    tx: &Transaction<'_>,
    id: i64,
    diagnostics: &proto::MediaDiagnostics,
) -> Result<(), StoreError> {
    let current: Option<Option<Vec<u8>>> = tx
        .query_row("SELECT media FROM call_log WHERE id=?1", [id], |r| r.get(0))
        .optional()?;
    let Some(current) = current else {
        return Ok(());
    };
    let mut samples = current
        .as_deref()
        .map(decode_media)
        .transpose()?
        .unwrap_or_default();
    match samples.iter_mut().find(|sample| {
        sample.run_id == diagnostics.run_id && sample.session_id == diagnostics.session_id
    }) {
        Some(sample) if sample.sampled_unix_ms <= diagnostics.sampled_unix_ms => {
            *sample = diagnostics.clone();
        }
        Some(_) => return Ok(()),
        None => samples.push(diagnostics.clone()),
    }
    let mut bytes = Vec::new();
    for sample in &samples {
        sample
            .encode_length_delimited(&mut bytes)
            .map_err(|_| StoreError::Invalid("media diagnostics cannot be encoded"))?;
    }
    tx.execute(
        "UPDATE call_log SET media=?1 WHERE id=?2",
        params![bytes, id],
    )?;
    Ok(())
}

pub(crate) fn decode_media(mut bytes: &[u8]) -> Result<Vec<proto::MediaDiagnostics>, StoreError> {
    let mut samples = Vec::new();
    while !bytes.is_empty() {
        samples.push(proto::MediaDiagnostics::decode_length_delimited(
            &mut bytes,
        )?);
    }
    Ok(samples)
}

/// Marks every call and dispatch call that has not ended as failed, except those in `keep`.
pub(crate) fn fail_open(tx: &Transaction<'_>, keep: &[i64]) -> Result<(), StoreError> {
    let now = super::super::unix_ms();
    let mut statement = tx.prepare(
        "SELECT id,kind FROM call_log WHERE (kind=?1 AND state NOT IN (?2,?3)) OR (kind=?4 AND state NOT IN (?5,?6))",
    )?;
    let open = statement
        .query_map(
            params![
                RecordKind::Call as i32,
                CallState::Ended as i32,
                CallState::Failed as i32,
                RecordKind::Dispatch as i32,
                DispatchState::Ended as i32,
                DispatchState::Failed as i32
            ],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i32>(1)?)),
        )?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);
    for (id, kind) in open {
        if keep.contains(&id) {
            continue;
        }
        let state = if kind == RecordKind::Call as i32 {
            CallState::Failed as i32
        } else {
            DispatchState::Failed as i32
        };
        tx.execute(
            "UPDATE call_log SET state=?1,detail='Cell stopped',updated_unix_ms=?2 WHERE id=?3",
            params![state, now, id],
        )?;
        activity(tx, ACTIVITY_CALL, id, state, "Cell stopped", "", now)?;
    }
    Ok(())
}

pub(crate) fn link_peer(tx: &Transaction<'_>, id: i64, peer: i64) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE call_log SET peer_id=?1 WHERE id=?2",
        params![peer, id],
    )?;
    Ok(())
}

impl Store {
    pub(crate) fn next_record_id(&self) -> Result<i64, StoreError> {
        Ok(self
            .connection
            .query_row("SELECT COALESCE(max(id),0)+1 FROM call_log", [], |r| {
                r.get(0)
            })?)
    }

    pub(crate) fn call(&self, id: i64) -> Result<CallRecord, StoreError> {
        self.connection
            .query_row(
                &format!("SELECT {CALL_COLUMNS} FROM call_log WHERE id=?1 AND kind=?2"),
                params![id, RecordKind::Call as i32],
                call_row,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub(crate) fn calls(&self) -> Result<Vec<CallRecord>, StoreError> {
        Ok(self
            .connection
            .prepare(&format!(
                "SELECT {CALL_COLUMNS} FROM call_log WHERE kind=?1 ORDER BY id DESC LIMIT {MAX_LIST}"
            ))?
            .query_map([RecordKind::Call as i32], call_row)?
            .collect::<Result<_, _>>()?)
    }

    pub(crate) fn dispatch_call(&self, id: i64) -> Result<DispatchCall, StoreError> {
        self.connection
            .query_row(
                &format!("SELECT {DISPATCH_COLUMNS} FROM call_log WHERE id=?1 AND kind=?2"),
                params![id, RecordKind::Dispatch as i32],
                dispatch_row,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub(crate) fn dispatch_calls(&self) -> Result<Vec<DispatchCall>, StoreError> {
        Ok(self
            .connection
            .prepare(&format!(
                "SELECT {DISPATCH_COLUMNS} FROM call_log WHERE kind=?1 ORDER BY id DESC LIMIT {MAX_LIST}"
            ))?
            .query_map([RecordKind::Dispatch as i32], dispatch_row)?
            .collect::<Result<_, _>>()?)
    }

    fn call_for_request(
        &self,
        kind: RecordKind,
        request_id: &str,
    ) -> Result<Option<i64>, StoreError> {
        Ok(self
            .connection
            .query_row(
                "SELECT id FROM call_log WHERE kind=?1 AND request_id=?2",
                params![kind as i32, request_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Stores a console call request. The cell takes it from the [`ledger::CellLink`] queue.
    pub(crate) fn queue_call(
        &mut self,
        request: proto::StartCallRequest,
        ids: &RecordIds,
    ) -> Result<(CallRecord, bool), StoreError> {
        ledger::validate_call_request(&request)?;
        if let Some(id) = self.call_for_request(RecordKind::Call, &request.request_id)? {
            let previous = self.call(id)?;
            if previous.recipient_imsi != request.recipient_imsi
                || previous.caller_number != request.caller_number
            {
                return Err(StoreError::Conflict);
            }
            return Ok((previous, false));
        }
        let network = self
            .unique_network(&request.recipient_imsi)?
            .ok_or(StoreError::Invalid(
                "Call recipient has no unique network allocation. Register the handset first",
            ))?;
        let record = ledger::queued_call(ids.next(), &request, network);
        self.transaction(|tx| apply_call(tx, &record, Some(&request.request_id), ""))?;
        Ok((record, true))
    }

    /// Stores a console dispatch request. The cell takes it from the [`ledger::CellLink`] queue.
    pub(crate) fn queue_dispatch(
        &mut self,
        request: proto::StartDispatchRequest,
        ids: &RecordIds,
    ) -> Result<(DispatchCall, bool), StoreError> {
        ledger::validate_dispatch_request(&request)?;
        if self.individual_allocated(&request.network, request.talker_id)? {
            return Err(StoreError::Invalid(
                "Dispatch talker ID belongs to a registered phone. Use 16777214 or another ID no phone holds",
            ));
        }
        if let Some(id) = self.call_for_request(RecordKind::Dispatch, &request.request_id)? {
            let previous = self.dispatch_call(id)?;
            if previous.network != request.network
                || previous.group_id != request.group_id
                || previous.talker_id != request.talker_id
                || previous.duration_ms != request.duration_ms
            {
                return Err(StoreError::Conflict);
            }
            return Ok((previous, false));
        }
        if self
            .dispatch_members(&request.network, request.group_id)?
            .is_empty()
        {
            return Err(StoreError::Invalid(
                "Dispatch group has no registered members on that network",
            ));
        }
        let record = ledger::queued_dispatch(ids.next(), &request);
        self.transaction(|tx| apply_dispatch(tx, &record, Some(&request.request_id), ""))?;
        Ok((record, true))
    }

    /// Ends a call or dispatch call the cell never took.
    pub(crate) fn end_queued(&mut self, kind: RecordKind, id: i64) -> Result<(), StoreError> {
        let now = super::super::unix_ms();
        self.transaction(|tx| match kind {
            RecordKind::Call => {
                let mut call = tx.query_row(
                    &format!("SELECT {CALL_COLUMNS} FROM call_log WHERE id=?1"),
                    [id],
                    call_row,
                )?;
                call.state = CallState::Ended as i32;
                call.detail = "Canceled before paging".into();
                call.updated_unix_ms = now;
                apply_call(tx, &call, None, "")
            }
            _ => {
                let mut call = tx.query_row(
                    &format!("SELECT {DISPATCH_COLUMNS} FROM call_log WHERE id=?1"),
                    [id],
                    dispatch_row,
                )?;
                call.state = DispatchState::Ended as i32;
                call.detail = "Cancelled before group paging".into();
                call.updated_unix_ms = now;
                apply_dispatch(tx, &call, None, "")
            }
        })
    }
}
