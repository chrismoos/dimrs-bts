//! `dimrs-decode`: run the batch receiver against an I/Q WAV file and print what it decoded.
//!
//! The file is read through [`IqFileRadio`], the `sdr-hal` receive radio, one block at a
//! time, so this is also the worked example of the radio trait path: construct, split, and loop
//! reads into a buffer. The default output is a human summary. `--json` writes the full
//! per-slot and Layer 2 record, including raw octets, since the input is a local file.
//!
//! The positional file is the downlink. `--uplink <FILE>` adds a second pass over the inbound
//! carrier of the same cell, recorded at the same instant: the downlink pass fixes the slot
//! grid, which the uplink scrambler is seeded from, and the uplink pass then reports its burst
//! inventory and random-access decode. The console summary leaves out the random references that
//! identify a handset, and `--json` includes them.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use num_complex::Complex32;
use sdr_hal::Radio;
use serde::Serialize;

use dimrs_coding::{ColorCode, SlotNumber};
use dimrs_l2::SdbType;
use dimrs_l3::dcch::DcchL3Body;
use dimrs_l3::system_information_0::CellStatus;
use dimrs_l3::{BroadcastMessage, SystemInformation0, SystemInformation1, message_name};
use dimrs_phy::{CenterMode, FrontEndConfig, PrepConfig, Spectrum, UplinkBurstConfig};
use dimrs_rx::layer2::{BroadcastChannel, CcchKind, DcchOutcome, Layer2EventKind};
use dimrs_rx::uplink::{
    DownlinkCompanionSlots, UplinkBurst, UplinkConfig, UplinkOutput, UplinkReceiver,
};
use dimrs_rx::{BatchConfig, BatchOutput, BatchReceiver, IqFileRadio, SlotNumberingSource};

const READ_BLOCK_SAMPLES: usize = 1 << 16;

#[derive(Parser)]
#[command(
    about = "Decode an iDEN carrier from an I/Q WAV capture",
    allow_negative_numbers = true
)]
struct Args {
    /// Stereo I/Q WAV file (column 0 I, column 1 Q).
    wav: PathBuf,
    /// Carrier offset from the file center, Hz. Omit to search for the band.
    #[arg(long)]
    center: Option<f64>,
    /// Override the input sample rate, Hz, when the header does not state one.
    #[arg(long)]
    rate: Option<u32>,
    /// Treat the input spectrum as I/Q-swapped.
    #[arg(long)]
    inverted: bool,
    /// `from-bcch` (vote over the record's BCCH) or `known:<sn0>` (a shared control carrier).
    #[arg(long, default_value = "from-bcch", value_parser = parse_slot_numbering)]
    slot_numbering: SlotNumberingSource,
    /// Force the color code instead of estimating it.
    #[arg(long, value_parser = parse_color_code)]
    color_code: Option<ColorCode>,
    /// Decode only the first `seconds` of the file.
    #[arg(long)]
    seconds: Option<f64>,
    /// Uplink I/Q WAV of the same cell, recorded at the same instant. Decoded as random access
    /// against the downlink's slot grid.
    #[arg(long)]
    uplink: Option<PathBuf>,
    /// Carrier offset of the uplink file from its center, Hz. The per-burst lock searches
    /// +-100 Hz around it.
    #[arg(long)]
    uplink_center: Option<f64>,
    /// Override the uplink input sample rate, Hz, when its header does not state one.
    #[arg(long)]
    uplink_rate: Option<u32>,
    /// Write the full per-slot and Layer 2 record here as JSON instead of printing a summary.
    #[arg(long)]
    json: Option<PathBuf>,
}

fn parse_slot_numbering(s: &str) -> Result<SlotNumberingSource, String> {
    if s == "from-bcch" {
        return Ok(SlotNumberingSource::FromBcch);
    }
    let sn0 = s
        .strip_prefix("known:")
        .ok_or_else(|| format!("expected `from-bcch` or `known:<sn0>`, got `{s}`"))?;
    let sn0 = sn0
        .parse::<u32>()
        .map_err(|e| format!("slot number: {e}"))?;
    let sn0 = SlotNumber::new(sn0).map_err(|e| e.to_string())?;
    Ok(SlotNumberingSource::Known { sn0 })
}

fn parse_color_code(s: &str) -> Result<ColorCode, String> {
    let cc = s.parse::<u8>().map_err(|e| format!("color code: {e}"))?;
    ColorCode::new(cc).map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    let args = Args::parse();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("dimrs-decode: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let radio = IqFileRadio::from_path_with_rate(&args.wav, args.rate)?;
    let rate_hz = radio.sample_rate_hz();
    let (samples, read_s) = read_all(radio, rate_hz, args.seconds)?;
    if samples.is_empty() {
        return Err("no samples read from the file".into());
    }

    let config = batch_config(args);
    let started = Instant::now();
    let out = BatchReceiver::new(config).run(&samples, rate_hz)?;
    let decode_s = started.elapsed().as_secs_f64();
    let signal_s = samples.len() as f64 / f64::from(rate_hz);

    let uplink = match &args.uplink {
        Some(path) => Some(run_uplink(args, path, &out)?),
        None => None,
    };

    match &args.json {
        Some(path) => write_json(path, &out, uplink.as_ref())?,
        None => {
            print_summary(&args.wav, &out, signal_s, read_s, decode_s);
            if let Some((uplink, uplink_decode_s)) = &uplink {
                print_uplink(
                    args.uplink.as_deref().expect("uplink ran"),
                    uplink,
                    *uplink_decode_s,
                );
            }
        }
    }
    Ok(())
}

fn run_uplink(
    args: &Args,
    path: &std::path::Path,
    downlink: &BatchOutput,
) -> Result<(UplinkOutput, f64), Box<dyn std::error::Error + Send + Sync>> {
    let slots = DownlinkCompanionSlots::from_downlink(downlink)
        .ok_or("the downlink has no slot numbering, so the uplink cannot be descrambled")?;
    let radio = IqFileRadio::from_path_with_rate(path, args.uplink_rate)?;
    let rate_hz = radio.sample_rate_hz();
    let (samples, _) = read_all(radio, rate_hz, args.seconds)?;
    if samples.is_empty() {
        return Err("no samples read from the uplink file".into());
    }
    let config = UplinkConfig {
        burst: UplinkBurstConfig {
            carrier_offset_center_hz: args.uplink_center.unwrap_or(0.0),
            ..UplinkBurstConfig::default()
        },
        ..UplinkConfig::default()
    };
    let started = Instant::now();
    let out = UplinkReceiver::new(config).run(&samples, rate_hz, &slots)?;
    Ok((out, started.elapsed().as_secs_f64()))
}

fn read_all(
    radio: IqFileRadio,
    rate_hz: u32,
    seconds: Option<f64>,
) -> Result<(Vec<Complex32>, f64), Box<dyn std::error::Error + Send + Sync>> {
    let limit = seconds.map(|s| (s * f64::from(rate_hz)).round() as usize);
    let started = Instant::now();
    let (_tx, rx) = Box::new(radio).split()?;
    let mut rx = rx.ok_or("file radio has no receive half")?;
    rx.rx_activate(None)?;
    let mut samples: Vec<Complex32> = Vec::new();
    let mut block = vec![Complex32::new(0.0, 0.0); READ_BLOCK_SAMPLES];
    loop {
        if let Some(limit) = limit
            && samples.len() >= limit
        {
            break;
        }
        let r = rx.read(&mut block, sdr_hal::ReadTimeout::NonBlocking)?;
        if r.samples_read == 0 {
            break;
        }
        let take = match limit {
            Some(limit) => r.samples_read.min(limit - samples.len()),
            None => r.samples_read,
        };
        samples.extend_from_slice(&block[..take]);
    }
    rx.stop()?;
    Ok((samples, started.elapsed().as_secs_f64()))
}

fn batch_config(args: &Args) -> BatchConfig {
    let center = match args.center {
        Some(offset_hz) => CenterMode::Fixed { offset_hz },
        None => CenterMode::Search { window: None },
    };
    let spectrum = if args.inverted {
        Spectrum::Inverted
    } else {
        Spectrum::Normal
    };
    BatchConfig {
        front_end: FrontEndConfig {
            prep: PrepConfig {
                center,
                ..PrepConfig::default()
            },
            spectrum,
            ..FrontEndConfig::default()
        },
        color_code: args.color_code,
        slot_numbering: args.slot_numbering,
        ..BatchConfig::default()
    }
}

fn print_summary(
    wav: &std::path::Path,
    out: &BatchOutput,
    signal_s: f64,
    read_s: f64,
    decode_s: f64,
) {
    let s = &out.record.summary;
    let l2 = &out.record.layer2;
    let prep = &out.prep;

    println!("file: {}", wav.display());
    println!(
        "prep: center={:.1} Hz  clock={:.2} ppm  symbol_rate={:.4} Bd  input_rate={} Hz",
        prep.center_hz, prep.clock_ppm, prep.symbol_rate_hz, prep.input_rate_hz
    );
    println!(
        "color_code={}  slot_start={}  slots={}",
        out.record.color_code, out.slot_start, s.slots
    );
    if let Some(n) = out.record.slot_numbering {
        println!("slot_numbering: sn0={} votes={}", n.sn0, n.votes);
    }
    if !out.dropped_reference_cells.is_empty() {
        println!(
            "dropped_reference_cells={}  data_evm={:.4}",
            out.dropped_reference_cells.len(),
            out.data_evm
        );
    }

    println!("sdb: crc_valid={}/{}", s.sdb_crc_valid, s.slots);
    for t in SdbType::ALL {
        let n = s.sdb_count(t);
        if n > 0 {
            println!("  {t:?} = {n}");
        }
    }

    println!(
        "ptu: crc_valid={}/{}  pcch_slots={}  bcch={}/{}  ccch={}/{}",
        s.ptu_crc_valid,
        s.ptus,
        s.pcch_slots,
        s.bcch_ptu_crc_valid,
        s.bcch_ptus,
        s.ccch_ptu_crc_valid,
        s.ccch_ptus
    );
    println!(
        "tcch: slots={}  ptu_crc_valid={}/{}",
        s.tcch_slots, s.tcch_ptu_crc_valid, s.tcch_ptus
    );
    println!(
        "dcch: crc_valid={}/{}  sessions={}  messages={}",
        s.dcch_crc_valid, s.dcch_attempts, l2.dcch_sessions, l2.dcch_messages
    );
    println!("traffic: slots={}", s.traffic_slots);

    print_broadcast(out);
    print_ccch(l2);
    print_dcch(out);

    println!(
        "rt_ratio={:.1}x (signal {:.1} s, decode {:.1} s, read {:.1} s)",
        signal_s / decode_s,
        signal_s,
        decode_s,
        read_s
    );
}

fn print_broadcast(out: &BatchOutput) {
    let mut si0: Option<SystemInformation0> = None;
    let mut si1: Option<SystemInformation1> = None;
    for e in &out.record.events {
        let Layer2EventKind::Broadcast(b) = &e.kind else {
            continue;
        };
        if b.channel != BroadcastChannel::Bcch {
            continue;
        }
        match b.message.as_ref() {
            Ok(BroadcastMessage::SystemInformation0(m)) if si0.is_none() => si0 = Some(m.clone()),
            Ok(BroadcastMessage::SystemInformation1(m)) if si1.is_none() => si1 = Some(m.clone()),
            _ => {}
        }
    }
    let l2 = &out.record.layer2;
    println!(
        "broadcast: si0={}  si1={}  tcch_messages={}",
        l2.system_information_0, l2.system_information_1, l2.tcch_messages
    );
    if let Some(si0) = &si0 {
        let ci = &si0.cell_identifier;
        println!(
            "  SI0: mcc={} ndc={} lai={} cell_id={} status={} regions={:?} operators={:?}",
            ci.network.mcc(),
            ci.network.ndc(),
            ci.local_lai,
            ci.cell_id,
            matches!(
                si0.cell_utilization.cell_status,
                CellStatus::FullyOperational
            ),
            si0.regional_networks,
            si0.operator_ids
        );
    }
    if let Some(si1) = &si1 {
        let b = &si1.cell_basic;
        println!(
            "  SI1: color_code={} pcch_carrier={} service_area_id={}",
            b.color_code, b.pcch_carrier, si1.service_area_id
        );
    }
}

fn print_ccch(l2: &dimrs_rx::layer2::Layer2Summary) {
    if l2.ccch_messages.is_empty() {
        return;
    }
    println!("ccch messages:");
    for (kind, count) in &l2.ccch_messages {
        match kind {
            CcchKind::Null => println!("  Null = {count}"),
            CcchKind::Message { pd, message_type } => {
                let name = ccch_name(*pd, *message_type);
                println!("  pd=0x{pd:X} type=0x{message_type:02X} {name} = {count}");
            }
        }
    }
}

fn ccch_name(pd: u8, message_type: u8) -> &'static str {
    message_name(
        dimrs_l3::ProtocolDiscriminator::from_nibble(pd),
        message_type,
    )
    .unwrap_or("")
}

fn print_dcch(out: &BatchOutput) {
    let mut sms = 0;
    let mut calls = 0;
    for e in &out.record.events {
        let Layer2EventKind::Dcch(evt) = &e.kind else {
            continue;
        };
        let DcchOutcome::Message { message, .. } = &evt.outcome else {
            continue;
        };
        let Ok(m) = message else {
            continue;
        };
        let t = e.slot as f64 * 0.015;
        let session = evt.session.map(|s| format!("{s:06X}")).unwrap_or_default();
        let sapi = evt.sapi;
        match &m.body {
            DcchL3Body::CpData(d) => {
                sms += 1;
                let rp = &d.rp;
                print!(
                    "  SMS  t={t:7.2}s session {session} SAPI {sapi} CP-DATA RP {} MR={}",
                    rp.rp_type.name(),
                    rp.mr
                );
                if let Some(cause) = rp.cause {
                    print!(" cause={cause}");
                }
                println!();
            }
            DcchL3Body::CpAck => {
                sms += 1;
                println!("  SMS  t={t:7.2}s session {session} SAPI {sapi} CP-ACK");
            }
            DcchL3Body::CpError { .. } => {
                sms += 1;
                println!("  SMS  t={t:7.2}s session {session} SAPI {sapi} CP-ERROR");
            }
            DcchL3Body::Setup(s) => {
                calls += 1;
                println!(
                    "  CALL t={t:7.2}s session {session} Setup calling={} called={}",
                    s.calling().unwrap_or("?"),
                    s.called().unwrap_or("?")
                );
            }
            _ => {}
        }
    }
    if sms > 0 || calls > 0 {
        println!("dcch: sms={sms} call_logs={calls}");
    }
}

/// Random references identify a handset, so only their count appears here and `--json` includes the values.
fn print_uplink(path: &std::path::Path, out: &UplinkOutput, decode_s: f64) {
    let s = &out.summary;
    println!("uplink file: {}", path.display());
    println!(
        "uplink: input_rate={} Hz  signal={:.1} s  power_regions={}  bursts={}",
        out.input_rate_hz, out.record_s, s.power_regions, s.bursts
    );
    println!(
        "uplink bursts: sub_slot_0={}  sub_slot_1={}  off_grid={}  crc19_valid={}/{}  \
         color_code_agreed={}/{}",
        s.sub_slot_bursts[0],
        s.sub_slot_bursts[1],
        s.unplaced_bursts,
        s.crc_valid,
        s.bursts,
        s.color_code_agreed,
        s.bursts
    );
    println!(
        "uplink messages: channel_requests={}  distinct_random_references={}",
        s.channel_requests, s.distinct_random_references
    );
    for (reason, count) in &s.setup_reasons {
        println!("  setup reason {reason} = {count}");
    }
    if s.bursts > 0 {
        println!("uplink inventory:");
        for burst in &out.bursts {
            println!("  {}", burst_line(burst));
        }
    }
    print_uplink_messages(out);
    println!(
        "uplink rt_ratio={:.1}x (signal {:.1} s, decode {:.1} s)",
        out.record_s / decode_s,
        out.record_s,
        decode_s
    );
}

/// One inventory line. No random reference: it identifies a handset.
fn burst_line(burst: &UplinkBurst) -> String {
    let slot = match (burst.slot_number, burst.position) {
        (Some(sn), Some(p)) => format!("sn={sn} sub={}", p.sub_slot),
        _ => "sn=? sub=?".to_string(),
    };
    let reason = match burst.channel_request() {
        Some(r) => format!(" {}", r.setup_reason),
        None => String::new(),
    };
    format!(
        "t={:8.3}s {slot} score={:.3} cfo={:+.0} Hz cc={}/{} evm={:4.1}% crc={}{reason}",
        burst.time_s,
        burst.sync_score,
        burst.carrier_offset_hz,
        burst.color_code[0],
        burst.color_code[1],
        100.0 * burst.data_evm,
        if burst.crc_valid { "ok" } else { "fail" }
    )
}

fn print_uplink_messages(out: &UplinkOutput) {
    let mut printed = 0;
    for burst in &out.bursts {
        let Some(request) = burst.channel_request() else {
            continue;
        };
        let slot = match (burst.slot_number, burst.position) {
            (Some(sn), Some(p)) => format!("sn={sn} sub={}", p.sub_slot),
            _ => "sn=? sub=?".to_string(),
        };
        let octets = burst
            .octets
            .map(|o| o.iter().map(|v| format!("{v:02X}")).collect::<String>())
            .unwrap_or_default();
        println!(
            "  RACH t={:8.3}s {slot} {} random_ref=${:06X} octets={octets}",
            burst.time_s, request.setup_reason, request.random_reference,
        );
        printed += 1;
    }
    if printed > 0 {
        println!("uplink decoded messages: {printed}");
    }
}

#[derive(Serialize)]
struct SlotNumberingJson {
    sn0: u16,
    votes: usize,
}

#[derive(Serialize)]
struct PrepJson {
    input_rate_hz: u32,
    center_hz: f64,
    symbol_rate_hz: f64,
    clock_ppm: f64,
}

#[derive(Serialize)]
struct SlotJson {
    index: usize,
    sn: Option<u16>,
    sdb_type: Option<u8>,
    sdb_crc_valid: bool,
    channel: &'static str,
}

#[derive(Serialize)]
struct PowerRegionJson {
    start_s: f64,
    duration_ms: f64,
    peak_db_over_floor: f64,
    mean_db_over_floor: f64,
}

#[derive(Serialize)]
struct UplinkBurstJson {
    time_s: f64,
    slot_number: Option<u16>,
    sub_slot: Option<u8>,
    sync_score: f64,
    carrier_offset_hz: f64,
    color_code: [u8; 2],
    data_evm: f64,
    crc19_valid: bool,
    gain_sigma_symbols: Option<f64>,
    metric: Option<f64>,
    octets: Option<String>,
    setup_reason: Option<String>,
    random_reference: Option<String>,
    message: Option<dimrs_l3::RachMessage>,
}

#[derive(Serialize)]
struct UplinkJson<'a> {
    input_rate_hz: u32,
    record_s: f64,
    noise_floor: f64,
    summary: &'a dimrs_rx::UplinkSummary,
    power_regions: Vec<PowerRegionJson>,
    bursts: Vec<UplinkBurstJson>,
}

#[derive(Serialize)]
struct RecordJson<'a> {
    prep: PrepJson,
    slot_start: usize,
    color_code: u8,
    slot_numbering: Option<SlotNumberingJson>,
    summary: &'a dimrs_rx::DecodeSummary,
    layer2: &'a dimrs_rx::layer2::Layer2Summary,
    slots: Vec<SlotJson>,
    events: &'a [dimrs_rx::Layer2Event],
    #[serde(skip_serializing_if = "Option::is_none")]
    uplink: Option<UplinkJson<'a>>,
}

fn uplink_json(out: &UplinkOutput) -> UplinkJson<'_> {
    UplinkJson {
        input_rate_hz: out.input_rate_hz,
        record_s: out.record_s,
        noise_floor: out.noise_floor,
        summary: &out.summary,
        power_regions: out
            .regions
            .iter()
            .map(|r| PowerRegionJson {
                start_s: r.start_s,
                duration_ms: r.duration_ms,
                peak_db_over_floor: r.peak_db,
                mean_db_over_floor: r.mean_db,
            })
            .collect(),
        bursts: out
            .bursts
            .iter()
            .map(|b| {
                let request = b.channel_request();
                UplinkBurstJson {
                    time_s: b.time_s,
                    slot_number: b.slot_number.map(|sn| sn.get()),
                    sub_slot: b.position.map(|p| p.sub_slot),
                    sync_score: b.sync_score,
                    carrier_offset_hz: b.carrier_offset_hz,
                    color_code: [b.color_code[0].get(), b.color_code[1].get()],
                    data_evm: b.data_evm,
                    crc19_valid: b.crc_valid,
                    gain_sigma_symbols: b.gain_sigma_symbols,
                    metric: b.metric,
                    octets: b
                        .octets
                        .map(|o| o.iter().map(|v| format!("{v:02X}")).collect()),
                    setup_reason: request.map(|r| r.setup_reason.to_string()),
                    random_reference: request.map(|r| format!("${:06X}", r.random_reference)),
                    message: b.message,
                }
            })
            .collect(),
    }
}

fn write_json(
    path: &std::path::Path,
    out: &BatchOutput,
    uplink: Option<&(UplinkOutput, f64)>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use dimrs_rx::SlotChannel;
    let slots = out
        .record
        .slots
        .iter()
        .map(|slot| SlotJson {
            index: slot.index,
            sn: slot.sn.map(|sn| sn.get()),
            sdb_type: slot.sdb_fields.map(|f| f.sdb_type().wire()),
            sdb_crc_valid: slot.sdb.is_some(),
            channel: match slot.channel {
                SlotChannel::Undecoded => "undecoded",
                SlotChannel::Pcch(_) => "pcch",
                SlotChannel::Tcch(_) => "tcch",
                SlotChannel::Dcch(_) => "dcch",
                SlotChannel::Traffic => "traffic",
            },
        })
        .collect();
    let record = RecordJson {
        prep: PrepJson {
            input_rate_hz: out.prep.input_rate_hz,
            center_hz: out.prep.center_hz,
            symbol_rate_hz: out.prep.symbol_rate_hz,
            clock_ppm: out.prep.clock_ppm,
        },
        slot_start: out.slot_start,
        color_code: out.record.color_code.get(),
        slot_numbering: out.record.slot_numbering.map(|n| SlotNumberingJson {
            sn0: n.sn0.get(),
            votes: n.votes,
        }),
        summary: &out.record.summary,
        layer2: &out.record.layer2,
        slots,
        events: &out.record.events,
        uplink: uplink.map(|(u, _)| uplink_json(u)),
    };
    let mut f = std::fs::File::create(path)?;
    f.write_all(serde_json::to_string_pretty(&record)?.as_bytes())?;
    f.write_all(b"\n")?;
    println!("wrote {}", path.display());
    Ok(())
}
