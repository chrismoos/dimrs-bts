use std::collections::HashSet;

use rusqlite::{OptionalExtension, Row, Transaction, params};
use smpp_core::{Address, Body, MessageBody, Pdu};

use super::records::{ACTIVITY_SMS, activity};
use super::{Store, StoreError, proto};
use crate::operations::ledger::{SmsJob, Submission};
use proto::{SmsMessage, SmsState};

pub(crate) const MESSAGE_TTL_MS: i64 = 24 * 60 * 60 * 1000;
const RETRY_MS: i64 = 30_000;
const MAX_REQUEST_ID_BYTES: usize = 128;
const MAX_LIST: usize = 100;
const MAX_PENDING_PARTS: i64 = 4096;
const IMSI_DIGITS: usize = 15;
const CONCATENATION_8_BITS: i64 = 8;
const CONCATENATION_16_BITS: i64 = 16;
const SMPP_DELIVERED: u8 = smpp_core::pdu::message_state::DELIVERED;
const SMPP_UNDELIVERABLE: u8 = smpp_core::pdu::message_state::UNDELIVERABLE;
const TP_STATUS_DELIVERED: u8 = 0;
const TP_STATUS_UNDELIVERABLE: u8 = 0x40;
const TP_STATUS_REPORT: u8 = 2;
pub(crate) const TP_STATUS_REQUEST: u8 = 0x20;
/// SMPP registered_delivery value that asks for a receipt on every final outcome.
const RECEIPT_EVERY_OUTCOME: i64 = 1;

pub(crate) const RECEIVED_HANDSET: i64 = 1;
pub(crate) const RECEIVED_HUB: i64 = 2;
const RECEIVED_CONSOLE: i64 = 3;
const RECEIVED_CELL: i64 = 4;
const DELIVER_NONE: i64 = 0;
pub(crate) const DELIVER_HANDSET: i64 = 1;
const DELIVER_HUB: i64 = 2;

const OUTGOING_COLUMNS: &str =
    "id,recipient_imsi,source,text,state,attempts,detail,created_unix_ms,updated_unix_ms,network";
const INCOMING_COLUMNS: &str = "id,sender_imsi,destination,text,detail,created_unix_ms,CASE WHEN deliver_via=1 THEN id ELSE forwarded_id END,rp_cause";

fn outgoing_row(r: &Row<'_>) -> rusqlite::Result<SmsMessage> {
    Ok(SmsMessage {
        id: r.get(0)?,
        recipient_imsi: r.get(1)?,
        sender: r.get(2)?,
        text: r.get(3)?,
        state: r.get(4)?,
        attempts: r.get(5)?,
        detail: r.get(6)?,
        created_unix_ms: r.get(7)?,
        updated_unix_ms: r.get(8)?,
        network: r.get(9)?,
    })
}

fn incoming_row(r: &Row<'_>) -> rusqlite::Result<proto::IncomingSms> {
    Ok(proto::IncomingSms {
        id: r.get(0)?,
        sender_imsi: r.get(1)?,
        destination: r.get(2)?,
        text: r.get(3)?,
        detail: r.get(4)?,
        created_unix_ms: r.get(5)?,
        forwarded_sms_id: r.get(6)?,
        rp_cause: r.get(7)?,
    })
}

pub(crate) fn validate_request(request: &proto::SendSmsRequest) -> Result<(), StoreError> {
    if request.request_id.is_empty() || request.request_id.len() > MAX_REQUEST_ID_BYTES {
        return Err(StoreError::Invalid(
            "SMS requires a request ID of at most 128 bytes",
        ));
    }
    dimrs_l3::sms::deliver_segments(&request.sender, &request.text, 0, [0; 7]).map_err(|_| {
        StoreError::Invalid("Invalid SMS address or text. At most 255 SMS segments are supported")
    })?;
    if request.recipient_imsi.len() != IMSI_DIGITS
        || !request.recipient_imsi.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(StoreError::Invalid("SMS recipient must be a 15-digit IMSI"));
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub(crate) struct Concatenation {
    pub reference: u16,
    pub width: i64,
    pub total: u8,
    pub sequence: u8,
}

fn concatenation_header(
    elements: &[dimrs_l3::sms::udh::Element],
) -> Result<Option<Concatenation>, StoreError> {
    use dimrs_l3::sms::udh::Element;
    match elements {
        [] => Ok(None),
        [
            Element::Concatenation8 {
                reference,
                total_parts,
                part,
            },
        ] => Ok(Some(Concatenation {
            reference: u16::from(*reference),
            width: CONCATENATION_8_BITS,
            total: *total_parts,
            sequence: *part,
        })),
        [
            Element::Concatenation16 {
                reference,
                total_parts,
                part,
            },
        ] => Ok(Some(Concatenation {
            reference: *reference,
            width: CONCATENATION_16_BITS,
            total: *total_parts,
            sequence: *part,
        })),
        _ => Err(StoreError::Invalid("Unsupported SMS user data header")),
    }
}

pub(crate) fn concat(tpdu: &dimrs_l3::sms::Tpdu) -> Result<Option<Concatenation>, StoreError> {
    concatenation_header(&tpdu.header_elements)
}

struct Part<'a> {
    network: &'a str,
    source: &'a str,
    destination: &'a str,
    concatenation: &'a Concatenation,
    coding: u8,
    text: &'a str,
    segment_id: Option<i64>,
    receipt: i64,
}

enum Assembly {
    /// The segment was stored. Holds the `sms_parts` row ID.
    Waiting(i64),
    /// The segment was already stored. Holds its `sms_parts` row ID.
    Repeated(i64),
    /// The last segment arrived. Holds its `sms_parts` row ID, the text and every segment row.
    Complete(i64, String, Vec<i64>),
}

fn assemble(tx: &Transaction<'_>, part: &Part<'_>) -> Result<Assembly, StoreError> {
    let c = part.concatenation;
    if c.total == 0 || c.sequence == 0 || c.sequence > c.total {
        return Err(StoreError::Invalid("Invalid SMS multipart numbering"));
    }
    let now = super::super::unix_ms();
    tx.execute(
        "DELETE FROM sms_parts WHERE created_unix_ms < ?1",
        [now - MESSAGE_TTL_MS],
    )?;
    let key = params![
        part.network,
        part.source,
        part.destination,
        c.reference,
        c.width,
        part.coding,
        c.total
    ];
    let previous: Option<(i64, String)> = tx
        .query_row(
            "SELECT id,text FROM sms_parts WHERE network=?1 AND source=?2 AND destination=?3 AND reference=?4 AND reference_width=?5 AND coding=?6 AND total=?7 AND part=?8",
            params![part.network, part.source, part.destination, c.reference, c.width, part.coding, c.total, c.sequence],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((id, text)) = previous {
        if text != part.text {
            return Err(StoreError::Conflict);
        }
        return Ok(Assembly::Repeated(id));
    }
    let count: i64 = tx.query_row("SELECT count(*) FROM sms_parts", [], |r| r.get(0))?;
    if count >= MAX_PENDING_PARTS {
        return Err(StoreError::Invalid("SMS multipart queue is full"));
    }
    tx.execute(
        "INSERT INTO sms_parts(network,source,destination,reference,reference_width,coding,total,part,text,segment_id,receipt,created_unix_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
        params![part.network, part.source, part.destination, c.reference, c.width, part.coding, c.total, c.sequence, part.text, part.segment_id, part.receipt, now],
    )?;
    let id = tx.last_insert_rowid();
    let mut statement = tx.prepare(
        "SELECT text,segment_id FROM sms_parts WHERE network=?1 AND source=?2 AND destination=?3 AND reference=?4 AND reference_width=?5 AND coding=?6 AND total=?7 AND sms_id IS NULL ORDER BY part",
    )?;
    let rows = statement
        .query_map(key, |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if rows.len() != usize::from(c.total) {
        return Ok(Assembly::Waiting(id));
    }
    Ok(Assembly::Complete(
        id,
        rows.iter().map(|r| r.0.as_str()).collect(),
        rows.iter().filter_map(|r| r.1).collect(),
    ))
}

fn finish_assembly(tx: &Transaction<'_>, part: &Part<'_>, sms_id: i64) -> Result<(), StoreError> {
    let c = part.concatenation;
    tx.execute(
        "UPDATE sms_parts SET sms_id=?8 WHERE network=?1 AND source=?2 AND destination=?3 AND reference=?4 AND reference_width=?5 AND coding=?6 AND total=?7 AND sms_id IS NULL",
        params![part.network, part.source, part.destination, c.reference, c.width, part.coding, c.total, sms_id],
    )?;
    Ok(())
}

fn submit_pdu(
    source: &str,
    destination: &str,
    text: &str,
    receipt: bool,
) -> Result<Vec<u8>, StoreError> {
    let (data_coding, bytes) = smpp_core::text::encode(text)
        .map_err(|_| StoreError::Invalid("SMS contains characters outside UCS2"))?;
    let body = MessageBody {
        source: Address::unknown(source),
        destination: Address::unknown(destination),
        data_coding,
        text: bytes,
        registered_delivery: u8::from(receipt),
        ..Default::default()
    };
    smpp_core::encode(&Pdu::request(1, Body::SubmitSm(Box::new(body))))
        .map_err(|_| StoreError::Invalid("SMS cannot be encoded for SMPP"))
}

fn update_state(
    tx: &Transaction<'_>,
    id: i64,
    state: SmsState,
    detail: &str,
    run: &str,
    now: i64,
) -> Result<(), StoreError> {
    let changed = tx.execute(
        "UPDATE sms SET state=?1,detail=?2,updated_unix_ms=?3 WHERE id=?4 AND (state<>?1 OR detail<>?2)",
        params![state as i32, detail, now, id],
    )?;
    if changed > 0 {
        activity(tx, ACTIVITY_SMS, id, state as i32, detail, run, now)?;
    }
    Ok(())
}

/// Stores a handset SMS submission and routes it. Returns the row ID.
pub(crate) fn apply_submission(
    tx: &Transaction<'_>,
    submission: &Submission,
) -> Result<i64, StoreError> {
    let s = submission;
    let now = s.unix_ms;
    let (deliver_via, state, detail, recipient, hub_pdu) = if s.rp_cause.is_some() {
        (DELIVER_NONE, SmsState::Failed, s.detail.clone(), "", None)
    } else if s.concatenation.is_some() {
        (
            DELIVER_NONE,
            SmsState::Queued,
            "Waiting for the remaining SMS segments".to_owned(),
            "",
            None,
        )
    } else if let Some(recipient) = &s.recipient_imsi {
        (
            DELIVER_HANDSET,
            SmsState::Queued,
            "Queued from handset submission".to_owned(),
            recipient.as_str(),
            None,
        )
    } else {
        (
            DELIVER_HUB,
            SmsState::Queued,
            "Queued for hub delivery".to_owned(),
            "",
            Some(submit_pdu(&s.sender, &s.destination, &s.text, true)?),
        )
    };
    tx.execute(
        "INSERT INTO sms(network,received_via,deliver_via,source,destination,sender_imsi,recipient_imsi,text,air_pdu,hub_pdu,state,detail,rp_cause,run_id,session_id,created_unix_ms,updated_unix_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?16)",
        params![s.network, RECEIVED_HANDSET, deliver_via, s.sender, s.destination, s.imsi, recipient, s.text, s.pdu, hub_pdu, state as i32, detail, s.rp_cause, s.run, s.session, now],
    )?;
    let id = tx.last_insert_rowid();
    activity(tx, ACTIVITY_SMS, id, state as i32, &detail, &s.run, now)?;
    let Some(concatenation) = &s.concatenation else {
        return Ok(id);
    };
    let part = Part {
        network: &s.network,
        source: &s.sender,
        destination: &s.destination,
        concatenation,
        coding: s.coding,
        text: &s.text,
        segment_id: Some(id),
        receipt: 0,
    };
    match assemble(tx, &part) {
        Ok(Assembly::Waiting(_)) => {}
        Ok(Assembly::Repeated(_)) | Err(StoreError::Invalid(_) | StoreError::Conflict) => {
            update_state(
                tx,
                id,
                SmsState::Failed,
                "SMS multipart data is invalid or conflicts with a saved segment",
                &s.run,
                now,
            )?;
        }
        Ok(Assembly::Complete(_, text, segments)) => {
            let (deliver_via, recipient, hub_pdu, detail) = match &s.recipient_imsi {
                Some(recipient) => (
                    DELIVER_HANDSET,
                    recipient.as_str(),
                    None,
                    "Queued from handset submission",
                ),
                None => (
                    DELIVER_HUB,
                    "",
                    Some(submit_pdu(&s.sender, &s.destination, &text, true)?),
                    "Queued for hub delivery",
                ),
            };
            tx.execute(
                "INSERT INTO sms(network,received_via,deliver_via,source,destination,sender_imsi,recipient_imsi,text,hub_pdu,state,detail,run_id,session_id,created_unix_ms,updated_unix_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?14)",
                params![s.network, RECEIVED_CELL, deliver_via, s.sender, s.destination, s.imsi, recipient, text, hub_pdu, SmsState::Queued as i32, detail, s.run, s.session, now],
            )?;
            let assembled = tx.last_insert_rowid();
            activity(
                tx,
                ACTIVITY_SMS,
                assembled,
                SmsState::Queued as i32,
                detail,
                &s.run,
                now,
            )?;
            finish_assembly(tx, &part, assembled)?;
            for segment in segments {
                tx.execute(
                    "UPDATE sms SET forwarded_id=?1 WHERE id=?2",
                    params![assembled, segment],
                )?;
                update_state(
                    tx,
                    segment,
                    SmsState::Delivered,
                    &format!("Joined into SMS {assembled}"),
                    &s.run,
                    now,
                )?;
            }
        }
        Err(error) => return Err(error),
    }
    Ok(id)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_status(
    tx: &Transaction<'_>,
    id: i64,
    run: &str,
    state: SmsState,
    detail: &str,
    attempts: u32,
    part_index: u32,
    next_attempt_unix_ms: i64,
    now: i64,
) -> Result<(), StoreError> {
    tx.execute(
        "UPDATE sms SET attempts=?1,part_index=?2,next_attempt_unix_ms=?3,updated_unix_ms=?4 WHERE id=?5",
        params![attempts, part_index, next_attempt_unix_ms, now, id],
    )?;
    update_state(tx, id, state, detail, run, now)
}

/// Queues the TP-SRR status reports handsets asked for once their texts reach a final state.
pub(crate) fn queue_handset_reports(tx: &Transaction<'_>) -> Result<(), StoreError> {
    let mut statement = tx.prepare(
        "SELECT s.id,s.sender_imsi,s.destination,s.air_pdu,s.created_unix_ms,s.network,d.state=?1 FROM sms s JOIN sms d ON d.id=CASE WHEN s.deliver_via=0 THEN s.forwarded_id ELSE s.id END WHERE s.received_via=?3 AND s.receipt_sent=0 AND s.rp_cause IS NULL AND d.state IN (?1,?2)",
    )?;
    let rows = statement
        .query_map(
            params![
                SmsState::Delivered as i32,
                SmsState::Failed as i32,
                RECEIVED_HANDSET
            ],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<Vec<u8>>>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, bool>(6)?,
                ))
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    drop(statement);
    for (id, imsi, destination, raw, created, network, delivered) in rows {
        if let Some(raw) = raw
            && let Ok(dimrs_l3::sms::CpMessage::Data {
                rp: dimrs_l3::sms::RpMessage::Data { tpdu, .. },
                ..
            }) = dimrs_l3::sms::parse(&raw)
            && tpdu.first_octet & TP_STATUS_REQUEST != 0
        {
            let now = super::super::unix_ms();
            let report = dimrs_l3::sms::status_report::StatusReport {
                first_octet: TP_STATUS_REPORT,
                message_reference: tpdu.message_reference.unwrap_or_default(),
                recipient: tpdu.address,
                service_center_timestamp: crate::wall_clock::sms_timestamp(created)
                    .map_err(|_| StoreError::Invalid("SMS report timestamp"))?,
                discharge_timestamp: crate::wall_clock::sms_timestamp(now)
                    .map_err(|_| StoreError::Invalid("SMS report timestamp"))?,
                status: if delivered {
                    TP_STATUS_DELIVERED
                } else {
                    TP_STATUS_UNDELIVERABLE
                },
                parameter_indicators: Vec::new(),
                protocol_identifier: None,
                data_coding_scheme: None,
                user_data: None,
                trailing: Vec::new(),
            }
            .encode()
            .map_err(|_| StoreError::Invalid("SMS report encoding"))?;
            let detail = "Queued handset delivery report";
            let inserted = tx.execute(
                "INSERT INTO sms(request_id,network,received_via,deliver_via,source,destination,recipient_imsi,text,report_tpdu,state,detail,receipt_for,created_unix_ms,updated_unix_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,'Delivery report',?8,?9,?10,?11,?12,?12) ON CONFLICT(request_id) DO NOTHING",
                params![format!("handset-report:{id}"), network, RECEIVED_CELL, DELIVER_HANDSET, destination, imsi, imsi, report, SmsState::Queued as i32, detail, id, now],
            )?;
            if inserted > 0 {
                activity(
                    tx,
                    ACTIVITY_SMS,
                    tx.last_insert_rowid(),
                    SmsState::Queued as i32,
                    detail,
                    "",
                    now,
                )?;
            }
        }
        tx.execute("UPDATE sms SET receipt_sent=1 WHERE id=?1", [id])?;
    }
    Ok(())
}

/// Texts the cell has to deliver to handsets, except those it already has.
pub(crate) fn pending_air(
    connection: &rusqlite::Connection,
    network: &str,
    handed: &HashSet<i64>,
) -> Result<Vec<SmsJob>, StoreError> {
    let mut statement = connection.prepare(&format!(
        "SELECT {OUTGOING_COLUMNS},part_index,report_tpdu,next_attempt_unix_ms FROM sms WHERE deliver_via=?1 AND network=?2 AND state NOT IN (?3,?4) ORDER BY id LIMIT {}",
        MAX_LIST + handed.len()
    ))?;
    let jobs = statement
        .query_map(
            params![
                DELIVER_HANDSET,
                network,
                SmsState::Delivered as i32,
                SmsState::Failed as i32
            ],
            |r| {
                Ok(SmsJob {
                    message: outgoing_row(r)?,
                    part_index: r.get(10)?,
                    report_tpdu: r.get(11)?,
                    next_attempt_unix_ms: r.get(12)?,
                })
            },
        )?
        .filter(|job| {
            job.as_ref()
                .map_or(true, |job| !handed.contains(&job.message.id))
        })
        .take(MAX_LIST)
        .collect::<Result<_, _>>()?;
    Ok(jobs)
}

pub(crate) struct HubJob {
    pub id: i64,
    pub body: MessageBody,
}

impl Store {
    pub(crate) fn queue_sms(
        &mut self,
        request: proto::SendSmsRequest,
    ) -> Result<SmsMessage, StoreError> {
        validate_request(&request)?;
        let tx = self.connection.transaction()?;
        if let Some(previous) = tx
            .query_row(
                &format!("SELECT {OUTGOING_COLUMNS} FROM sms WHERE request_id=?1"),
                [&request.request_id],
                outgoing_row,
            )
            .optional()?
        {
            if previous.recipient_imsi != request.recipient_imsi
                || previous.sender != request.sender
                || previous.text != request.text
            {
                return Err(StoreError::Conflict);
            }
            return Ok(previous);
        }
        let network: Option<String> = tx
            .query_row(
                "SELECT min(network) FROM mobiles WHERE imsi=?1 AND tmsi IS NOT NULL HAVING count(DISTINCT network)=1",
                [&request.recipient_imsi],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        let network = network.ok_or(StoreError::Invalid(
            "SMS recipient has no unique network allocation. Register the handset first",
        ))?;
        let now = super::super::unix_ms();
        let detail = "Queued for handset delivery";
        tx.execute(
            "INSERT INTO sms(request_id,network,received_via,deliver_via,source,destination,recipient_imsi,text,state,detail,created_unix_ms,updated_unix_ms) VALUES (?1,?2,?3,?4,?5,'',?6,?7,?8,?9,?10,?10)",
            params![request.request_id, network, RECEIVED_CONSOLE, DELIVER_HANDSET, request.sender, request.recipient_imsi, request.text, SmsState::Queued as i32, detail, now],
        )?;
        let id = tx.last_insert_rowid();
        activity(
            &tx,
            ACTIVITY_SMS,
            id,
            SmsState::Queued as i32,
            detail,
            "",
            now,
        )?;
        let record = tx.query_row(
            &format!("SELECT {OUTGOING_COLUMNS} FROM sms WHERE id=?1"),
            [id],
            outgoing_row,
        )?;
        tx.commit()?;
        Ok(record)
    }

    pub(crate) fn sms_message(&self, id: i64) -> Result<SmsMessage, StoreError> {
        self.connection
            .query_row(
                &format!("SELECT {OUTGOING_COLUMNS} FROM sms WHERE id=?1 AND deliver_via=?2"),
                params![id, DELIVER_HANDSET],
                outgoing_row,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub(crate) fn incoming_sms_message(&self, id: i64) -> Result<proto::IncomingSms, StoreError> {
        self.connection
            .query_row(
                &format!("SELECT {INCOMING_COLUMNS} FROM sms WHERE id=?1 AND received_via=?2"),
                params![id, RECEIVED_HANDSET],
                incoming_row,
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    pub(crate) fn sms_messages(&self) -> Result<Vec<SmsMessage>, StoreError> {
        Ok(self
            .connection
            .prepare(&format!(
                "SELECT {OUTGOING_COLUMNS} FROM sms WHERE deliver_via=?1 ORDER BY id DESC LIMIT {MAX_LIST}"
            ))?
            .query_map([DELIVER_HANDSET], outgoing_row)?
            .collect::<Result<_, _>>()?)
    }

    pub(crate) fn incoming_sms_messages(&self) -> Result<Vec<proto::IncomingSms>, StoreError> {
        Ok(self
            .connection
            .prepare(&format!(
                "SELECT {INCOMING_COLUMNS} FROM sms WHERE received_via=?1 ORDER BY id DESC LIMIT {MAX_LIST}"
            ))?
            .query_map([RECEIVED_HANDSET], incoming_row)?
            .collect::<Result<_, _>>()?)
    }

    pub(crate) fn pending_air_sms(
        &self,
        network: &str,
        handed: &HashSet<i64>,
    ) -> Result<Vec<SmsJob>, StoreError> {
        pending_air(&self.connection, network, handed)
    }

    pub(crate) fn next_hub_sms(
        &self,
        network: &str,
        allow_receipts: bool,
    ) -> Result<Option<HubJob>, StoreError> {
        let now = super::super::unix_ms();
        self.connection.execute(
            "UPDATE sms SET state=?1,detail='SMS expired before hub delivery',updated_unix_ms=?2 WHERE deliver_via=?3 AND state IN (?4,?5) AND created_unix_ms<?6",
            params![SmsState::Failed as i32, now, DELIVER_HUB, SmsState::Queued as i32, SmsState::Sending as i32, now - MESSAGE_TTL_MS],
        )?;
        let row: Option<(i64, Vec<u8>)> = self
            .connection
            .query_row(
                "SELECT id,hub_pdu FROM sms WHERE deliver_via=?1 AND network=?2 AND state=?3 AND next_attempt_unix_ms<=?4 AND (receipt_for IS NULL OR received_via<>?5 OR ?6) ORDER BY id LIMIT 1",
                params![DELIVER_HUB, network, SmsState::Queued as i32, now, RECEIVED_CELL, allow_receipts],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((id, bytes)) = row else {
            return Ok(None);
        };
        let pdu = smpp_core::decode(&bytes)
            .map_err(|_| StoreError::Invalid("Invalid saved SMPP message"))?;
        let mut body = match pdu.body {
            Body::SubmitSm(body) | Body::DeliverSm(body) => *body,
            _ => return Err(StoreError::Invalid("Invalid saved SMPP command")),
        };
        body.user_message_reference = u16::try_from(id).ok();
        Ok(Some(HubJob { id, body }))
    }

    fn hub_state(
        &mut self,
        id: i64,
        state: SmsState,
        detail: &str,
        retry: bool,
    ) -> Result<(), StoreError> {
        let now = super::super::unix_ms();
        let tx = self.connection.transaction()?;
        if retry {
            tx.execute(
                "UPDATE sms SET next_attempt_unix_ms=?1 WHERE id=?2",
                params![now + RETRY_MS, id],
            )?;
        }
        update_state(&tx, id, state, detail, "", now)?;
        tx.commit()?;
        Ok(())
    }

    pub(crate) fn hub_sms_sending(&mut self, id: i64) -> Result<(), StoreError> {
        self.connection
            .execute("UPDATE sms SET attempts=attempts+1 WHERE id=?1", [id])?;
        self.hub_state(id, SmsState::Sending, "Sending to the SMS hub", false)
    }

    pub(crate) fn hub_sms_result(
        &mut self,
        id: i64,
        status: smpp_core::CommandStatus,
        remote_id: &str,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE sms SET remote_id=?1 WHERE id=?2",
            params![remote_id, id],
        )?;
        if status == smpp_core::CommandStatus::Ok {
            self.hub_state(
                id,
                SmsState::WaitingReport,
                "Accepted by hub. Handset delivery is not yet confirmed",
                false,
            )
        } else if status.is_retryable() {
            self.hub_state(id, SmsState::Queued, "Hub refused the message", true)
        } else {
            self.hub_state(id, SmsState::Failed, "Hub refused the message", false)
        }
    }

    pub(crate) fn retry_hub_sms(&mut self, id: i64) -> Result<(), StoreError> {
        self.hub_state(
            id,
            SmsState::Queued,
            "Connection lost before acknowledgement. Waiting to retry",
            true,
        )
    }

    pub(crate) fn recover_hub_sms(&mut self, network: &str) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE sms SET state=?1 WHERE network=?2 AND deliver_via=?3 AND state=?4",
            params![
                SmsState::Queued as i32,
                network,
                DELIVER_HUB,
                SmsState::Sending as i32
            ],
        )?;
        Ok(())
    }

    /// Stores a text or delivery receipt from the SMS hub. Returns the message ID for the
    /// SMPP response.
    pub(crate) fn receive_hub_sms(
        &mut self,
        network: &str,
        peer: &str,
        body: &MessageBody,
    ) -> Result<String, StoreError> {
        if body.is_delivery_receipt() {
            let receipt = smpp_core::receipt::parse(body)
                .ok_or(StoreError::Invalid("Invalid SMPP delivery receipt"))?;
            let state = receipt.state;
            let id: Option<(i64, i32)> = self
                .connection
                .query_row(
                    "SELECT id,state FROM sms WHERE deliver_via=?1 AND network=?2 AND remote_id=?3 AND source=?4 AND destination=?5",
                    params![DELIVER_HUB, network, receipt.message_id, body.destination.digits, body.source.digits],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((id, current)) = id else {
                return Err(StoreError::Invalid("Unknown SMPP receipt"));
            };
            if smpp_core::pdu::message_state::is_final(state)
                && current == SmsState::WaitingReport as i32
            {
                self.hub_state(
                    id,
                    if state == SMPP_DELIVERED {
                        SmsState::Delivered
                    } else {
                        SmsState::Failed
                    },
                    &format!("Hub delivery report state {state}"),
                    false,
                )?;
            }
            return Ok(String::new());
        }
        let imsi = self
            .imsi_for_number(&body.destination.digits)?
            .ok_or(StoreError::Invalid("Unknown SMS destination number"))?;
        let raw = smpp_core::encode(&Pdu::request(1, Body::SubmitSm(Box::new(body.clone()))))
            .map_err(|_| StoreError::Invalid("Invalid SMPP message"))?;
        let mut bytes = body.text.as_slice();
        let mut concatenation = match (body.sar_reference, body.sar_total, body.sar_sequence) {
            (None, None, None) => None,
            (Some(r), Some(t), Some(s)) => Some(Concatenation {
                reference: r,
                width: CONCATENATION_16_BITS,
                total: t,
                sequence: s,
            }),
            _ => return Err(StoreError::Invalid("Incomplete SMPP SAR parameters")),
        };
        if body.esm_class & smpp_core::esm_class::UDHI != 0 {
            if concatenation.is_some() {
                return Err(StoreError::Invalid("SMPP SAR and UDH cannot be combined"));
            }
            let size = usize::from(
                *bytes
                    .first()
                    .ok_or(StoreError::Invalid("Missing SMS UDH"))?,
            ) + 1;
            if size > bytes.len() {
                return Err(StoreError::Invalid("Truncated SMS UDH"));
            }
            let elements = dimrs_l3::sms::udh::parse(&bytes[1..size])
                .map_err(|_| StoreError::Invalid("Malformed SMS UDH"))?;
            concatenation = concatenation_header(&elements)?;
            bytes = &bytes[size..];
        }
        let text = smpp_core::text::decode_bytes(body.data_coding, bytes)
            .map_err(|_| StoreError::Invalid("Unsupported or malformed SMPP text encoding"))?;
        let receipt = i64::from(body.registered_delivery & smpp_core::pdu::DELIVERY_RECEIPT_MASK);
        let now = super::super::unix_ms();
        let tx = self.connection.transaction()?;
        let insert = |tx: &Transaction<'_>, text: &str, raw: Option<&[u8]>, receipt: i64| {
            dimrs_l3::sms::deliver_segments(&body.source.digits, text, 0, [0; 7])
                .map_err(|_| StoreError::Invalid("SMS text is too long"))?;
            let detail = "Queued from hub";
            tx.execute(
                "INSERT INTO sms(network,received_via,deliver_via,source,destination,recipient_imsi,text,hub_pdu,hub_peer,hub_reference,receipt,state,detail,created_unix_ms,updated_unix_ms) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?14)",
                params![network, RECEIVED_HUB, DELIVER_HANDSET, body.source.digits, body.destination.digits, imsi, text, raw, peer, body.user_message_reference, receipt, SmsState::Queued as i32, detail, now],
            )?;
            let id = tx.last_insert_rowid();
            activity(
                tx,
                ACTIVITY_SMS,
                id,
                SmsState::Queued as i32,
                detail,
                "",
                now,
            )?;
            Ok::<_, StoreError>(id)
        };
        let remote = match concatenation {
            None => {
                if let Some(id) = tx
                    .query_row(
                        "SELECT id FROM sms WHERE received_via=?1 AND hub_peer=?2 AND source=?3 AND destination=?4 AND hub_reference IS ?5 AND hub_pdu=?6 AND created_unix_ms>=?7",
                        params![RECEIVED_HUB, peer, body.source.digits, body.destination.digits, body.user_message_reference, raw, now - MESSAGE_TTL_MS],
                        |r| r.get::<_, i64>(0),
                    )
                    .optional()?
                {
                    return Ok(format!("sms-{id}"));
                }
                format!("sms-{}", insert(&tx, &text, Some(&raw), receipt)?)
            }
            Some(concatenation) => {
                let assembly_network = format!("{network}/hub");
                let part = Part {
                    network: &assembly_network,
                    source: &body.source.digits,
                    destination: &body.destination.digits,
                    concatenation: &concatenation,
                    coding: body.data_coding,
                    text: &text,
                    segment_id: None,
                    receipt,
                };
                match assemble(&tx, &part)? {
                    Assembly::Repeated(id) | Assembly::Waiting(id) => format!("sms-p{id}"),
                    Assembly::Complete(id, text, _) => {
                        let sms = insert(&tx, &text, None, 0)?;
                        finish_assembly(&tx, &part, sms)?;
                        format!("sms-p{id}")
                    }
                }
            }
        };
        tx.commit()?;
        Ok(remote)
    }

    /// Queues the SMPP receipts the hub asked for once its texts reach a final state.
    pub(crate) fn queue_hub_reports(&mut self, network: &str) -> Result<(), StoreError> {
        let tx = self.connection.transaction()?;
        let mut statement = tx.prepare(
            "SELECT id,source,destination,state,receipt FROM sms WHERE received_via=?1 AND network=?2 AND receipt_sent=0 AND state IN (?3,?4)",
        )?;
        let rows = statement
            .query_map(
                params![
                    RECEIVED_HUB,
                    network,
                    SmsState::Delivered as i32,
                    SmsState::Failed as i32
                ],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i32>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                },
            )?
            .collect::<Result<Vec<_>, _>>()?;
        drop(statement);
        let now = super::super::unix_ms();
        for (id, source, destination, state, receipt) in rows {
            let delivered = state == SmsState::Delivered as i32;
            let mut receipts: Vec<(String, i64)> = tx
                .prepare("SELECT id,receipt FROM sms_parts WHERE sms_id=?1 ORDER BY part")?
                .query_map([id], |r| {
                    Ok((format!("sms-p{}", r.get::<_, i64>(0)?), r.get(1)?))
                })?
                .collect::<Result<_, _>>()?;
            if receipts.is_empty() {
                receipts.push((format!("sms-{id}"), receipt));
            }
            for (remote, receipt) in receipts {
                if receipt == 0 || (delivered && receipt != RECEIPT_EVERY_OUTCOME) {
                    continue;
                }
                let body = MessageBody {
                    source: Address::unknown(&destination),
                    destination: Address::unknown(&source),
                    esm_class: smpp_core::esm_class::DELIVERY_RECEIPT,
                    receipted_message_id: Some(remote.clone()),
                    message_state: Some(if delivered {
                        SMPP_DELIVERED
                    } else {
                        SMPP_UNDELIVERABLE
                    }),
                    ..Default::default()
                };
                let pdu = smpp_core::encode(&Pdu::request(1, Body::DeliverSm(Box::new(body))))
                    .map_err(|_| StoreError::Invalid("Invalid SMS receipt"))?;
                tx.execute(
                    "INSERT INTO sms(request_id,network,received_via,deliver_via,source,destination,text,hub_pdu,state,detail,receipt_for,created_unix_ms,updated_unix_ms) VALUES (?1,?2,?3,?4,?5,?6,'Delivery receipt',?7,?8,'Queued hub delivery receipt',?9,?10,?10) ON CONFLICT(request_id) DO NOTHING",
                    params![format!("hub-receipt:{remote}"), network, RECEIVED_CELL, DELIVER_HUB, destination, source, pdu, SmsState::Queued as i32, id, now],
                )?;
            }
            tx.execute("UPDATE sms SET receipt_sent=1 WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
