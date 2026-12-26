//! `dimrs-bts`: run one iDEN cell from a YAML configuration.
//!
//! ```text
//! dimrs-bts --config config/bts.uhd.yaml
//! dimrs-bts --config config/bts.uhd.yaml --slots 2000
//! ```
//!
//! The run ends on SIGINT or SIGTERM, or after `--slots` slots. Either way the transmitter is
//! muted, the receive stream is stopped and any open capture file gets its header and its
//! sidecar, so the recording from an interrupted run is still readable.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;

use clap::Parser;
use log::{error, info};

use dimrs_bts::operations::{
    Hub, Server,
    proto::{ControlAction, Lifecycle},
};
use dimrs_bts::{BtsConfig, BtsError, RunOptions, run_managed};
use dimrs_coding::SlotNumber;

const CONTROL_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Parser, Debug)]
#[command(
    name = "dimrs-bts",
    about = "Run one iDEN cell: control channel, random access and triggered uplink capture"
)]
struct Args {
    /// Cell configuration, YAML.
    #[arg(short, long)]
    config: PathBuf,
    /// Stop after this many 15 ms slots. Runs until interrupted when absent.
    #[arg(long)]
    slots: Option<u64>,
    /// Slot number of the first slot transmitted.
    #[arg(long, default_value_t = 0)]
    sn0: u32,
    /// Frame number of the first slot transmitted.
    #[arg(long, default_value_t = 0)]
    frame0: u8,
    /// Log level, overriding the configuration and `RUST_LOG`.
    #[arg(long)]
    log_level: Option<String>,
    #[arg(long, default_value = "127.0.0.1:8082")]
    web_listen: SocketAddr,
    #[arg(long)]
    web_origin: Vec<String>,
    #[arg(long, default_value = "state/iden.sqlite")]
    state_db: PathBuf,
    #[arg(long)]
    serve_only: bool,
    #[arg(long)]
    no_web: bool,
}

fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("codegen") {
        return match dimrs_bts::operations::Server::codegen(std::path::Path::new(".")) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("dimrs-bts: {error}");
                ExitCode::FAILURE
            }
        };
    }
    let args = Args::parse();
    match start(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            error!("{error}");
            eprintln!("dimrs-bts: {error}");
            ExitCode::FAILURE
        }
    }
}

fn start(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let config = BtsConfig::load(&args.config)?;
    let level = args
        .log_level
        .clone()
        .unwrap_or_else(|| config.log.level.clone());
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(level))
        .try_init()?;
    info!("configuration {} loaded", args.config.display());

    let shutdown = Arc::new(AtomicBool::new(false));
    for signal in signal_hook::consts::TERM_SIGNALS {
        signal_hook::flag::register(*signal, Arc::clone(&shutdown))?;
    }

    let (hub, control, journal) = Hub::new(
        &args.state_db,
        &config,
        std::fs::read_to_string(&args.config)?,
        args.config.clone(),
    )?;
    let server = if args.no_web {
        None
    } else {
        Some(Server::start_with_origins(
            args.web_listen,
            hub.clone(),
            args.web_origin.clone(),
        )?)
    };
    if let Some(server) = &server {
        info!("management interface listening on {}", server.address());
    }
    let mut radio = None;
    let mut start_requested = !args.serve_only;
    let mut stop_requested = false;
    let mut failed = false;
    while !shutdown.load(Ordering::Relaxed) {
        if start_requested && radio.is_none() {
            failed = false;
            stop_requested = false;
            let radio_stop = Arc::new(AtomicBool::new(false));
            let options = RunOptions {
                slots: args.slots,
                shutdown: radio_stop.clone(),
                sn0: SlotNumber::new(args.sn0)?,
                frame0: args.frame0,
            };
            let (worker, config) = match hub.for_run() {
                Ok(run) => run,
                Err(error) => {
                    error!("cell start failed: {error}");
                    hub.fault(format!("cell start failed: {error}"));
                    failed = true;
                    start_requested = false;
                    if args.slots.is_some() {
                        break;
                    }
                    continue;
                }
            };
            worker.set_lifecycle(Lifecycle::Starting);
            let handle = thread::Builder::new()
                .name("iden-cell".into())
                .spawn(move || run_managed(&config, options, worker))?;
            radio = Some((handle, radio_stop));
        }
        start_requested = false;
        if radio
            .as_ref()
            .is_some_and(|(thread, _)| thread.is_finished())
        {
            let (handle, _) = radio.take().expect("finished radio exists");
            let result = handle.join();
            hub.cell_stopped();
            match result {
                Ok(Ok(summary)) => {
                    println!("{summary}");
                    hub.set_lifecycle(Lifecycle::Stopped);
                }
                // The radio daemon may close its socket before the cell sees the stop request.
                Ok(Err(BtsError::Radio { detail }))
                    if stop_requested || shutdown.load(Ordering::Relaxed) =>
                {
                    info!("cell stopped: radio closed during shutdown ({detail})");
                    hub.set_lifecycle(Lifecycle::Stopped);
                }
                Ok(Err(error)) => {
                    failed = true;
                    error!("cell stopped: {error}");
                    hub.fault(format!("cell stopped: {error}"));
                }
                Err(_) => {
                    failed = true;
                    error!("cell runtime panicked");
                    hub.fault("cell runtime panicked".into());
                }
            }
            if args.slots.is_some() {
                break;
            }
        }
        match control.next(CONTROL_POLL_INTERVAL) {
            Some(ControlAction::Start) => start_requested = true,
            Some(ControlAction::Stop) => {
                if let Some((_, stop)) = &radio {
                    stop_requested = true;
                    hub.set_lifecycle(Lifecycle::Stopping);
                    stop.store(true, Ordering::Relaxed);
                }
            }
            _ => {}
        }
    }
    if let Some((handle, stop)) = radio {
        stop.store(true, Ordering::Relaxed);
        let result = handle.join();
        hub.cell_stopped();
        match result {
            Ok(Ok(_)) => hub.set_lifecycle(Lifecycle::Stopped),
            Ok(Err(BtsError::Radio { detail })) => {
                info!("cell stopped: radio closed during shutdown ({detail})");
                hub.set_lifecycle(Lifecycle::Stopped);
            }
            Ok(Err(error)) => {
                failed = true;
                error!("cell shutdown: {error}");
                hub.fault(format!("cell shutdown: {error}"));
            }
            Err(_) => {
                failed = true;
                error!("cell runtime panicked");
                hub.fault("cell runtime panicked".into());
            }
        }
    }
    if let Some(server) = server {
        server.stop()?;
    }
    journal.finish();
    if failed {
        return Err(std::io::Error::other("Cell runtime failed. See preceding logs.").into());
    }
    Ok(())
}
