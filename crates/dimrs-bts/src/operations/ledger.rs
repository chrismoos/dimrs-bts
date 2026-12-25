//! Live registration, call, dispatch and SMS state owned by the radio control thread.
//!
//! The control thread never opens the database. It reads what it needs from memory, receives
//! console requests through [`CellLink`], and reports every change as an [`Outcome`] that the
//! operations thread writes to the database.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use crossbeam_channel::{Receiver, Sender, TrySendError};
use dimrs_l3::registration::MobileIdentity;

use super::StoreError;
use super::proto::{
    self, CallRecord, CallState, DispatchCall, DispatchState, IdentityKind, RecordKind,
    Registration, RegistrationService, RegistrationState, SmsMessage, SmsState, Subscriber,
};
use crate::BtsConfig;

const IMSI_DIGITS: usize = 15;
const MCC_DIGITS: usize = 3;
const LAST_PHONE_INDIVIDUAL_ID: u32 = crate::control::NETWORK_TALKER_ID - 1;
const TMSI_PREFIX: u32 = 0x7000_0000;
const MAX_REQUEST_ID_BYTES: usize = 128;
const MAX_CALLER_DIGITS: usize = 20;
const MAX_NETWORK_BYTES: usize = 16;
const MIN_DISPATCH_DURATION_MS: u32 = 1000;
const MAX_LIST: usize = 100;
const SMS_RETRY_MS: i64 = 30_000;
const OUTCOME_CAPACITY: usize = 4096;
const MAX_OUTCOME_BACKLOG: usize = 65_536;
const MAX_FINISHED_RECORDS: usize = 256;
const MAX_REMEMBERED_SUBMISSIONS: usize = 256;
const COMMAND_CAPACITY: usize = 256;
const MAX_REMEMBERED_MOBILE_REQUESTS: usize = 64;

pub(crate) enum Admission {
    Allowed(Box<Registration>),
    IdentityRequired,
    Rejected(&'static str),
}

pub(crate) fn identity_key(identity: &MobileIdentity) -> (IdentityKind, String) {
    match identity {
        MobileIdentity::Imsi(value) => (IdentityKind::Imsi, value.clone()),
        MobileIdentity::Imei(value) => (IdentityKind::Imei, value.clone()),
        MobileIdentity::Tmsi(value) | MobileIdentity::TmsiEncoded { tmsi: value, .. } => {
            (IdentityKind::Tmsi, format!("{value:08X}"))
        }
        MobileIdentity::Individual(value)
        | MobileIdentity::IndividualEncoded {
            individual_id: value,
            ..
        } => (IdentityKind::Individual, format!("{value:06X}")),
    }
}

fn numeric_identity(identity: &MobileIdentity) -> Option<u32> {
    match identity {
        MobileIdentity::Tmsi(v)
        | MobileIdentity::TmsiEncoded { tmsi: v, .. }
        | MobileIdentity::Individual(v)
        | MobileIdentity::IndividualEncoded {
            individual_id: v, ..
        } => Some(*v),
        _ => None,
    }
}

pub(crate) fn network_code(config: &BtsConfig) -> String {
    format!(
        "{:03}-{:0width$}",
        config.cell.mcc,
        config.cell.ndc,
        width = usize::from(config.cell.ndc_digits)
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mobile {
    pub network: String,
    pub identity_kind: IdentityKind,
    pub identity: String,
    pub imsi: String,
    pub tmsi: u32,
    pub individual_id: u32,
    pub imei: String,
}

impl Mobile {
    fn matches(&self, kind: IdentityKind, value: &str, numeric: Option<u32>) -> bool {
        (self.identity_kind == kind && self.identity == value)
            || (kind == IdentityKind::Imsi && self.imsi == value)
            || (kind == IdentityKind::Tmsi && numeric == Some(self.tmsi))
            || (kind == IdentityKind::Individual && numeric == Some(self.individual_id))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SmsJob {
    pub message: SmsMessage,
    pub part_index: u32,
    pub report_tpdu: Option<Vec<u8>>,
    pub next_attempt_unix_ms: i64,
}

/// What the cell needs from the database when it starts.
#[derive(Default)]
pub(crate) struct Seed {
    pub subscribers: Vec<Subscriber>,
    pub mobiles: Vec<Mobile>,
    pub registrations: Vec<Registration>,
    pub sms: Vec<SmsJob>,
}

pub(crate) enum Command {
    Subscriber(Box<Subscriber>),
    CancelCall(i64),
    CancelDispatch(i64),
    Sms(Box<SmsJob>),
}

pub(crate) struct IncomingSubmission<'a> {
    pub imsi: &'a str,
    pub network: &'a str,
    pub run: &'a str,
    pub session: &'a str,
    pub transaction: u8,
    pub reference: u8,
    pub pdu: &'a [u8],
    pub tpdu: &'a dimrs_l3::sms::Tpdu,
}

/// An accepted or rejected handset SMS submission, for the operations thread to store and route.
#[derive(Clone, Debug)]
pub(crate) struct Submission {
    pub imsi: String,
    pub network: String,
    pub run: String,
    pub session: String,
    pub pdu: Vec<u8>,
    pub sender: String,
    pub destination: String,
    pub recipient_imsi: Option<String>,
    pub text: String,
    pub rp_cause: Option<u8>,
    pub detail: String,
    pub concatenation: Option<super::store::sms::Concatenation>,
    pub coding: u8,
    pub unix_ms: i64,
}

#[derive(Clone, Debug)]
pub(crate) enum Outcome {
    /// A cell started. `handed` holds the SMS it already has.
    Run {
        network: String,
        handed: std::collections::HashSet<i64>,
    },
    Call(CallRecord),
    Dispatch(DispatchCall),
    Sms {
        id: i64,
        run: String,
        state: SmsState,
        detail: String,
        attempts: u32,
        part_index: u32,
        next_attempt_unix_ms: i64,
        unix_ms: i64,
    },
    Submission(Box<Submission>),
    Mobile(Mobile),
    Registration(Box<Registration>),
    Session {
        kind: RecordKind,
        id: i64,
        run: String,
        session: String,
        role: String,
    },
    DispatchTalker {
        run: String,
        session: String,
        network: String,
        individual_id: u32,
    },
    Media {
        id: i64,
        diagnostics: Box<proto::MediaDiagnostics>,
    },
    /// Two call records that are the legs of one call.
    Peer {
        id: i64,
        peer: i64,
    },
}

#[derive(Default)]
struct Requests {
    calls: Vec<CallRecord>,
    dispatch: Vec<DispatchCall>,
}

#[derive(Default)]
struct Link {
    commands: Option<Sender<Command>>,
    requests: Requests,
}

/// The connection between the console and the running cell.
///
/// The console and the operations thread hold the lock only to move in-memory values. The control
/// thread takes it with `try_lock`, so it never waits on another thread.
#[derive(Clone, Default)]
pub(crate) struct CellLink(Arc<Mutex<Link>>);

impl CellLink {
    fn lock(&self) -> std::sync::MutexGuard<'_, Link> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
    /// Sends a command to the running cell. Returns false when no cell is running.
    pub fn send(&self, command: Command) -> bool {
        let link = self.lock();
        let Some(sender) = &link.commands else {
            return false;
        };
        match sender.try_send(command) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => {
                log::warn!("cell command queue full; command dropped");
                false
            }
            Err(TrySendError::Disconnected(_)) => false,
        }
    }
    pub fn is_attached(&self) -> bool {
        self.lock().commands.is_some()
    }
    pub fn queue_call(&self, record: CallRecord) {
        self.lock().requests.calls.push(record);
    }
    pub fn queue_dispatch(&self, record: DispatchCall) {
        self.lock().requests.dispatch.push(record);
    }
    pub fn take_call(&self, id: i64) -> Option<CallRecord> {
        let mut link = self.lock();
        let index = link.requests.calls.iter().position(|call| call.id == id)?;
        Some(link.requests.calls.remove(index))
    }
    pub fn take_dispatch(&self, id: i64) -> Option<DispatchCall> {
        let mut link = self.lock();
        let index = link
            .requests
            .dispatch
            .iter()
            .position(|call| call.id == id)?;
        Some(link.requests.dispatch.remove(index))
    }
    pub fn queued_ids(&self) -> Vec<i64> {
        let link = self.lock();
        link.requests
            .calls
            .iter()
            .map(|call| call.id)
            .chain(link.requests.dispatch.iter().map(|call| call.id))
            .collect()
    }
    pub(crate) fn attach(&self) -> Receiver<Command> {
        let (sender, receiver) = crossbeam_channel::bounded(COMMAND_CAPACITY);
        self.lock().commands = Some(sender);
        receiver
    }
    pub(crate) fn detach(&self) {
        self.lock().commands = None;
    }
    fn try_take(&self) -> Option<Requests> {
        let mut link = self.0.try_lock().ok()?;
        if link.requests.calls.is_empty() && link.requests.dispatch.is_empty() {
            return None;
        }
        Some(std::mem::take(&mut link.requests))
    }
}

/// Record IDs for calls and dispatch calls, shared by the console and the cell.
#[derive(Clone)]
pub(crate) struct RecordIds(Arc<AtomicI64>);

impl RecordIds {
    pub fn starting_at(next: i64) -> Self {
        Self(Arc::new(AtomicI64::new(next.max(1))))
    }
    pub fn next(&self) -> i64 {
        self.0.fetch_add(1, Ordering::Relaxed)
    }
}

/// Outcomes for the operations thread. The cell never blocks on a full queue: it keeps a local
/// backlog and retries on its next call.
struct Outbox {
    sender: Option<Sender<Outcome>>,
    backlog: VecDeque<Outcome>,
}

impl Outbox {
    fn emit(&mut self, outcome: Outcome) {
        if self.sender.is_none() {
            return;
        }
        self.backlog.push_back(outcome);
        self.flush();
    }
    fn flush(&mut self) {
        let Some(sender) = &self.sender else {
            return;
        };
        while let Some(outcome) = self.backlog.pop_front() {
            match sender.try_send(outcome) {
                Ok(()) => {}
                Err(TrySendError::Full(outcome)) => {
                    self.backlog.push_front(outcome);
                    break;
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.backlog.clear();
                    self.sender = None;
                    return;
                }
            }
        }
        if self.backlog.len() > MAX_OUTCOME_BACKLOG {
            log::error!(
                "operations thread is not keeping up: dropping {} stored outcomes",
                self.backlog.len() - MAX_OUTCOME_BACKLOG
            );
            while self.backlog.len() > MAX_OUTCOME_BACKLOG {
                self.backlog.pop_front();
            }
        }
    }
}

pub(crate) fn outcome_channel() -> (Sender<Outcome>, Receiver<Outcome>) {
    crossbeam_channel::bounded(OUTCOME_CAPACITY)
}

pub(crate) struct Ledger {
    run: String,
    hub_enabled: bool,
    subscribers: BTreeMap<i64, Subscriber>,
    next_subscriber: i64,
    mobiles: Vec<Mobile>,
    registrations: BTreeMap<(String, u32, i32), Registration>,
    calls: BTreeMap<i64, CallRecord>,
    dispatch: BTreeMap<i64, DispatchCall>,
    sms: BTreeMap<i64, SmsJob>,
    next_sms: i64,
    call_requests: HashMap<String, i64>,
    dispatch_requests: HashMap<String, i64>,
    /// Recent group call requests from handsets, keyed by slot, talker and group, so a
    /// repeated request is not a second call.
    mobile_requests: VecDeque<(u64, u32, u32)>,
    #[cfg(test)]
    sms_requests: HashMap<String, i64>,
    submissions: VecDeque<(String, Option<u8>)>,
    incoming: VecDeque<proto::IncomingSms>,
    ids: RecordIds,
    outbox: Outbox,
    link: Option<CellLink>,
    commands: Option<Receiver<Command>>,
}

impl Ledger {
    /// A ledger that reports nothing, for a cell without the operations console.
    pub fn detached() -> Self {
        Self::new(
            "unmanaged".into(),
            None,
            false,
            Seed::default(),
            RecordIds::starting_at(1),
            None,
            None,
        )
    }

    pub(crate) fn new(
        run: String,
        network: Option<String>,
        hub_enabled: bool,
        seed: Seed,
        ids: RecordIds,
        outcomes: Option<Sender<Outcome>>,
        link: Option<CellLink>,
    ) -> Self {
        let commands = link.as_ref().map(CellLink::attach);
        let mut ledger = Self {
            run,
            hub_enabled,
            subscribers: BTreeMap::new(),
            next_subscriber: 1,
            mobiles: seed.mobiles,
            registrations: BTreeMap::new(),
            calls: BTreeMap::new(),
            dispatch: BTreeMap::new(),
            sms: BTreeMap::new(),
            next_sms: 1,
            call_requests: HashMap::new(),
            dispatch_requests: HashMap::new(),
            mobile_requests: VecDeque::new(),
            #[cfg(test)]
            sms_requests: HashMap::new(),
            submissions: VecDeque::new(),
            incoming: VecDeque::new(),
            ids,
            outbox: Outbox {
                sender: outcomes,
                backlog: VecDeque::new(),
            },
            link,
            commands,
        };
        for subscriber in seed.subscribers {
            ledger.next_subscriber = ledger.next_subscriber.max(subscriber.id + 1);
            ledger.subscribers.insert(subscriber.id, subscriber);
        }
        for registration in seed.registrations {
            ledger.registrations.insert(
                (
                    registration.network.clone(),
                    registration.individual_id,
                    registration.service,
                ),
                registration,
            );
        }
        for job in seed.sms {
            ledger.next_sms = ledger.next_sms.max(job.message.id + 1);
            ledger.sms.insert(job.message.id, job);
        }
        if let Some(network) = network {
            let handed = ledger.sms.keys().copied().collect();
            ledger.outbox.emit(Outcome::Run { network, handed });
        }
        ledger
    }

    pub fn run(&self) -> &str {
        &self.run
    }

    /// Applies console commands and takes queued console requests. Never blocks.
    pub fn sync(&mut self) {
        self.outbox.flush();
        if let Some(requests) = self.link.as_ref().and_then(CellLink::try_take) {
            for record in requests.calls {
                self.calls.insert(record.id, record);
            }
            for record in requests.dispatch {
                self.dispatch.insert(record.id, record);
            }
        }
        let Some(commands) = &self.commands else {
            return;
        };
        let pending: Vec<Command> = commands.try_iter().collect();
        for command in pending {
            match command {
                Command::Subscriber(subscriber) => {
                    let current = self.subscribers.get(&subscriber.id);
                    if current.is_none_or(|current| current.revision <= subscriber.revision) {
                        self.subscribers.insert(subscriber.id, *subscriber);
                    }
                }
                Command::CancelCall(id) => {
                    if self.calls.contains_key(&id) {
                        let _ = self.cancel_call(id);
                    }
                }
                Command::CancelDispatch(id) => {
                    if self.dispatch.contains_key(&id) {
                        let _ = self.cancel_dispatch(id);
                    }
                }
                Command::Sms(job) => {
                    self.next_sms = self.next_sms.max(job.message.id + 1);
                    self.sms.entry(job.message.id).or_insert(*job);
                }
            }
        }
    }

    /// Ends console requests the cell had not finished. The next run does not resume them.
    pub fn close(&mut self) {
        self.sync();
        let now = super::unix_ms();
        let open: Vec<i64> = self
            .calls
            .values()
            .filter(|call| !call_finished(call.state))
            .map(|call| call.id)
            .collect();
        for id in open {
            let call = self.calls.get_mut(&id).expect("open call exists");
            call.state = CallState::Failed as i32;
            call.detail = "Cell stopped".into();
            call.updated_unix_ms = now;
            let record = call.clone();
            self.outbox.emit(Outcome::Call(record));
        }
        let open: Vec<i64> = self
            .dispatch
            .values()
            .filter(|call| !dispatch_finished(call.state))
            .map(|call| call.id)
            .collect();
        for id in open {
            let call = self.dispatch.get_mut(&id).expect("open dispatch exists");
            call.state = DispatchState::Failed as i32;
            call.detail = "Cell stopped".into();
            call.updated_unix_ms = now;
            let record = call.clone();
            self.outbox.emit(Outcome::Dispatch(record));
        }
        self.outbox.flush();
        if let Some(link) = &self.link {
            link.detach();
        }
    }

    // Directory

    fn subscriber_for(&self, candidates: &[(IdentityKind, &str)]) -> Option<&Subscriber> {
        let mut matches: Vec<&Subscriber> = self
            .subscribers
            .values()
            .filter(|subscriber| {
                !subscriber.deleted
                    && candidates.iter().any(|(kind, value)| {
                        !value.is_empty()
                            && subscriber.identity_kind == *kind as i32
                            && subscriber.identity == *value
                    })
            })
            .collect();
        matches.sort_by_key(|subscriber| (subscriber.enabled, subscriber.id));
        matches.first().copied()
    }

    pub(crate) fn subscribers(&self) -> Result<Vec<Subscriber>, StoreError> {
        Ok(self
            .subscribers
            .values()
            .filter(|subscriber| !subscriber.deleted)
            .cloned()
            .collect())
    }

    fn imei_imsi(&self, imei: &str) -> Option<String> {
        self.mobiles
            .iter()
            .rev()
            .find(|mobile| mobile.imei == imei && !mobile.imsi.is_empty())
            .map(|mobile| mobile.imsi.clone())
    }

    /// The IMSI a dialed number reaches. An IMEI subscriber is reached through the IMSI most
    /// recently reported with that IMEI, so it has no route until the phone has reported both.
    pub(crate) fn imsi_for_number(&self, number: &str) -> Result<Option<String>, StoreError> {
        let number = number.strip_prefix('+').unwrap_or(number);
        let Some(subscriber) = self.subscribers.values().find(|subscriber| {
            !subscriber.deleted
                && !subscriber.phone_number.is_empty()
                && subscriber.phone_number.trim_start_matches('+') == number
                && (subscriber.identity_kind == IdentityKind::Imsi as i32
                    || subscriber.identity_kind == IdentityKind::Imei as i32)
        }) else {
            return Ok(None);
        };
        if subscriber.identity_kind == IdentityKind::Imsi as i32 {
            return Ok(Some(subscriber.identity.clone()));
        }
        Ok(self.imei_imsi(&subscriber.identity))
    }

    pub(crate) fn number_for_imsi(&self, imsi: &str) -> Result<Option<String>, StoreError> {
        let imei = self
            .mobiles
            .iter()
            .rev()
            .find(|mobile| mobile.imsi == imsi && !mobile.imei.is_empty())
            .map(|mobile| mobile.imei.as_str());
        let mut matches: Vec<&Subscriber> = self
            .subscribers
            .values()
            .filter(|subscriber| {
                !subscriber.deleted
                    && subscriber.enabled
                    && !subscriber.phone_number.is_empty()
                    && ((subscriber.identity_kind == IdentityKind::Imsi as i32
                        && subscriber.identity == imsi)
                        || (subscriber.identity_kind == IdentityKind::Imei as i32
                            && Some(subscriber.identity.as_str()) == imei))
            })
            .collect();
        matches.sort_by_key(|subscriber| subscriber.identity_kind != IdentityKind::Imsi as i32);
        Ok(matches
            .first()
            .map(|subscriber| subscriber.phone_number.clone()))
    }

    pub(crate) fn sms_tmsi(&self, network: &str, imsi: &str) -> Result<u32, StoreError> {
        self.mobiles
            .iter()
            .find(|mobile| mobile.network == network && mobile.imsi == imsi)
            .map(|mobile| mobile.tmsi)
            .ok_or(StoreError::NotFound)
    }

    fn unique_network(&self, imsi: &str) -> Option<String> {
        let mut networks: Vec<&str> = self
            .mobiles
            .iter()
            .filter(|mobile| mobile.imsi == imsi)
            .map(|mobile| mobile.network.as_str())
            .collect();
        networks.sort_unstable();
        networks.dedup();
        match networks.as_slice() {
            [network] => Some((*network).into()),
            _ => None,
        }
    }

    // Registration

    pub(crate) fn admit_registration(
        &mut self,
        config: &BtsConfig,
        identity: &MobileIdentity,
    ) -> Result<Admission, StoreError> {
        let network = network_code(config);
        let (kind, value) = identity_key(identity);
        let numeric = numeric_identity(identity);
        let mobile = self
            .mobiles
            .iter()
            .find(|mobile| mobile.network == network && mobile.matches(kind, &value, numeric))
            .cloned();
        if mobile.is_none() && matches!(kind, IdentityKind::Tmsi | IdentityKind::Individual) {
            return Ok(Admission::IdentityRequired);
        }
        let primary_kind = mobile.as_ref().map_or(kind, |m| m.identity_kind);
        let primary_identity = mobile
            .as_ref()
            .map_or(value.as_str(), |m| m.identity.as_str());
        let imsi = mobile.as_ref().map_or("", |m| m.imsi.as_str());
        let subscriber = self
            .subscriber_for(&[
                (primary_kind, primary_identity),
                (IdentityKind::Imsi, imsi),
                (kind, value.as_str()),
            ])
            .map(|subscriber| (subscriber.id, subscriber.enabled));
        if subscriber.is_some_and(|(_, enabled)| !enabled) {
            return Ok(Admission::Rejected("subscriber disabled"));
        }
        if subscriber.is_none() && !config.registration.allow_unknown {
            return Ok(Admission::Rejected("subscriber is not provisioned"));
        }
        let mobile = match mobile {
            Some(mobile) => mobile,
            None => {
                let individual_id = self
                    .mobiles
                    .iter()
                    .filter(|mobile| mobile.network == network)
                    .map(|mobile| mobile.individual_id)
                    .max()
                    .unwrap_or(0)
                    + 1;
                if individual_id > LAST_PHONE_INDIVIDUAL_ID {
                    return Err(StoreError::Invalid("individual ID allocation exhausted"));
                }
                let imsi = match identity {
                    MobileIdentity::Imsi(imsi) => imsi.clone(),
                    _ => format!(
                        "{:03}{:0width$}{:0suffix$}",
                        config.cell.mcc,
                        config.cell.ndc,
                        individual_id,
                        width = usize::from(config.cell.ndc_digits),
                        suffix = IMSI_DIGITS - MCC_DIGITS - usize::from(config.cell.ndc_digits)
                    ),
                };
                let mobile = Mobile {
                    network: network.clone(),
                    identity_kind: kind,
                    identity: value,
                    imsi,
                    tmsi: TMSI_PREFIX | individual_id,
                    individual_id,
                    imei: String::new(),
                };
                self.mobiles.push(mobile.clone());
                self.outbox.emit(Outcome::Mobile(mobile.clone()));
                mobile
            }
        };
        Ok(Admission::Allowed(Box::new(Registration {
            id: i64::from(mobile.individual_id),
            identity_kind: mobile.identity_kind as i32,
            identity: mobile.identity,
            network,
            imsi: mobile.imsi,
            tmsi: mobile.tmsi,
            individual_id: mobile.individual_id,
            group_ids: config.registration.group_ids.clone(),
            subscriber_id: subscriber.map(|(id, _)| id),
            ..Default::default()
        })))
    }

    pub(crate) fn registration(&mut self, record: &Registration) -> Result<(), StoreError> {
        self.registrations.insert(
            (record.network.clone(), record.individual_id, record.service),
            record.clone(),
        );
        self.outbox
            .emit(Outcome::Registration(Box::new(record.clone())));
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn registrations(&self) -> Result<Vec<Registration>, StoreError> {
        Ok(self.registrations.values().cloned().collect())
    }

    pub(crate) fn renew_dispatch_registration(
        &mut self,
        config: &BtsConfig,
        request: dimrs_l3::renewal::RegistrationRenewal,
        run: &str,
    ) -> Result<bool, StoreError> {
        let own_network = dimrs_l3::ie::NetworkCode::from_digits(
            config.cell.mcc,
            config.cell.ndc,
            config.cell.ndc_digits,
        )
        .map_err(|_| StoreError::Invalid("invalid configured network code"))?;
        if request.network != own_network || request.individual_id == 0 {
            return Ok(false);
        }
        let Admission::Allowed(allocation) =
            self.admit_registration(config, &MobileIdentity::Individual(request.individual_id))?
        else {
            return Ok(false);
        };
        let key = (
            allocation.network.clone(),
            allocation.individual_id,
            RegistrationService::Dispatch as i32,
        );
        let Some(mut record) = self
            .registrations
            .get(&key)
            .filter(|record| record.state == RegistrationState::Registered as i32)
            .cloned()
        else {
            return Ok(false);
        };
        record.run_id = run.into();
        record.unix_ms = super::unix_ms();
        record.detail = format!(
            "Registration renewed from location area {}",
            request.local_lai
        );
        self.registration(&record)?;
        Ok(true)
    }

    pub(crate) fn equipment_identity(
        &mut self,
        record: &Registration,
        imei: &str,
    ) -> Result<(), StoreError> {
        if imei.len() != IMSI_DIGITS || !imei.bytes().all(|b| b.is_ascii_digit()) {
            return Err(StoreError::Invalid(
                "IMEI must contain exactly 15 decimal digits",
            ));
        }
        let Some(mobile) = self
            .mobiles
            .iter_mut()
            .find(|mobile| mobile.network == record.network && mobile.imsi == record.imsi)
        else {
            return Err(StoreError::NotFound);
        };
        if mobile.imei != imei {
            mobile.imei = imei.into();
            let mobile = mobile.clone();
            self.outbox.emit(Outcome::Mobile(mobile));
        }
        Ok(())
    }

    pub(crate) fn detach_registration(
        &mut self,
        network: &str,
        identity: &MobileIdentity,
        service: RegistrationService,
        run: &str,
    ) -> Result<usize, StoreError> {
        let (kind, value) = identity_key(identity);
        let numeric = numeric_identity(identity);
        let individuals: Vec<u32> = self
            .mobiles
            .iter()
            .filter(|mobile| mobile.network == network && mobile.matches(kind, &value, numeric))
            .map(|mobile| mobile.individual_id)
            .collect();
        let mut changed = 0;
        for individual_id in individuals {
            let key = (network.to_owned(), individual_id, service as i32);
            let Some(mut record) = self.registrations.get(&key).cloned() else {
                continue;
            };
            if record.state == RegistrationState::Detached as i32 {
                continue;
            }
            record.state = RegistrationState::Detached as i32;
            record.detail =
                "Handset detach received. Identity allocation retained for registration".into();
            record.run_id = run.into();
            record.session_id.clear();
            record.unix_ms = super::unix_ms();
            self.registration(&record)?;
            changed += 1;
        }
        Ok(changed)
    }

    pub(crate) fn dispatch_members(
        &self,
        network: &str,
        group_id: u32,
    ) -> Result<Vec<u32>, StoreError> {
        let mut members: Vec<u32> = self
            .registrations
            .values()
            .filter(|record| {
                record.network == network
                    && record.service == RegistrationService::Dispatch as i32
                    && record.state == RegistrationState::Registered as i32
                    && record.group_ids.contains(&group_id)
            })
            .map(|record| record.individual_id)
            .collect();
        members.sort_unstable();
        members.dedup();
        Ok(members)
    }

    // Records

    fn session(&mut self, kind: RecordKind, id: i64, run: &str, session: String, role: &str) {
        self.outbox.emit(Outcome::Session {
            kind,
            id,
            run: run.into(),
            session,
            role: role.into(),
        });
    }

    pub(crate) fn link_record_assignment(
        &mut self,
        kind: RecordKind,
        id: i64,
        run: &str,
        assignment: &crate::control::Assignment,
    ) -> Result<(), StoreError> {
        let session = super::assignment_session(run, assignment);
        let role = if assignment.channel_type == dimrs_l3::ie::ChannelType::TchSingleUser {
            "Traffic"
        } else {
            "Control"
        };
        self.session(kind, id, run, session, role);
        Ok(())
    }

    pub(crate) fn link_records(&mut self, id: i64, peer: i64) -> Result<(), StoreError> {
        self.outbox.emit(Outcome::Peer { id, peer });
        Ok(())
    }

    pub(crate) fn record_media(
        &mut self,
        kind: RecordKind,
        id: i64,
        run: &str,
        diagnostics: &proto::MediaDiagnostics,
    ) -> Result<(), StoreError> {
        match kind {
            RecordKind::Call => {
                self.call(id)?;
            }
            RecordKind::Dispatch => {
                self.dispatch_call(id)?;
            }
            _ => {
                return Err(StoreError::Invalid(
                    "media diagnostics require a call or PTT record",
                ));
            }
        }
        if run.is_empty() || diagnostics.session_id.is_empty() || diagnostics.sampled_unix_ms <= 0 {
            return Err(StoreError::Invalid(
                "media diagnostics require a run, session and sample time",
            ));
        }
        let mut diagnostics = diagnostics.clone();
        diagnostics.run_id = run.into();
        self.outbox.emit(Outcome::Media {
            id,
            diagnostics: Box::new(diagnostics),
        });
        Ok(())
    }

    fn prune_finished(&mut self) {
        let finished: Vec<i64> = self
            .calls
            .values()
            .filter(|call| call_finished(call.state))
            .map(|call| call.id)
            .collect();
        for id in finished
            .iter()
            .take(finished.len().saturating_sub(MAX_FINISHED_RECORDS))
        {
            self.calls.remove(id);
        }
        let finished: Vec<i64> = self
            .dispatch
            .values()
            .filter(|call| dispatch_finished(call.state))
            .map(|call| call.id)
            .collect();
        for id in finished
            .iter()
            .take(finished.len().saturating_sub(MAX_FINISHED_RECORDS))
        {
            self.dispatch.remove(id);
        }
        let finished: Vec<i64> = self
            .sms
            .values()
            .filter(|job| sms_finished(job.message.state))
            .map(|job| job.message.id)
            .collect();
        for id in finished
            .iter()
            .take(finished.len().saturating_sub(MAX_FINISHED_RECORDS))
        {
            self.sms.remove(id);
        }
    }

    // Calls

    pub(crate) fn queue_call(
        &mut self,
        request: proto::StartCallRequest,
    ) -> Result<CallRecord, StoreError> {
        validate_call_request(&request)?;
        if let Some(previous) = self
            .call_requests
            .get(&request.request_id)
            .and_then(|id| self.calls.get(id))
        {
            if previous.recipient_imsi != request.recipient_imsi
                || previous.caller_number != request.caller_number
            {
                return Err(StoreError::Conflict);
            }
            return Ok(previous.clone());
        }
        let network = self
            .unique_network(&request.recipient_imsi)
            .ok_or(StoreError::Invalid(
                "Call recipient has no unique network allocation. Register the handset first",
            ))?;
        let record = queued_call(self.ids.next(), &request, network);
        self.calls.insert(record.id, record.clone());
        self.call_requests
            .insert(request.request_id.clone(), record.id);
        self.outbox.emit(Outcome::Call(record.clone()));
        Ok(record)
    }

    pub(crate) fn originate_call(
        &mut self,
        imsi: &str,
        called_number: &str,
        network: &str,
        _run: &str,
        request_id: &str,
    ) -> Result<CallRecord, StoreError> {
        if !self
            .mobiles
            .iter()
            .any(|mobile| mobile.imsi == imsi && mobile.network == network)
        {
            return Err(StoreError::Invalid(
                "Outgoing call requires a registered handset",
            ));
        }
        if let Some(previous) = self
            .call_requests
            .get(request_id)
            .and_then(|id| self.calls.get(id))
        {
            if !previous.mobile_originated
                || previous.recipient_imsi != imsi
                || previous.network != network
                || previous.called_number != called_number
            {
                return Err(StoreError::Conflict);
            }
            return Ok(previous.clone());
        }
        let now = super::unix_ms();
        let record = CallRecord {
            id: self.ids.next(),
            recipient_imsi: imsi.into(),
            network: network.into(),
            state: CallState::Setup as i32,
            detail: "Handset originated call setup".into(),
            created_unix_ms: now,
            updated_unix_ms: now,
            mobile_originated: true,
            called_number: called_number.into(),
            ..Default::default()
        };
        self.calls.insert(record.id, record.clone());
        self.call_requests.insert(request_id.into(), record.id);
        self.outbox.emit(Outcome::Call(record.clone()));
        Ok(record)
    }

    pub(crate) fn call(&self, id: i64) -> Result<CallRecord, StoreError> {
        self.calls.get(&id).cloned().ok_or(StoreError::NotFound)
    }

    pub(crate) fn calls(&self) -> Result<Vec<CallRecord>, StoreError> {
        Ok(self.calls.values().rev().take(MAX_LIST).cloned().collect())
    }

    pub(crate) fn cancel_call(&mut self, id: i64) -> Result<CallRecord, StoreError> {
        let call = self.calls.get_mut(&id).ok_or(StoreError::NotFound)?;
        if !call_finished(call.state) {
            call.cancellation_requested = true;
            call.updated_unix_ms = super::unix_ms();
            if call.state == CallState::Queued as i32 {
                call.state = CallState::Ended as i32;
                call.detail = "Canceled before paging".into();
            }
            let record = call.clone();
            self.outbox.emit(Outcome::Call(record));
        }
        self.call(id)
    }

    pub(crate) fn pending_calls(
        &mut self,
        network: &str,
        _now: i64,
    ) -> Result<Vec<CallRecord>, StoreError> {
        Ok(self
            .calls
            .values()
            .filter(|call| call.network == network && call.state == CallState::Queued as i32)
            .take(MAX_LIST)
            .cloned()
            .collect())
    }

    pub(crate) fn claim_call(&mut self, id: i64, _run: &str, now: i64) -> Result<bool, StoreError> {
        let Some(call) = self
            .calls
            .get_mut(&id)
            .filter(|call| call.state == CallState::Queued as i32)
        else {
            return Ok(false);
        };
        call.state = CallState::Paging as i32;
        call.detail = "Paging the handset".into();
        call.updated_unix_ms = now;
        let record = call.clone();
        self.outbox.emit(Outcome::Call(record));
        Ok(true)
    }

    pub(crate) fn call_status(
        &mut self,
        id: i64,
        _run: &str,
        state: CallState,
        detail: &str,
    ) -> Result<(), StoreError> {
        let Some(call) = self
            .calls
            .get_mut(&id)
            .filter(|call| !call_finished(call.state))
        else {
            return Err(StoreError::Conflict);
        };
        if call.state == state as i32 && call.detail == detail {
            return Ok(());
        }
        call.state = state as i32;
        call.detail = detail.into();
        call.updated_unix_ms = super::unix_ms();
        let record = call.clone();
        self.outbox.emit(Outcome::Call(record));
        if call_finished(state as i32) {
            self.prune_finished();
        }
        Ok(())
    }

    // Dispatch

    pub(crate) fn claim_dispatch(
        &mut self,
        network: &str,
        _run: &str,
        limit: usize,
    ) -> Result<Vec<DispatchCall>, StoreError> {
        let limit = limit.min(crate::control::MAX_DISPATCH_CHANNELS);
        let queued: Vec<i64> = self
            .dispatch
            .values()
            .filter(|call| {
                call.network == network
                    && call.state == DispatchState::Queued as i32
                    && !call.cancellation_requested
            })
            .map(|call| call.id)
            .collect();
        let now = super::unix_ms();
        let mut claimed = Vec::new();
        for id in queued {
            if claimed.len() >= limit {
                break;
            }
            let group = self.dispatch[&id].group_id;
            if self.group_active(network, group) {
                continue;
            }
            let call = self.dispatch.get_mut(&id).expect("queued dispatch exists");
            call.state = DispatchState::Paging as i32;
            call.detail = "Paging registered group members".into();
            call.updated_unix_ms = now;
            let record = call.clone();
            self.outbox.emit(Outcome::Dispatch(record.clone()));
            claimed.push(record);
        }
        Ok(claimed)
    }

    fn group_active(&self, network: &str, group_id: u32) -> bool {
        self.dispatch.values().any(|call| {
            call.network == network
                && call.group_id == group_id
                && matches!(
                    DispatchState::try_from(call.state),
                    Ok(DispatchState::Paging | DispatchState::Granted)
                )
        })
    }

    pub(crate) fn claim_mobile_dispatch(
        &mut self,
        network: &str,
        _run: &str,
        individual_id: u32,
        group_id: u32,
        elapsed_slot: u64,
    ) -> Result<Option<DispatchCall>, StoreError> {
        let key = (elapsed_slot, individual_id, group_id);
        if individual_id == 0
            || self.mobile_requests.contains(&key)
            || !self
                .dispatch_members(network, group_id)?
                .contains(&individual_id)
            || self.group_active(network, group_id)
        {
            return Ok(None);
        }
        if self.mobile_requests.len() == MAX_REMEMBERED_MOBILE_REQUESTS {
            self.mobile_requests.pop_front();
        }
        self.mobile_requests.push_back(key);
        let now = super::unix_ms();
        let record = DispatchCall {
            id: self.ids.next(),
            network: network.into(),
            group_id,
            talker_id: individual_id,
            duration_ms: crate::dispatch::controller::UNTIL_ENDED_MS,
            state: DispatchState::Paging as i32,
            detail: "Handset requested group call".into(),
            created_unix_ms: now,
            updated_unix_ms: now,
            ..Default::default()
        };
        self.dispatch.insert(record.id, record.clone());
        self.outbox.emit(Outcome::Dispatch(record.clone()));
        Ok(Some(record))
    }

    pub(crate) fn queue_dispatch(
        &mut self,
        request: proto::StartDispatchRequest,
    ) -> Result<DispatchCall, StoreError> {
        validate_dispatch_request(&request)?;
        if self.mobiles.iter().any(|mobile| {
            mobile.network == request.network && mobile.individual_id == request.talker_id
        }) {
            return Err(StoreError::Invalid(
                "Dispatch talker ID belongs to a registered phone. Use 16777214 or another ID no phone holds",
            ));
        }
        if let Some(previous) = self
            .dispatch_requests
            .get(&request.request_id)
            .and_then(|id| self.dispatch.get(id).cloned())
        {
            if previous.network != request.network
                || previous.group_id != request.group_id
                || previous.talker_id != request.talker_id
                || previous.duration_ms != request.duration_ms
            {
                return Err(StoreError::Conflict);
            }
            return Ok(previous);
        }
        if self
            .dispatch_members(&request.network, request.group_id)?
            .is_empty()
        {
            return Err(StoreError::Invalid(
                "Dispatch group has no registered members on that network",
            ));
        }
        let record = queued_dispatch(self.ids.next(), &request);
        self.dispatch_requests
            .insert(request.request_id.clone(), record.id);
        self.dispatch.insert(record.id, record.clone());
        self.outbox.emit(Outcome::Dispatch(record.clone()));
        Ok(record)
    }

    pub(crate) fn dispatch_call(&self, id: i64) -> Result<DispatchCall, StoreError> {
        self.dispatch.get(&id).cloned().ok_or(StoreError::NotFound)
    }

    #[cfg(test)]
    pub(crate) fn dispatch_calls(&self) -> Result<Vec<DispatchCall>, StoreError> {
        Ok(self
            .dispatch
            .values()
            .rev()
            .take(MAX_LIST)
            .cloned()
            .collect())
    }

    pub(crate) fn cancel_dispatch(&mut self, id: i64) -> Result<DispatchCall, StoreError> {
        let call = self.dispatch.get_mut(&id).ok_or(StoreError::NotFound)?;
        if !dispatch_finished(call.state) {
            call.cancellation_requested = true;
            call.updated_unix_ms = super::unix_ms();
            if call.state == DispatchState::Queued as i32 {
                call.state = DispatchState::Ended as i32;
                call.detail = "Cancelled before group paging".into();
            }
            let record = call.clone();
            self.outbox.emit(Outcome::Dispatch(record));
        }
        self.dispatch_call(id)
    }

    pub(crate) fn update_dispatch(
        &mut self,
        call: &DispatchCall,
        _owner: &str,
    ) -> Result<DispatchCall, StoreError> {
        let Some(current) = self.dispatch.get_mut(&call.id).filter(|current| {
            matches!(
                DispatchState::try_from(current.state),
                Ok(DispatchState::Paging | DispatchState::Granted)
            )
        }) else {
            return Err(StoreError::Conflict);
        };
        current.state = call.state;
        current.detail = call.detail.clone();
        current.channel_identifier = call.channel_identifier;
        current.responding_individual_id = call.responding_individual_id;
        current.current_talker_id = call.current_talker_id;
        current.updated_unix_ms = super::unix_ms();
        let record = current.clone();
        self.outbox.emit(Outcome::Dispatch(record.clone()));
        if dispatch_finished(record.state) {
            self.prune_finished();
        }
        Ok(record)
    }

    pub(crate) fn link_dispatch_session(
        &mut self,
        id: i64,
        run: &str,
        reservation: crate::control::DispatchReservation,
    ) -> Result<(), StoreError> {
        let session = reservation.journal_session(run);
        let network = self
            .dispatch
            .get(&id)
            .map(|call| call.network.clone())
            .unwrap_or_default();
        self.session(
            RecordKind::Dispatch,
            id,
            run,
            session.clone(),
            "Dispatch traffic",
        );
        self.outbox.emit(Outcome::DispatchTalker {
            run: run.into(),
            session,
            network,
            individual_id: reservation.talker_id,
        });
        Ok(())
    }

    // SMS

    pub(crate) fn pending_sms(
        &self,
        network: &str,
        _run: &str,
        now: i64,
    ) -> Result<Vec<SmsMessage>, StoreError> {
        Ok(self
            .sms
            .values()
            .filter(|job| {
                job.message.network == network
                    && !sms_finished(job.message.state)
                    && job.next_attempt_unix_ms <= now
            })
            .take(MAX_LIST)
            .map(|job| job.message.clone())
            .collect())
    }

    fn sms_outcome(&mut self, id: i64) {
        let Some(job) = self.sms.get(&id) else {
            return;
        };
        let outcome = Outcome::Sms {
            id,
            run: self.run.clone(),
            state: SmsState::try_from(job.message.state).unwrap_or_default(),
            detail: job.message.detail.clone(),
            attempts: job.message.attempts,
            part_index: job.part_index,
            next_attempt_unix_ms: job.next_attempt_unix_ms,
            unix_ms: job.message.updated_unix_ms,
        };
        self.outbox.emit(outcome);
    }

    pub(crate) fn claim_sms(&mut self, id: i64, _run: &str, now: i64) -> Result<bool, StoreError> {
        let Some(job) = self
            .sms
            .get_mut(&id)
            .filter(|job| !sms_finished(job.message.state))
        else {
            return Ok(false);
        };
        job.message.attempts += 1;
        job.message.state = SmsState::Paging as i32;
        job.message.updated_unix_ms = now;
        self.sms_outcome(id);
        Ok(true)
    }

    pub(crate) fn sms_status(
        &mut self,
        id: i64,
        _run: &str,
        state: SmsState,
        detail: &str,
    ) -> Result<(), StoreError> {
        let now = super::unix_ms();
        let job = self.sms.get_mut(&id).ok_or(StoreError::Conflict)?;
        job.message.state = state as i32;
        job.message.detail = detail.into();
        job.message.updated_unix_ms = now;
        job.next_attempt_unix_ms = if state == SmsState::Queued {
            now + SMS_RETRY_MS
        } else {
            0
        };
        self.sms_outcome(id);
        if sms_finished(state as i32) {
            self.prune_finished();
        }
        Ok(())
    }

    pub(crate) fn sms_delivery_payload(
        &self,
        message: &SmsMessage,
    ) -> Result<(u8, Vec<u8>), StoreError> {
        let job = self.sms.get(&message.id).ok_or(StoreError::NotFound)?;
        delivery_payload(message, job.part_index, job.report_tpdu.as_deref())
    }

    pub(crate) fn sms_part_complete(&mut self, id: i64, _run: &str) -> Result<bool, StoreError> {
        let job = self.sms.get_mut(&id).ok_or(StoreError::Conflict)?;
        let total = segment_count(&job.message, job.report_tpdu.is_some())?;
        if job.part_index as usize + 1 >= total {
            return Ok(true);
        }
        job.part_index += 1;
        job.message.state = SmsState::Queued as i32;
        job.next_attempt_unix_ms = 0;
        job.message.detail = format!("SMS segment {}/{} acknowledged", job.part_index, total);
        job.message.updated_unix_ms = super::unix_ms();
        self.sms_outcome(id);
        Ok(false)
    }

    /// Decides the RP reply for a handset submission and reports it for storage and routing.
    pub(crate) fn incoming_sms(
        &mut self,
        submission: IncomingSubmission<'_>,
    ) -> Result<Option<u8>, StoreError> {
        use dimrs_l3::sms as wire;
        let key = format!(
            "{}/{}/{}/{}/{:02X?}",
            submission.run,
            submission.session,
            submission.transaction,
            submission.reference,
            submission.pdu
        );
        if let Some((_, cause)) = self.submissions.iter().find(|(seen, _)| *seen == key) {
            return Ok(*cause);
        }
        let tpdu = submission.tpdu;
        let destination = tpdu.address.number.clone();
        let text = tpdu.text.clone().unwrap_or_default();
        let sender = self.number_for_imsi(submission.imsi)?;
        let recipient = match self.imsi_for_number(&destination)? {
            Some(imsi) if self.number_for_imsi(&imsi)?.is_some() => Some(imsi),
            _ => None,
        };
        let concatenation = super::store::sms::concat(tpdu);
        let (cause, detail) = if tpdu.message_reference.is_none() {
            (
                Some(wire::RP_CAUSE_SEMANTIC_ERROR),
                "MO SMS must contain SMS-SUBMIT",
            )
        } else if tpdu.text.is_none()
            || text.is_empty()
            || concatenation.is_err()
            || text
                .chars()
                .any(|character| u32::from(character) > u32::from(u16::MAX))
        {
            (
                Some(wire::RP_CAUSE_FACILITY_NOT_IMPLEMENTED),
                "Unsupported SMS encoding or user data header",
            )
        } else if sender.is_none() {
            (
                Some(wire::RP_CAUSE_UNASSIGNED_NUMBER),
                "Sender IMSI has no configured local number",
            )
        } else if recipient.is_none() && !self.hub_enabled {
            (
                Some(wire::RP_CAUSE_UNASSIGNED_NUMBER),
                "Destination has no configured number route and SMS hub is disabled",
            )
        } else {
            (None, "Accepted for SMS delivery")
        };
        let now = super::unix_ms();
        self.submissions.push_back((key, cause));
        while self.submissions.len() > MAX_REMEMBERED_SUBMISSIONS {
            self.submissions.pop_front();
        }
        self.incoming.push_front(proto::IncomingSms {
            id: self.incoming.len() as i64 + 1,
            sender_imsi: submission.imsi.into(),
            destination: destination.clone(),
            text: text.clone(),
            detail: detail.into(),
            created_unix_ms: now,
            rp_cause: cause.map(u32::from),
            ..Default::default()
        });
        self.incoming.truncate(MAX_LIST);
        self.outbox.emit(Outcome::Submission(Box::new(Submission {
            imsi: submission.imsi.into(),
            network: submission.network.into(),
            run: submission.run.into(),
            session: submission.session.into(),
            pdu: submission.pdu.to_vec(),
            sender: sender.unwrap_or_default(),
            destination,
            recipient_imsi: recipient,
            text,
            rp_cause: cause,
            detail: detail.into(),
            concatenation: concatenation.ok().flatten(),
            coding: tpdu.data_coding_scheme,
            unix_ms: now,
        })));
        Ok(cause)
    }

    #[cfg(test)]
    pub(crate) fn sms_messages(&self) -> Result<Vec<SmsMessage>, StoreError> {
        Ok(self
            .sms
            .values()
            .rev()
            .take(MAX_LIST)
            .map(|job| job.message.clone())
            .collect())
    }

    #[cfg(test)]
    pub(crate) fn incoming_sms_messages(&self) -> Result<Vec<proto::IncomingSms>, StoreError> {
        Ok(self.incoming.iter().cloned().collect())
    }

    /// Queues a mobile-terminated SMS in this ledger alone. The console stores SMS through the
    /// database, and the operations thread hands them to the cell.
    #[cfg(test)]
    pub(crate) fn queue_sms(
        &mut self,
        request: proto::SendSmsRequest,
    ) -> Result<SmsMessage, StoreError> {
        super::store::sms::validate_request(&request)?;
        if let Some(previous) = self
            .sms_requests
            .get(&request.request_id)
            .and_then(|id| self.sms.get(id).map(|job| job.message.clone()))
        {
            if previous.recipient_imsi != request.recipient_imsi
                || previous.sender != request.sender
                || previous.text != request.text
            {
                return Err(StoreError::Conflict);
            }
            return Ok(previous);
        }
        let network = self
            .unique_network(&request.recipient_imsi)
            .ok_or(StoreError::Invalid(
                "SMS recipient has no unique network allocation. Register the handset first",
            ))?;
        let now = super::unix_ms();
        let message = SmsMessage {
            id: self.next_sms,
            recipient_imsi: request.recipient_imsi,
            sender: request.sender,
            text: request.text,
            state: SmsState::Queued as i32,
            detail: "Queued for handset delivery".into(),
            created_unix_ms: now,
            updated_unix_ms: now,
            network,
            ..Default::default()
        };
        self.next_sms += 1;
        self.sms_requests
            .insert(request.request_id.clone(), message.id);
        self.sms.insert(
            message.id,
            SmsJob {
                message: message.clone(),
                part_index: 0,
                report_tpdu: None,
                next_attempt_unix_ms: 0,
            },
        );
        Ok(message)
    }

    /// Adds or replaces a subscriber in this ledger alone.
    #[cfg(test)]
    pub(crate) fn write_subscriber(
        &mut self,
        write: proto::SubscriberWrite,
    ) -> Result<Subscriber, StoreError> {
        let now = super::unix_ms();
        let (id, revision, created) = match self.subscribers.get(&write.id) {
            Some(current) if write.id != 0 => {
                if current.revision != write.expected_revision {
                    return Err(StoreError::Conflict);
                }
                (current.id, current.revision + 1, current.created_unix_ms)
            }
            _ => {
                let id = self.next_subscriber;
                self.next_subscriber += 1;
                (id, 1, now)
            }
        };
        let subscriber = Subscriber {
            id,
            name: write.name,
            identity_kind: write.identity_kind,
            imsi: if write.identity_kind == IdentityKind::Imsi as i32 {
                write.identity.clone()
            } else {
                String::new()
            },
            identity: write.identity,
            enabled: write.enabled,
            notes: write.notes,
            revision,
            created_unix_ms: created,
            updated_unix_ms: now,
            deleted: false,
            phone_number: write.phone_number,
        };
        self.subscribers.insert(id, subscriber.clone());
        Ok(subscriber)
    }

    #[cfg(test)]
    pub(crate) fn delete_subscriber(&mut self, id: i64, revision: u64) -> Result<(), StoreError> {
        let subscriber = self.subscribers.get_mut(&id).ok_or(StoreError::NotFound)?;
        if subscriber.revision != revision || subscriber.deleted {
            return Err(StoreError::Conflict);
        }
        subscriber.deleted = true;
        subscriber.enabled = false;
        subscriber.revision += 1;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn mobiles(&self) -> &[Mobile] {
        &self.mobiles
    }

    #[cfg(test)]
    pub(crate) fn set_tmsi(&mut self, imsi: &str, tmsi: u32) {
        for mobile in &mut self.mobiles {
            if mobile.imsi == imsi {
                mobile.tmsi = tmsi;
            }
        }
    }
}

pub(crate) fn call_finished(state: i32) -> bool {
    matches!(
        CallState::try_from(state),
        Ok(CallState::Ended | CallState::Failed)
    )
}

pub(crate) fn dispatch_finished(state: i32) -> bool {
    matches!(
        DispatchState::try_from(state),
        Ok(DispatchState::Ended | DispatchState::Failed)
    )
}

pub(crate) fn sms_finished(state: i32) -> bool {
    matches!(
        SmsState::try_from(state),
        Ok(SmsState::Delivered | SmsState::Failed)
    )
}

pub(crate) fn validate_call_request(request: &proto::StartCallRequest) -> Result<(), StoreError> {
    if request.request_id.is_empty() || request.request_id.len() > MAX_REQUEST_ID_BYTES {
        return Err(StoreError::Invalid(
            "Call requires a request ID of at most 128 bytes",
        ));
    }
    if request.recipient_imsi.len() != IMSI_DIGITS
        || !request.recipient_imsi.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(StoreError::Invalid(
            "Call recipient must be a 15-digit IMSI",
        ));
    }
    let caller_digits = request
        .caller_number
        .strip_prefix('+')
        .unwrap_or(&request.caller_number);
    if caller_digits.len() > MAX_CALLER_DIGITS
        || (!request.caller_number.is_empty() && caller_digits.is_empty())
        || !caller_digits.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(StoreError::Invalid(
            "Caller number must be empty or contain 1 to 20 digits with an optional leading +",
        ));
    }
    Ok(())
}

pub(crate) fn queued_call(
    id: i64,
    request: &proto::StartCallRequest,
    network: String,
) -> CallRecord {
    let now = super::unix_ms();
    CallRecord {
        id,
        recipient_imsi: request.recipient_imsi.clone(),
        caller_number: request.caller_number.clone(),
        state: CallState::Queued as i32,
        detail: "Queued for handset paging".into(),
        created_unix_ms: now,
        updated_unix_ms: now,
        network,
        ..Default::default()
    }
}

pub(crate) fn validate_dispatch_request(
    request: &proto::StartDispatchRequest,
) -> Result<(), StoreError> {
    if request.request_id.is_empty() || request.request_id.len() > MAX_REQUEST_ID_BYTES {
        return Err(StoreError::Invalid(
            "Dispatch requires a request ID of at most 128 bytes",
        ));
    }
    if request.network.is_empty() || request.network.len() > MAX_NETWORK_BYTES {
        return Err(StoreError::Invalid("Dispatch requires a network code"));
    }
    if !(1..=crate::control::MAX_DISPATCH_ID).contains(&request.group_id)
        || !(1..=crate::control::MAX_DISPATCH_ID).contains(&request.talker_id)
    {
        return Err(StoreError::Invalid(
            "Dispatch group and talker IDs must be nonzero 24-bit values",
        ));
    }
    if request.duration_ms != crate::dispatch::controller::UNTIL_ENDED_MS
        && request.duration_ms < MIN_DISPATCH_DURATION_MS
    {
        return Err(StoreError::Invalid(
            "Dispatch duration must be 0 to transmit until ended, or at least 1000 milliseconds",
        ));
    }
    Ok(())
}

pub(crate) fn queued_dispatch(id: i64, request: &proto::StartDispatchRequest) -> DispatchCall {
    let now = super::unix_ms();
    DispatchCall {
        id,
        network: request.network.clone(),
        group_id: request.group_id,
        talker_id: request.talker_id,
        duration_ms: request.duration_ms,
        state: DispatchState::Queued as i32,
        detail: "Queued for group paging".into(),
        created_unix_ms: now,
        updated_unix_ms: now,
        ..Default::default()
    }
}

fn segment_count(message: &SmsMessage, report: bool) -> Result<usize, StoreError> {
    if report {
        return Ok(1);
    }
    Ok(
        dimrs_l3::sms::deliver_segments(&message.sender, &message.text, message.id as u16, [0; 7])
            .map_err(|_| StoreError::Invalid("SMS cannot be encoded"))?
            .len(),
    )
}

pub(crate) fn delivery_payload(
    message: &SmsMessage,
    part: u32,
    report: Option<&[u8]>,
) -> Result<(u8, Vec<u8>), StoreError> {
    let reference = (message.id as u8).wrapping_add(part as u8);
    if let Some(report) = report {
        let report = dimrs_l3::sms::status_report::StatusReport::parse(report)
            .map_err(|_| StoreError::Invalid("Invalid saved SMS delivery report"))?;
        return Ok((
            reference,
            dimrs_l3::sms::deliver_status_report(&message.sender, reference, &report)
                .map_err(|_| StoreError::Invalid("Invalid SMS delivery report"))?,
        ));
    }
    let mut parts = dimrs_l3::sms::deliver_segments(
        &message.sender,
        &message.text,
        message.id as u16,
        crate::wall_clock::sms_timestamp(message.created_unix_ms)
            .map_err(|_| StoreError::Invalid("Invalid SMS timestamp"))?,
    )
    .map_err(|_| StoreError::Invalid("SMS cannot be encoded"))?;
    if part as usize >= parts.len() {
        return Err(StoreError::Invalid("Invalid saved SMS segment"));
    }
    Ok((reference, parts.swap_remove(part as usize)))
}

#[cfg(test)]
pub(crate) mod tests;
