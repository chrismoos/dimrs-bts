//! TX and RX readback must round to the configured whole-Hz rate used by the slot clock.

use std::path::Path;

use log::info;

use sdr_hal::config::{DeviceConfig, RadioConfig, RatePolicy};
use sdr_hal::memory::{MemoryRadio, MemoryRadioHandle};
use sdr_hal::{Radio, RadioRx, RadioTx};

use crate::BtsError;
use crate::config::BtsConfig;

pub const LOOPBACK_KIND: &str = "loopback";
const NANOS_PER_SECOND: f64 = 1e9;

pub struct RadioHalves {
    pub kind: &'static str,
    pub tx: Box<dyn RadioTx>,
    /// `None` for a backend that cannot receive.
    pub rx: Option<Box<dyn RadioRx>>,
    pub sample_rate_hz: u32,
    /// Hardware tick rate of both halves, ticks per second.
    pub tick_rate: u64,
    pub downlink_frequency_hz: u64,
    pub uplink_frequency_hz: u64,
}

impl RadioHalves {
    /// Added to a receive sample index to give the transmit sample index of the same slot.
    pub fn timing_offset_samples(&self, pulse_delay_samples: usize) -> i64 {
        timing_offset_samples(
            pulse_delay_samples,
            self.tx.rx_to_tx_delay_ns(),
            self.sample_rate_hz,
        )
    }
}

/// `rx_to_tx_delay_ns` is negative for a radio that receives its own signal late.
fn timing_offset_samples(
    pulse_delay_samples: usize,
    rx_to_tx_delay_ns: Option<i64>,
    sample_rate_hz: u32,
) -> i64 {
    let device_samples =
        rx_to_tx_delay_ns.unwrap_or(0) as f64 * f64::from(sample_rate_hz) / NANOS_PER_SECOND;
    device_samples.round() as i64 - pulse_delay_samples as i64
}

pub fn open(config: &BtsConfig) -> Result<RadioHalves, BtsError> {
    let sample_rate_hz = config.radio.sample_rate_hz;
    let configure_rx = config.radio.device.has_rx();
    info!(
        "radio analog bandwidth requested: tx_hz={} rx_hz={}",
        config.tx_bandwidth_hz(),
        config.rx_bandwidth_hz()
    );
    let kind = config.radio.device.kind_name();

    info!(
        "radio: kind={kind} rate={sample_rate_hz} tx_hz={} rx_hz={} rx={configure_rx}",
        config.downlink_frequency_hz(),
        config.uplink_frequency_hz()
    );

    if let DeviceConfig::FileOutput { path, .. } = &config.radio.device
        && let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| BtsError::radio(format!("{}: {e}", parent.display()).into()))?;
    }

    let mut hardware = RadioConfig::new(config.radio.device.clone());
    hardware.tx_rate_policy = RatePolicy::NearestWholeHz;
    hardware.rx_rate_policy = RatePolicy::NearestWholeHz;
    hardware.tx_sample_rate_hz = sample_rate_hz as usize;
    hardware.tx_bandwidth_hz = Some(config.tx_bandwidth_hz() as usize);
    hardware.rx_sample_rate_hz = configure_rx.then_some(sample_rate_hz as usize);
    hardware.rx_bandwidth_hz = configure_rx.then_some(config.rx_bandwidth_hz() as usize);
    hardware.calibrate_loop_delay =
        configure_rx && config.radio.device.rx_to_tx_delay_ns().is_none();
    let mut radio = hardware.open().map_err(BtsError::radio)?;

    if let Some(requested_db) = config.radio.network_tx_gain_db {
        if radio.tx_gain_range_db().is_none() {
            return Err(BtsError::Config {
                field: "radio.network_tx_gain_db",
                detail: "the network radio does not expose client-controlled TX gain".into(),
            });
        }
        let applied_db = radio.set_tx_gain(requested_db).map_err(BtsError::radio)?;
        info!("Network radio TX gain: requested={requested_db} dB applied={applied_db} dB");
    }

    if let Some(offset_hz) = config.radio.tx_lo_offset_hz {
        radio
            .set_tx_lo_offset_hz(offset_hz)
            .map_err(BtsError::radio)?;
        info!("radio TX LO offset requested: {offset_hz} Hz");
    }

    let halves = tune_and_split(config, radio, kind)?;
    if configure_rx && halves.rx.is_none() {
        return Err(BtsError::NoReceiveHalf { kind });
    }
    Ok(halves)
}

/// Opens an in-process loopback radio in place of the configured one, with the handle that
/// returns the transmitted samples and accepts the uplink samples.
///
/// `buffer_blocks` is the depth of both directions. It bounds how far transmit may run ahead of
/// whatever is draining it, which is what paces a run that no hardware clock paces.
pub fn loopback(
    config: &BtsConfig,
    buffer_blocks: usize,
) -> Result<(RadioHalves, MemoryRadioHandle), BtsError> {
    let sample_rate_hz = config.radio.sample_rate_hz;
    info!(
        "radio: kind={LOOPBACK_KIND} rate={sample_rate_hz} tx_hz={} rx_hz={} \
         buffer_blocks={buffer_blocks}",
        config.downlink_frequency_hz(),
        config.uplink_frequency_hz()
    );
    let (mut radio, handle) = MemoryRadio::new(buffer_blocks);
    radio
        .set_tx_sample_rate(sample_rate_hz as f64)
        .map_err(BtsError::radio)?;
    radio
        .set_tx_bandwidth(config.tx_bandwidth_hz() as usize)
        .map_err(BtsError::radio)?;
    radio
        .setup_rx(
            0,
            "",
            f64::from(sample_rate_hz),
            f64::from(config.rx_bandwidth_hz()),
            None,
        )
        .map_err(BtsError::radio)?;
    let halves = tune_and_split(config, Box::new(radio), LOOPBACK_KIND)?;
    if halves.rx.is_none() {
        return Err(BtsError::NoReceiveHalf {
            kind: LOOPBACK_KIND,
        });
    }
    Ok((halves, handle))
}

fn tune_and_split(
    config: &BtsConfig,
    radio: Box<dyn Radio>,
    kind: &'static str,
) -> Result<RadioHalves, BtsError> {
    let sample_rate_hz = config.radio.sample_rate_hz;
    let downlink_frequency_hz = config.downlink_frequency_hz();
    let (mut tx, mut rx) = radio.split().map_err(BtsError::radio)?;
    tx.set_tx_frequency_hz(downlink_frequency_hz as f64)
        .map_err(BtsError::radio)?;
    if let Some(rx) = rx.as_mut() {
        rx.set_rx_frequency(config.uplink_frequency_hz() as f64)
            .map_err(BtsError::radio)?;
    }
    validate_sample_rate(tx.tx_sample_rate_hz(), sample_rate_hz, "TX")?;
    if let Some(rx) = rx.as_ref() {
        validate_sample_rate(rx.rx_sample_rate_hz(), sample_rate_hz, "RX")?;
    }
    let tick_rate = tx.tick_rate();
    Ok(RadioHalves {
        kind,
        tx,
        rx,
        sample_rate_hz,
        tick_rate,
        downlink_frequency_hz,
        uplink_frequency_hz: config.uplink_frequency_hz(),
    })
}

fn validate_sample_rate(
    actual_hz: f64,
    requested_hz: u32,
    direction: &str,
) -> Result<(), BtsError> {
    if !actual_hz.is_finite() || actual_hz <= 0.0 || actual_hz.round() != f64::from(requested_hz) {
        return Err(BtsError::Config {
            field: "radio.sample_rate_hz",
            detail: format!("{direction} applied {actual_hz} Hz for a requested {requested_hz} Hz"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn the_timing_offset_cancels_the_pulse_and_loop_delays() {
        assert_eq!(timing_offset_samples(1600, None, 800_000), -1600);
        assert_eq!(timing_offset_samples(1600, Some(-125_000), 800_000), -1700);
        assert_eq!(timing_offset_samples(1296, Some(1_000), 648_000), -1295);
    }

    const EXAMPLE: &str = include_str!("../tests/data/bts.example.yaml");

    fn config_with_radio(block: &str) -> BtsConfig {
        let text = EXAMPLE.replace("  kind: noop\n", block);
        BtsConfig::parse(&text, Path::new("bts.example.yaml")).expect("valid configuration")
    }

    #[test]
    fn fractional_readback_is_accepted_when_it_rounds_to_the_requested_rate() {
        const REQUESTED_HZ: u32 = 1_555_200;
        for actual_hz in [
            f64::from(REQUESTED_HZ),
            f64::from(REQUESTED_HZ) - 0.25,
            f64::from(REQUESTED_HZ) + 0.25,
            1_555_200.015_797_334_5,
        ] {
            for direction in ["TX", "RX"] {
                assert!(validate_sample_rate(actual_hz, REQUESTED_HZ, direction).is_ok());
            }
        }
        for actual_hz in [
            f64::from(REQUESTED_HZ) - 0.51,
            f64::from(REQUESTED_HZ) + 0.51,
            0.0,
            -1.0,
            f64::NAN,
            f64::INFINITY,
        ] {
            for direction in ["TX", "RX"] {
                assert!(validate_sample_rate(actual_hz, REQUESTED_HZ, direction).is_err());
            }
        }
    }

    #[test]
    fn the_noop_radio_opens_with_both_halves_at_the_configured_rate() {
        let config = config_with_radio("  kind: noop\n");
        let halves = open(&config).expect("the noop radio always opens");
        assert_eq!(halves.kind, "noop");
        assert_eq!(halves.sample_rate_hz, 1_000_000);
        assert_eq!(halves.downlink_frequency_hz, 855_312_500);
        assert_eq!(halves.uplink_frequency_hz, 810_312_500);
        assert!(halves.rx.is_some());
        assert_eq!(halves.tx.tick_rate(), halves.tick_rate);
        assert_eq!(halves.tx.tx_sample_rate_hz(), 1_000_000.0);
        assert_eq!(halves.rx.as_ref().unwrap().rx_sample_rate_hz(), 1_000_000.0);
    }

    #[test]
    fn the_file_radio_opens_transmit_only() {
        let dir = std::env::temp_dir().join("dimrs-bts-radio-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("downlink.wav");
        let config = config_with_radio(&format!(
            "  kind: file_output\n  path: {}\n",
            path.display()
        ));
        let halves = open(&config).expect("the file radio opens");
        assert_eq!(halves.kind, "file_output");
        assert!(halves.rx.is_none());
        drop(halves);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn the_loopback_radio_opens_with_both_halves_and_a_handle() {
        let config = config_with_radio("  kind: noop\n");
        let (mut halves, handle) = loopback(&config, 4).expect("the loopback radio always opens");
        assert_eq!(halves.kind, LOOPBACK_KIND);
        assert_eq!(halves.sample_rate_hz, config.radio.sample_rate_hz);
        assert_eq!(halves.downlink_frequency_hz, 855_312_500);
        assert_eq!(halves.uplink_frequency_hz, 810_312_500);

        let sent = [num_complex::Complex32::new(0.25, -0.5)];
        halves.tx.transmit(&sent).expect("transmit is accepted");
        let block = handle.output.recv().expect("the handle sees the samples");
        assert_eq!(block.samples, sent);

        handle
            .input
            .send(sdr_hal::memory::IqBlock {
                samples: vec![num_complex::Complex32::new(1.0, 2.0); 3],
                time_ticks: None,
                discontinuity: false,
            })
            .expect("the receive half is alive");
        let mut rx = halves.rx.take().expect("the loopback radio receives");
        rx.rx_activate(None).unwrap();
        let mut out = [num_complex::Complex32::default(); 3];
        let read = rx
            .read(&mut out, sdr_hal::ReadTimeout::NonBlocking)
            .expect("the injected block reads");
        assert_eq!(read.samples_read, 3);
        assert_eq!(out[0], num_complex::Complex32::new(1.0, 2.0));
    }
}
