use dimrs_l2::DcchFrame;

use crate::BtsConfig;
use crate::control::{Assignment, ControlSummary};
use crate::downlink::SlotKind;
use crate::uplink::UplinkTotals;

use super::proto::{self, Direction, Integrity, L3Message, Lifecycle, Metric, Snapshot};

pub(crate) const SPECTRUM_SAMPLES: usize = 1024;
pub(crate) struct SpectrumBlock {
    pub samples: [num_complex::Complex32; SPECTRUM_SAMPLES],
    pub sample_rate_hz: u32,
    pub unix_ms: i64,
}

pub(crate) struct TxSlot {
    pub run_id: std::sync::Arc<String>,
    pub slot: u32,
    pub kind: SlotKind,
    pub dedicated: Option<(Assignment, DcchFrame)>,
    pub transfer: Option<Assignment>,
    pub units: [[u8; dimrs_l2::segment_assembler::PDU_OCTETS]; dimrs_l2::ccch::UNITS_PER_SLOT],
}

pub(crate) enum Telemetry {
    Run(Box<Snapshot>),
    Tx(TxSlot),
    Message(L3Message),
    Handoff {
        run_id: String,
        source: String,
        target: String,
    },
    Basic {
        channel: &'static str,
        session: String,
        slot: u32,
        sample_index: u64,
        frame: DcchFrame,
    },
    Gap,
    Receiver {
        uplink: UplinkTotals,
        control: ControlSummary,
        assignments: Vec<Assignment>,
        cfo_hz: Option<f64>,
        evm: Option<f64>,
    },
    Capture(proto::Capture),
    State(Lifecycle),
    Event(proto::Event),
}

pub(crate) fn number(name: &str, value: f64, unit: &str, provenance: &str) -> Metric {
    Metric {
        name: name.into(),
        number: Some(value),
        unit: unit.into(),
        provenance: provenance.into(),
        ..Default::default()
    }
}
pub(crate) fn text(name: &str, value: impl ToString, provenance: &str) -> Metric {
    Metric {
        name: name.into(),
        text: value.to_string(),
        provenance: provenance.into(),
        ..Default::default()
    }
}
pub(crate) fn unavailable(name: &str, reason: &str) -> Metric {
    Metric {
        name: name.into(),
        unavailable_reason: reason.into(),
        ..Default::default()
    }
}
pub(crate) fn initial(config: &BtsConfig, run_id: &str, configuration_yaml: String) -> Snapshot {
    let mut snapshot = Snapshot {
        run_id: run_id.into(),
        lifecycle: Lifecycle::Stopped as i32,
        configuration_yaml,
        cell: vec![
            number(
                "Downlink",
                config.downlink_frequency_hz() as f64,
                "Hz",
                "configured",
            ),
            number(
                "Uplink",
                config.uplink_frequency_hz() as f64,
                "Hz",
                "configured",
            ),
            number("Carrier", f64::from(config.cell.carrier), "", "configured"),
            number("Cell", f64::from(config.cell.cell_id), "", "configured"),
            number(
                "Color code",
                f64::from(config.cell.color_code),
                "",
                "configured",
            ),
            number("MCC", f64::from(config.cell.mcc), "", "configured"),
            number("NDC", f64::from(config.cell.ndc), "", "configured"),
            number("Nominal bandwidth", 25_000.0, "Hz", "air interface"),
            number(
                "Pool capacity",
                crate::control::dedicated_channel_pool(&config.pcch_schedule()).len() as f64,
                "channels",
                "configured schedule",
            ),
        ],
        radio: vec![
            text("Device", config.radio.device.kind_name(), "configured"),
            number(
                "Sample rate",
                f64::from(config.radio.sample_rate_hz),
                "S/s",
                "configured and validated on radio open",
            ),
            number(
                "Requested TX bandwidth",
                f64::from(config.tx_bandwidth_hz()),
                "Hz",
                "configured",
            ),
            number(
                "Requested RX bandwidth",
                f64::from(config.rx_bandwidth_hz()),
                "Hz",
                "configured",
            ),
            unavailable("Hardware clock lock", "Backend sensor is not exposed"),
            unavailable("C/I", "No calibrated estimator"),
            unavailable("RSSI", "No calibrated dBm measurement"),
            unavailable("Spectrum", "No live sample-spectrum stream"),
            unavailable("RX queue occupancy", "Radio has not started"),
            unavailable("Last uplink CFO", "No decoded uplink burst"),
            unavailable("Last uplink EVM", "No decoded uplink burst"),
        ],
        capabilities: vec![
            text(
                "Subscribers",
                "Durable provisioning and open registration. Disabled subscribers are rejected. Cryptographic authentication is not implemented.",
                "service",
            ),
            text(
                "L3 coverage",
                "Typed codecs with explicit partial, unknown and malformed outcomes. Raw bytes always retained.",
                "codec",
            ),
            text(
                "Assigned uplink",
                "Dedicated control messages are decoded and retained per phone.",
                "receiver",
            ),
            text(
                "Controls",
                "Start and stop the complete cell. Radio settings require restart.",
                "runtime",
            ),
        ],
        ..Default::default()
    };
    if let Ok(serde_json::Value::Object(fields)) = serde_json::to_value(&config.radio.device) {
        for (name, value) in fields {
            if value.is_null() {
                continue;
            }
            let label = format!("Configured {}", name.replace('_', " "));
            snapshot.radio.push(match value {
                serde_json::Value::Number(n) => number(
                    &label,
                    n.as_f64().unwrap_or_default(),
                    "",
                    "configuration, not hardware readback",
                ),
                serde_json::Value::String(s) => {
                    text(&label, s, "configuration, not hardware readback")
                }
                other => text(&label, other, "configuration"),
            });
        }
    }
    snapshot
}

pub(crate) fn message(
    run_id: &str,
    channel: &str,
    slot: u32,
    raw: Vec<u8>,
    direction: Direction,
    integrity: Integrity,
) -> L3Message {
    L3Message {
        run_id: run_id.into(),
        unix_ms: super::unix_ms(),
        slot_number: slot,
        channel: channel.into(),
        raw_pdu: raw,
        direction: direction as i32,
        integrity: integrity as i32,
        provenance: if direction == Direction::Downlink {
            "Submitted to the radio HAL. Handset receipt is not confirmed."
        } else {
            "Received from the uplink decoder."
        }
        .into(),
        ..Default::default()
    }
}

const MAX_CAPTURE_METADATA_BYTES: u64 = 1_048_576;

/// Captures saved in the capture directory, oldest first, read from their JSON metadata files.
pub(crate) fn saved_captures(
    directory: &std::path::Path,
) -> Result<Vec<proto::Capture>, super::StoreError> {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut captures = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_none_or(|extension| extension != "json")
            || entry.metadata()?.len() > MAX_CAPTURE_METADATA_BYTES
        {
            continue;
        }
        let bytes = std::fs::read(&path)?;
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        let Some(wav) = value["wav"].as_str() else {
            continue;
        };
        let name = std::path::Path::new(wav);
        if name.components().count() != 1 {
            continue;
        }
        captures.push(proto::Capture {
            path: directory.join(name).display().to_string(),
            run_id: value["run_id"].as_str().unwrap_or("imported").into(),
            session_id: value["session_id"].as_str().unwrap_or_default().into(),
            unix_ms: value["unix_nanos"]
                .as_u64()
                .map(|nanos| (nanos / 1_000_000) as i64)
                .unwrap_or_default(),
            samples: value["samples"].as_u64().unwrap_or_default(),
            sample_rate_hz: value["sample_rate_hz"].as_u64().unwrap_or_default() as u32,
            center_frequency_hz: value["center_frequency_hz"].as_u64().unwrap_or_default(),
            trigger: value["trigger"].as_str().unwrap_or("unknown").into(),
            metadata_json: bytes,
            ..Default::default()
        });
    }
    captures.sort_by(|a, b| (a.unix_ms, &a.path).cmp(&(b.unix_ms, &b.path)));
    Ok(captures)
}
