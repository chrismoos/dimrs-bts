use std::error::Error;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use clap::Parser;
use num_complex::Complex32;
use sdr_hal::config::{RadioConfig, RatePolicy};
use sdr_hal::{Radio, ReadTimeout};

use dimrs_bts::BtsConfig;
use dimrs_dsp::{Ratio, resample_poly};
use dimrs_rx::IqFileRadio;

const DEFAULT_SECONDS: f64 = 30.0;
const MAX_SECONDS: f64 = 60.0;
const DEFAULT_PEAK: f32 = 0.5;
const BLOCK_SAMPLES: usize = 16_384;
const STOP_GRACE_SECONDS: u64 = 3;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(about = "Replay a centered I/Q WAV through the configured radio, then stop TX")]
struct Args {
    #[arg(long, default_value = "config/bts.uhd.yaml")]
    config: PathBuf,
    #[arg(long)]
    capture: PathBuf,
    #[arg(long)]
    frequency_hz: u64,
    #[arg(long, default_value_t = DEFAULT_SECONDS)]
    seconds: f64,
    #[arg(long, default_value_t = DEFAULT_PEAK)]
    peak: f32,
    #[arg(
        long,
        help = "Prepare and check samples without opening the output radio"
    )]
    dry_run: bool,
}

fn prepare(args: &Args, config: &BtsConfig, shutdown: &AtomicBool) -> Result<Vec<Complex32>> {
    if !args.seconds.is_finite() || args.seconds <= 0.0 || args.seconds > MAX_SECONDS {
        return Err(
            format!("--seconds must be greater than zero and at most {MAX_SECONDS}").into(),
        );
    }
    if !args.peak.is_finite() || args.peak <= 0.0 || args.peak > 1.0 || args.frequency_hz == 0 {
        return Err("--peak must be in (0, 1] and --frequency-hz must be positive".into());
    }
    let source = IqFileRadio::from_path(&args.capture)?;
    let input_rate_hz = source.sample_rate_hz();
    let (_, rx) = Box::new(source).split()?;
    let mut rx = rx.ok_or("capture has no receive stream")?;
    let count = (args.seconds * f64::from(input_rate_hz)).round() as usize;
    let mut input = Vec::new();
    let mut block = vec![Complex32::default(); BLOCK_SAMPLES];
    while input.len() < count && !shutdown.load(Ordering::Relaxed) {
        let want = (count - input.len()).min(block.len());
        let read = rx.read(&mut block[..want], ReadTimeout::NonBlocking)?;
        if read.samples_read == 0 {
            break;
        }
        input.extend_from_slice(&block[..read.samples_read]);
    }
    rx.stop()?;
    if shutdown.load(Ordering::Relaxed) {
        return Err("replay canceled before TX".into());
    }
    if input.is_empty() {
        return Err("capture is empty".into());
    }
    let mut output = Vec::new();
    resample_poly(
        &input,
        Ratio::new(
            u64::from(config.radio.sample_rate_hz),
            u64::from(input_rate_hz),
        ),
        &mut output,
    );
    drop(input);
    let mut peak = 0.0f32;
    for sample in &output {
        let magnitude = sample.norm();
        if !magnitude.is_finite() {
            return Err("capture contains non-finite samples".into());
        }
        peak = peak.max(magnitude);
    }
    if peak == 0.0 {
        return Err("capture is silent".into());
    }
    let gain = args.peak / peak;
    for sample in &mut output {
        *sample *= gain;
    }
    dimrs_tx::check_sample_range(&output)?;
    eprintln!(
        "Replay prepared: input_rate={input_rate_hz} output_rate={} samples={} seconds={:.3} frequency_hz={} source_peak={peak:.6} digital_gain_db={:.3} final_peak={:.3}",
        config.radio.sample_rate_hz,
        output.len(),
        output.len() as f64 / f64::from(config.radio.sample_rate_hz),
        args.frequency_hz,
        20.0 * gain.log10(),
        args.peak
    );
    Ok(output)
}

fn run() -> Result<()> {
    let args = Args::parse();
    let config = BtsConfig::load(&args.config)?;
    let shutdown = Arc::new(AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGINT, shutdown.clone())?;
    signal_hook::flag::register(signal_hook::consts::SIGTERM, shutdown.clone())?;
    let samples = prepare(&args, &config, &shutdown)?;
    if args.dry_run {
        return Ok(());
    }
    if shutdown.load(Ordering::Relaxed) {
        return Err("replay canceled before opening radio".into());
    }
    if let sdr_hal::config::DeviceConfig::FileOutput { path, .. } = &config.radio.device
        && std::path::Path::new(path).exists()
        && std::fs::canonicalize(path)? == std::fs::canonicalize(&args.capture)?
    {
        return Err("output file must not overwrite the capture".into());
    }
    let mut hardware = RadioConfig::new(config.radio.device.clone());
    hardware.tx_rate_policy = RatePolicy::NearestWholeHz;
    hardware.tx_sample_rate_hz = config.radio.sample_rate_hz as usize;
    hardware.tx_bandwidth_hz = Some(config.tx_bandwidth_hz() as usize);
    let radio = hardware.open()?;
    let (mut tx, _) = radio.split()?;
    let result = (|| -> Result<()> {
        let actual_hz = tx.tx_sample_rate_hz();
        if !actual_hz.is_finite() || actual_hz.round() != f64::from(config.radio.sample_rate_hz) {
            return Err(format!(
                "TX rate requested={} actual={actual_hz}",
                config.radio.sample_rate_hz
            )
            .into());
        }
        tx.set_tx_frequency_hz(args.frequency_hz as f64)?;
        tx.prepare_transmit(BLOCK_SAMPLES)?;
        if shutdown.load(Ordering::Relaxed) {
            return Ok(());
        }
        tx.enable_transmit(true)?;
        eprintln!("Replay TX started. Recorded network identity is unchanged. Ctrl-C stops TX.");
        let deadline = Instant::now()
            + Duration::from_secs_f64(args.seconds)
            + Duration::from_secs(STOP_GRACE_SECONDS);
        for block in samples.chunks(BLOCK_SAMPLES) {
            if shutdown.load(Ordering::Relaxed) {
                break;
            }
            if Instant::now() >= deadline {
                return Err("replay wall-clock deadline exceeded".into());
            }
            tx.transmit(block)?;
        }
        Ok(())
    })();
    let stopped = tx.stop();
    if let Err(error) = &stopped {
        eprintln!("Replay TX stop failed: {error}");
    } else {
        eprintln!("Replay TX stopped.");
    }
    result?;
    stopped?;
    Ok(())
}

fn main() -> std::process::ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("dimrs-replay: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
