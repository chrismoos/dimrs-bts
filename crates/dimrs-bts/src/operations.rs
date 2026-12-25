pub mod proto {
    tonic::include_proto!("iden.operations.v1");
}
mod decode;
pub(crate) mod dispatch_audio;
pub(crate) mod dispatch_listen;
mod journal;
pub(crate) mod ledger;
mod recent;
pub(crate) mod server;
pub(crate) mod store;
pub(crate) mod telemetry;

pub use server::Server;
pub use store::StoreError;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_queue::ArrayQueue;
use tokio::sync::watch;

use crate::BtsConfig;

use proto::{Lifecycle, Snapshot};
use telemetry::Telemetry;

const EVENT_CAPACITY: usize = 4096;
const SNAPSHOT_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(crate) struct Counters {
    pub slots: AtomicU64,
    pub dispatch_speech_queued: AtomicU64,
    pub dispatch_speech_scheduled: AtomicU64,
    pub speech_queued: AtomicU64,
    pub speech_scheduled: AtomicU64,
    pub slot_number: AtomicU32,
    pub lifecycle: AtomicU32,
    pub peak_bits: AtomicU32,
    pub component_bits: AtomicU32,
    pub rms_bits: AtomicU32,
    pub papr_bits: AtomicU32,
    pub underflows: AtomicU64,
    pub late_packets: AtomicU64,
    pub dropped_packets: AtomicU64,
    pub sequence_errors: AtomicU64,
    pub has_health: AtomicBool,
    pub rx_drops: AtomicU64,
    pub rx_overflows: AtomicU64,
    pub rx_queue_samples: AtomicU64,
    pub rx_high_water_samples: AtomicU64,
    pub last_rx_unix_ms: AtomicU64,
    pub last_uplink_unix_ms: AtomicU64,
}

#[derive(Clone)]
pub struct Hub {
    /// The write connection, shared by the operations thread, the console and the SMS hub.
    pub(crate) store: Arc<Mutex<store::Store>>,
    /// A read-only connection for console queries. Absent for an in-memory database.
    pub(crate) reader: Option<Arc<Mutex<store::Store>>>,
    pub(crate) recent: Arc<Mutex<recent::Recent>>,
    pub(crate) link: ledger::CellLink,
    pub(crate) ids: ledger::RecordIds,
    outcomes: crossbeam_channel::Sender<ledger::Outcome>,
    prepared: Arc<Mutex<Option<ledger::Ledger>>>,
    pub(crate) dispatch_listen: dispatch_listen::AudioMonitor,
    pub(crate) hub_ptt: crate::hub_ptt::HubPtt,
    pub(crate) dispatch_audio: dispatch_audio::AudioIngress,
    pub(crate) snapshots: watch::Sender<Arc<Snapshot>>,
    pub(crate) counters: Arc<Counters>,
    pub(crate) events: Arc<ArrayQueue<(u64, Telemetry)>>,
    pub(crate) spectra: Arc<ArrayQueue<telemetry::SpectrumBlock>>,
    pub(crate) dropped: Arc<AtomicU64>,
    pub(crate) run_id: Arc<String>,
    pub(crate) commands: mpsc::SyncSender<proto::ControlAction>,
    pub(crate) reads: Arc<tokio::sync::Semaphore>,
    pub(crate) configuration_path: Arc<PathBuf>,
}

pub struct RuntimeControl {
    receiver: mpsc::Receiver<proto::ControlAction>,
}

impl RuntimeControl {
    pub fn next(&self, timeout: Duration) -> Option<proto::ControlAction> {
        self.receiver.recv_timeout(timeout).ok()
    }
}

pub struct Journal {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
    smpp_thread: Option<thread::JoinHandle<()>>,
}

impl Hub {
    pub fn new(
        path: &Path,
        config: &BtsConfig,
        configuration_yaml: String,
        configuration_path: PathBuf,
    ) -> Result<(Self, RuntimeControl, Journal), StoreError> {
        let store = store::Store::open(path)?;
        let reader = store::Store::reader(path)?.map(|reader| Arc::new(Mutex::new(reader)));
        let ids = ledger::RecordIds::starting_at(store.next_record_id()?);
        let run_id = Arc::new(format!("{}-{}", unix_nanos(), std::process::id()));
        log::info!(
            "configuration source: YAML {}",
            configuration_path.display()
        );
        let mut recent = recent::Recent::default();
        for capture in telemetry::saved_captures(&config.capture.dir)? {
            recent.push_capture(capture);
        }
        let snapshot = telemetry::initial(config, &run_id, configuration_yaml);
        let (snapshots, _) = watch::channel(Arc::new(snapshot));
        let (commands, receiver) = mpsc::sync_channel(8);
        let (outcomes, outcome_receiver) = ledger::outcome_channel();
        let store = Arc::new(Mutex::new(store));
        let hub = Self {
            hub_ptt: crate::hub_ptt::HubPtt::start(store.clone(), config.voice_codec)?,
            store,
            reader,
            recent: Arc::new(Mutex::new(recent)),
            link: ledger::CellLink::default(),
            ids,
            outcomes,
            prepared: Arc::new(Mutex::new(None)),
            dispatch_listen: dispatch_listen::AudioMonitor::default(),
            dispatch_audio: dispatch_audio::AudioIngress::default(),
            snapshots,
            counters: Arc::new(Counters::default()),
            events: Arc::new(ArrayQueue::new(EVENT_CAPACITY)),
            spectra: Arc::new(ArrayQueue::new(2)),
            dropped: Arc::new(AtomicU64::new(0)),
            run_id,
            commands,
            reads: Arc::new(tokio::sync::Semaphore::new(4)),
            configuration_path: Arc::new(configuration_path),
        };
        hub.counters
            .lifecycle
            .store(Lifecycle::Stopped as u32, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        let network = format!(
            "{:03}-{:0width$}",
            config.cell.mcc,
            config.cell.ndc,
            width = usize::from(config.cell.ndc_digits)
        );
        let smpp_thread =
            crate::sms_hub::start(hub.clone(), config.sms_hub.clone(), network, stop.clone())?;
        let ops = journal::Ops::new(hub.clone(), Some(outcome_receiver))?;
        let stopped = stop.clone();
        let thread = thread::Builder::new()
            .name("iden-operations".into())
            .spawn(move || journal::run(ops, stopped))?;
        Ok((
            hub,
            RuntimeControl { receiver },
            Journal {
                stop,
                thread: Some(thread),
                smpp_thread,
            },
        ))
    }
    fn read_configuration_file(&self) -> Result<(BtsConfig, String), StoreError> {
        let yaml = std::fs::read_to_string(self.configuration_path.as_ref()).map_err(|error| {
            StoreError::Configuration(format!("{}: {error}", self.configuration_path.display()))
        })?;
        let config = BtsConfig::parse(&yaml, &self.configuration_path)
            .map_err(|error| StoreError::Configuration(error.to_string()))?;
        Ok((config, yaml))
    }

    pub fn for_run(&self) -> Result<(Self, BtsConfig), StoreError> {
        let (config, yaml) = self.read_configuration_file()?;
        let mut hub = self.clone();
        hub.dispatch_audio.clear();
        hub.run_id = Arc::new(format!("{}-{}", unix_nanos(), std::process::id()));
        hub.prepared = Arc::new(Mutex::new(Some(hub.prepare_ledger(&config)?)));
        hub.counters.slots.store(0, Ordering::Relaxed);
        hub.counters
            .dispatch_speech_queued
            .store(0, Ordering::Relaxed);
        hub.counters
            .dispatch_speech_scheduled
            .store(0, Ordering::Relaxed);
        hub.counters.speech_queued.store(0, Ordering::Relaxed);
        hub.counters.speech_scheduled.store(0, Ordering::Relaxed);
        hub.counters.slot_number.store(0, Ordering::Relaxed);
        log::info!(
            "configuration source: YAML {}",
            hub.configuration_path.display()
        );
        let generation = hub.dropped.load(Ordering::Acquire);
        let boundary = Telemetry::Run(Box::new(telemetry::initial(&config, &hub.run_id, yaml)));
        if hub.events.force_push((generation, boundary)).is_some() {
            hub.dropped.fetch_add(1, Ordering::Release);
        }
        for counter in [
            &hub.counters.underflows,
            &hub.counters.late_packets,
            &hub.counters.dropped_packets,
            &hub.counters.sequence_errors,
            &hub.counters.rx_drops,
            &hub.counters.rx_overflows,
            &hub.counters.rx_queue_samples,
            &hub.counters.rx_high_water_samples,
            &hub.counters.last_rx_unix_ms,
            &hub.counters.last_uplink_unix_ms,
        ] {
            counter.store(0, Ordering::Relaxed);
        }
        hub.counters.has_health.store(false, Ordering::Relaxed);
        Ok((hub, config))
    }

    fn prepare_ledger(&self, config: &BtsConfig) -> Result<ledger::Ledger, StoreError> {
        let network = ledger::network_code(config);
        let seed = self
            .store
            .lock()
            .map_err(|_| StoreError::Invalid("storage lock poisoned"))?
            .seed(&network)?;
        Ok(ledger::Ledger::new(
            (*self.run_id).clone(),
            Some(network),
            config.sms_hub.enabled,
            seed,
            self.ids.clone(),
            Some(self.outcomes.clone()),
            Some(self.link.clone()),
        ))
    }

    /// The ledger prepared for this run. The first call takes the one [`Hub::for_run`] loaded.
    pub(crate) fn take_ledger(&self, config: &BtsConfig) -> Result<ledger::Ledger, StoreError> {
        let prepared = self
            .prepared
            .lock()
            .map_err(|_| StoreError::Invalid("storage lock poisoned"))?
            .take();
        match prepared {
            Some(ledger) => Ok(ledger),
            None => self.prepare_ledger(config),
        }
    }

    /// Ends the calls of a cell that stopped without closing its ledger.
    pub fn cell_stopped(&self) {
        self.link.detach();
        let queued = self.link.queued_ids();
        if let Ok(mut store) = self.store.lock()
            && let Err(error) = store.transaction(|tx| store::calls::fail_open(tx, &queued))
        {
            log::error!("operations storage: {error}");
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        (*self.snapshots.borrow().clone()).clone()
    }
    pub(crate) fn push(&self, event: Telemetry) {
        let generation = self.dropped.load(Ordering::Acquire);
        if self.events.push((generation, event)).is_err() {
            self.dropped.fetch_add(1, Ordering::Release);
        }
    }
    pub fn set_lifecycle(&self, state: Lifecycle) {
        self.counters
            .lifecycle
            .store(state as u32, Ordering::Relaxed);
        self.push(Telemetry::State(state));
    }
    pub fn fault(&self, detail: String) {
        self.event(proto::EventLevel::Error, "runtime", detail);
        self.set_lifecycle(Lifecycle::Faulted);
    }
    pub(crate) fn event(&self, level: proto::EventLevel, component: &str, message: String) {
        self.push(Telemetry::Event(proto::Event {
            run_id: (*self.run_id).clone(),
            unix_ms: unix_ms(),
            level: level as i32,
            component: component.into(),
            message,
            ..Default::default()
        }));
    }
    pub(crate) fn session(&self, assignment: &crate::control::Assignment) -> String {
        assignment_session(&self.run_id, assignment)
    }
}

pub(crate) fn assignment_session(run: &str, assignment: &crate::control::Assignment) -> String {
    format!(
        "{run}/{}/{}",
        assignment.assigned_at_slot, assignment.channel.channel_identifier
    )
}

impl Journal {
    pub fn finish(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.smpp_thread.take()
            && thread.join().is_err()
        {
            log::error!("SMS hub thread panicked");
        }
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            log::error!("operations journal thread panicked");
        }
    }
}
impl Drop for Journal {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

pub(crate) fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}
fn unix_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_boundary_survives_a_full_telemetry_queue_and_reports_the_loss() {
        let yaml = include_str!("../tests/data/bts.example.yaml");
        let config = BtsConfig::parse(yaml, Path::new("bts.example.yaml")).unwrap();
        let (hub, _, journal) = Hub::new(
            Path::new(":memory:"),
            &config,
            yaml.into(),
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/bts.example.yaml"),
        )
        .unwrap();
        journal.finish();
        for _ in 0..EVENT_CAPACITY {
            hub.push(Telemetry::Gap);
        }
        let (run, _) = hub.for_run().unwrap();
        assert_eq!(hub.dropped.load(Ordering::Acquire), 1);
        let mut boundary = None;
        while let Some((_, event)) = hub.events.pop() {
            if let Telemetry::Run(snapshot) = event {
                boundary = Some(snapshot);
            }
        }
        assert_eq!(boundary.unwrap().run_id, *run.run_id);
    }
    #[test]
    fn every_start_reloads_the_file_and_invalid_edits_do_not_replace_active_state() {
        let directory =
            std::env::temp_dir().join(format!("iden-authoritative-config-{}", unix_nanos()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("cell.yaml");
        let yaml = include_str!("../tests/data/bts.example.yaml");
        std::fs::write(&file, yaml).unwrap();
        let config = BtsConfig::parse(yaml, &file).unwrap();
        let (hub, _, journal) = Hub::new(
            &directory.join("state.sqlite"),
            &config,
            yaml.into(),
            file.clone(),
        )
        .unwrap();
        journal.finish();
        let (_, first) = hub.for_run().unwrap();
        assert_eq!(first.cell.carrier, config.cell.carrier);
        let edited = yaml.replace("carrier: 345", "carrier: 788");
        std::fs::write(&file, &edited).unwrap();
        let (_, changed) = hub.for_run().unwrap();
        assert_eq!(changed.cell.carrier, 788);
        hub.counters.slots.store(99, Ordering::Relaxed);
        std::fs::write(&file, "broken: [").unwrap();
        assert!(hub.for_run().is_err());
        assert_eq!(hub.counters.slots.load(Ordering::Relaxed), 99);
        std::fs::remove_file(&file).unwrap();
        assert!(hub.for_run().is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }
}
