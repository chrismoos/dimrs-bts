//! Raw uplink I/Q captures retain pre-trigger samples and slot timing for offline decoding.

use std::collections::VecDeque;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use hound::{SampleFormat, WavSpec, WavWriter};
use log::{debug, error, info, warn};
use num_complex::Complex32;
use serde::Serialize;

use crate::BtsError;
use crate::config::{CaptureConfig, CaptureFormat, CaptureTrigger};
use crate::control::Assignment;

const I16_FULL_SCALE: f32 = 32_767.0;
const WAV_HEADER_RESERVE_BYTES: u64 = 4096;
const SIDECAR_RESERVE_BYTES: u64 = 65_536;
const CAPTURE_PAIR_FILES: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerReason {
    DispatchAccess,
    DecodeFailure,
    RandomAccess,
    Assignment,
    ChannelTransfer,
    Speech,
    Always,
}

impl TriggerReason {
    fn name(self) -> &'static str {
        match self {
            Self::DispatchAccess => "dispatch_access",
            Self::DecodeFailure => "decode_failure",
            Self::RandomAccess => "random_access",
            Self::Assignment => "assignment",
            Self::ChannelTransfer => "channel_transfer",
            Self::Speech => "speech",
            Self::Always => "always",
        }
    }

    fn configured_trigger(self) -> CaptureTrigger {
        match self {
            Self::DispatchAccess => CaptureTrigger::DispatchAccess,
            Self::DecodeFailure => CaptureTrigger::DecodeFailure,
            Self::RandomAccess => CaptureTrigger::RandomAccess,
            Self::Assignment => CaptureTrigger::Assignment,
            Self::ChannelTransfer => CaptureTrigger::ChannelTransfer,
            Self::Speech => CaptureTrigger::Speech,
            Self::Always => CaptureTrigger::AlwaysUplink,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AssignmentRecord {
    pub random_reference: u32,
    pub carrier: u16,
    pub channel_identifier: u8,
    pub interleave: u8,
    pub offset: u8,
    pub request_reference_sub_slot: u8,
    pub request_reference_slot_number: u16,
    pub setup_reason: String,
    pub assigned_at_slot: u64,
}

impl From<&Assignment> for AssignmentRecord {
    fn from(assignment: &Assignment) -> Self {
        Self {
            random_reference: assignment.random_reference,
            carrier: assignment.carrier,
            channel_identifier: assignment.channel.channel_identifier,
            interleave: assignment.channel.channel.interleave,
            offset: assignment.channel.channel.offset,
            request_reference_sub_slot: assignment.request_reference.sub_slot,
            request_reference_slot_number: assignment.request_reference.slot_number,
            setup_reason: assignment.setup_reason.to_string(),
            assigned_at_slot: assignment.assigned_at_slot,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub reason: TriggerReason,
    pub slot_number: u16,
    pub assignment: Option<AssignmentRecord>,
}

impl Trigger {
    pub fn new(reason: TriggerReason, slot_number: u16) -> Self {
        Self {
            reason,
            slot_number,
            assignment: None,
        }
    }

    pub fn with_assignment(mut self, assignment: &Assignment) -> Self {
        self.assignment = Some(AssignmentRecord::from(assignment));
        self
    }
}

#[derive(Clone, Debug, Serialize)]
struct Sidecar {
    wav: String,
    center_frequency_hz: u64,
    sample_rate_hz: u32,
    /// `f32` or `i16`.
    sample_format: &'static str,
    slot_number: u16,
    trigger: TriggerReason,
    pre_trigger_samples: usize,
    /// Receive-stream sample index of the file's first sample.
    first_sample_index: u64,
    samples: u64,
    unix_nanos: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    run_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_id: Option<String>,
    timing: Option<CaptureTiming>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assignment: Option<AssignmentRecord>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CaptureTiming {
    pub timing_offset_samples: i64,
    pub sub_slot_phase_slots: f64,
    pub phase_tolerance_slots: f64,
    pub slot_zero: u16,
}

struct Active {
    writer: WavWriter<BufWriter<File>>,
    wav_path: PathBuf,
    sidecar: Sidecar,
    remaining: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureSummary {
    pub files_written: u64,
    pub triggers_ignored: u64,
    pub samples_written: u64,
}

impl std::fmt::Display for CaptureSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "capture_files={} samples={} triggers_ignored={}",
            self.files_written, self.samples_written, self.triggers_ignored
        )
    }
}

pub struct CaptureRecorder {
    config: CaptureConfig,
    center_frequency_hz: u64,
    sample_rate_hz: u32,
    pre_samples: usize,
    post_samples: usize,
    ring: VecDeque<Complex32>,
    active: Option<Active>,
    samples_seen: u64,
    summary: CaptureSummary,
    operations: Option<crate::operations::Hub>,
    timing: Option<CaptureTiming>,
    quota_warned: bool,
    failed: bool,
}

impl CaptureRecorder {
    /// Recorder for `config`. The directory is created on the first capture, not here, so a run
    /// with no trigger leaves nothing behind.
    pub fn new(config: &CaptureConfig, center_frequency_hz: u64, sample_rate_hz: u32) -> Self {
        let samples_per_ms = sample_rate_hz as usize / 1000;
        Self {
            config: config.clone(),
            center_frequency_hz,
            sample_rate_hz,
            pre_samples: config.pre_ms as usize * samples_per_ms,
            post_samples: config.post_ms as usize * samples_per_ms,
            ring: VecDeque::new(),
            active: None,
            samples_seen: 0,
            summary: CaptureSummary::default(),
            operations: None,
            timing: None,
            quota_warned: false,
            failed: false,
        }
    }

    pub(crate) fn timing(&mut self, timing: CaptureTiming) {
        self.timing = Some(timing);
    }

    pub(crate) fn observe(&mut self, operations: Option<crate::operations::Hub>) {
        self.operations = operations;
    }

    pub fn summary(&self) -> CaptureSummary {
        self.summary
    }

    pub fn is_recording(&self) -> bool {
        self.active.is_some()
    }

    pub fn is_armed(&self) -> bool {
        !self.failed && !self.config.triggers.is_empty()
    }

    // A storage failure stops recording for the rest of the run. Reception and the cell
    // continue, and the files already closed are kept.
    fn contain<T>(&mut self, result: Result<T, BtsError>, fallback: T) -> T {
        match result {
            Ok(value) => value,
            Err(error) => {
                error!("capture recording stopped for this run: {error}");
                self.failed = true;
                self.active = None;
                self.ring.clear();
                fallback
            }
        }
    }

    pub fn records_continuously(&self) -> bool {
        self.config.triggers_on(CaptureTrigger::AlwaysUplink)
    }

    pub fn push(&mut self, samples: &[Complex32]) -> Result<(), BtsError> {
        let result = self.push_samples(samples);
        self.contain(result, ());
        Ok(())
    }

    fn push_samples(&mut self, samples: &[Complex32]) -> Result<(), BtsError> {
        if !self.is_armed() {
            self.samples_seen += samples.len() as u64;
            return Ok(());
        }
        let mut rest = samples;
        if let Some(active) = &mut self.active {
            let take = rest.len().min(active.remaining);
            Self::write(active, &rest[..take], self.config.format)?;
            active.remaining -= take;
            self.summary.samples_written += take as u64;
            rest = &rest[take..];
            if active.remaining == 0 {
                self.close()?;
            }
        }
        self.remember(rest);
        self.samples_seen += samples.len() as u64;
        Ok(())
    }

    pub fn trigger(&mut self, trigger: &Trigger) -> Result<bool, BtsError> {
        if self.failed {
            return Ok(false);
        }
        let result = self.open_for(trigger);
        Ok(self.contain(result, false))
    }

    fn open_for(&mut self, trigger: &Trigger) -> Result<bool, BtsError> {
        if !self.config.triggers_on(trigger.reason.configured_trigger()) {
            self.summary.triggers_ignored += 1;
            debug!(
                "capture trigger {} ignored, not configured",
                trigger.reason.name()
            );
            return Ok(false);
        }
        if self.active.is_some() && trigger.reason == TriggerReason::ChannelTransfer {
            self.close()?;
        }
        if self.active.is_some() {
            self.summary.triggers_ignored += 1;
            debug!(
                "capture trigger {} ignored, a capture is already open",
                trigger.reason.name()
            );
            return Ok(false);
        }
        let opened = self.open(trigger)?;
        if !opened {
            self.summary.triggers_ignored += 1;
        }
        Ok(opened)
    }

    /// Closes any open capture. Called at shutdown so the last file has a valid header.
    pub fn finish(&mut self) -> Result<(), BtsError> {
        if self.active.is_some() {
            let result = self.close();
            self.contain(result, ());
        }
        Ok(())
    }

    pub(crate) fn discontinuity(&mut self, first_sample_index: u64) -> Result<(), BtsError> {
        self.finish()?;
        self.ring.clear();
        self.samples_seen = first_sample_index;
        Ok(())
    }

    fn remember(&mut self, samples: &[Complex32]) {
        if self.pre_samples == 0 {
            return;
        }
        for &sample in samples {
            if self.ring.len() == self.pre_samples {
                self.ring.pop_front();
            }
            self.ring.push_back(sample);
        }
    }

    fn quota_permits(&mut self) -> Result<bool, BtsError> {
        let io_error = |source| BtsError::CaptureIo {
            path: self.config.dir.display().to_string(),
            source,
        };
        let mut bytes = 0u64;
        let mut files = 0usize;
        for entry in std::fs::read_dir(&self.config.dir).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let metadata = std::fs::symlink_metadata(entry.path()).map_err(io_error)?;
            if metadata.is_file() {
                bytes = bytes.saturating_add(metadata.len());
                files = files.saturating_add(1);
            }
        }
        let bytes_per_sample = match self.config.format {
            CaptureFormat::WavF32 => 8u64,
            CaptureFormat::WavI16 => 4u64,
        };
        let needed = (self.ring.len() as u64)
            .saturating_add(self.post_samples as u64)
            .saturating_mul(bytes_per_sample)
            .saturating_add(WAV_HEADER_RESERVE_BYTES + SIDECAR_RESERVE_BYTES);
        let permitted = files.saturating_add(CAPTURE_PAIR_FILES) <= self.config.max_files
            && bytes.saturating_add(needed) <= self.config.max_bytes;
        if !permitted && !self.quota_warned {
            warn!(
                "capture quota reached: dir={} files={files}/{} bytes={bytes}/{} reserved_bytes={needed}. Capture writing paused until space is freed or limits are increased",
                self.config.dir.display(),
                self.config.max_files,
                self.config.max_bytes
            );
        } else if permitted && self.quota_warned {
            info!(
                "capture quota recovered: dir={}. Capture writing resumed",
                self.config.dir.display()
            );
        }
        self.quota_warned = !permitted;
        Ok(permitted)
    }

    fn open(&mut self, trigger: &Trigger) -> Result<bool, BtsError> {
        std::fs::create_dir_all(&self.config.dir).map_err(|source| BtsError::CaptureIo {
            path: self.config.dir.display().to_string(),
            source,
        })?;
        if !self.quota_permits()? {
            return Ok(false);
        }
        let unix_nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let stem = format!("{unix_nanos}-{}", trigger.reason.name());
        let wav_path = self.config.dir.join(format!("{stem}.wav"));
        let writer =
            WavWriter::create(&wav_path, self.spec()).map_err(|source| BtsError::CaptureWav {
                path: wav_path.display().to_string(),
                source,
            })?;
        let pre_trigger_samples = self.ring.len();
        let mut active = Active {
            writer,
            sidecar: Sidecar {
                wav: wav_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                center_frequency_hz: self.center_frequency_hz,
                sample_rate_hz: self.sample_rate_hz,
                sample_format: match self.config.format {
                    CaptureFormat::WavF32 => "f32",
                    CaptureFormat::WavI16 => "i16",
                },
                slot_number: trigger.slot_number,
                trigger: trigger.reason,
                pre_trigger_samples,
                first_sample_index: self.samples_seen.saturating_sub(pre_trigger_samples as u64),
                samples: 0,
                unix_nanos,
                run_id: self.operations.as_ref().map(|hub| (*hub.run_id).clone()),
                session_id: self.operations.as_ref().and_then(|hub| {
                    trigger.assignment.as_ref().map(|assignment| {
                        format!(
                            "{}/{}/{}",
                            hub.run_id, assignment.assigned_at_slot, assignment.channel_identifier
                        )
                    })
                }),
                timing: self.timing.clone(),
                assignment: trigger.assignment.clone(),
            },
            wav_path,
            remaining: self.post_samples,
        };
        let history: Vec<Complex32> = self.ring.drain(..).collect();
        Self::write(&mut active, &history, self.config.format)?;
        self.summary.samples_written += history.len() as u64;
        info!(
            "capture opened {} trigger={} sn={} pre_trigger_samples={pre_trigger_samples} \
             post_samples={} center_hz={}",
            active.wav_path.display(),
            trigger.reason.name(),
            trigger.slot_number,
            active.remaining,
            self.center_frequency_hz
        );
        self.active = Some(active);
        Ok(true)
    }

    fn close(&mut self) -> Result<(), BtsError> {
        let Some(mut active) = self.active.take() else {
            return Ok(());
        };
        active.sidecar.samples = u64::from(active.writer.len()) / 2;
        let wav_path = active.wav_path.clone();
        active
            .writer
            .finalize()
            .map_err(|source| BtsError::CaptureWav {
                path: wav_path.display().to_string(),
                source,
            })?;
        let sidecar_path = wav_path.with_extension("json");
        let json = serde_json::to_string_pretty(&active.sidecar)
            .unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"));
        std::fs::write(&sidecar_path, &json).map_err(|source| BtsError::CaptureIo {
            path: sidecar_path.display().to_string(),
            source,
        })?;
        if let Some(hub) = &self.operations {
            hub.push(crate::operations::telemetry::Telemetry::Capture(
                crate::operations::proto::Capture {
                    path: wav_path.display().to_string(),
                    run_id: (*hub.run_id).clone(),
                    session_id: active.sidecar.session_id.clone().unwrap_or_default(),
                    unix_ms: crate::operations::unix_ms(),
                    samples: active.sidecar.samples,
                    sample_rate_hz: active.sidecar.sample_rate_hz,
                    center_frequency_hz: active.sidecar.center_frequency_hz,
                    trigger: active.sidecar.trigger.name().into(),
                    metadata_json: json.into_bytes(),
                    ..Default::default()
                },
            ));
        }
        self.summary.files_written += 1;
        info!(
            "capture closed {} samples={} sidecar={}",
            wav_path.display(),
            active.sidecar.samples,
            sidecar_path.display()
        );
        Ok(())
    }

    fn spec(&self) -> WavSpec {
        let (bits_per_sample, sample_format) = match self.config.format {
            CaptureFormat::WavF32 => (32, SampleFormat::Float),
            CaptureFormat::WavI16 => (16, SampleFormat::Int),
        };
        WavSpec {
            channels: 2,
            sample_rate: self.sample_rate_hz,
            bits_per_sample,
            sample_format,
        }
    }

    fn write(
        active: &mut Active,
        samples: &[Complex32],
        format: CaptureFormat,
    ) -> Result<(), BtsError> {
        let fail = |source: hound::Error| BtsError::CaptureWav {
            path: active.wav_path.display().to_string(),
            source,
        };
        for sample in samples {
            match format {
                CaptureFormat::WavF32 => {
                    active.writer.write_sample(sample.re).map_err(fail)?;
                    active.writer.write_sample(sample.im).map_err(fail)?;
                }
                CaptureFormat::WavI16 => {
                    let quantize = |v: f32| (v.clamp(-1.0, 1.0) * I16_FULL_SCALE) as i16;
                    active
                        .writer
                        .write_sample(quantize(sample.re))
                        .map_err(fail)?;
                    active
                        .writer
                        .write_sample(quantize(sample.im))
                        .map_err(fail)?;
                }
            }
        }
        Ok(())
    }
}

impl Drop for CaptureRecorder {
    fn drop(&mut self) {
        if let Err(error) = self.finish() {
            warn!("closing the last capture failed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    const RATE_HZ: u32 = 100_000;
    const CENTER_HZ: u64 = 810_312_500;

    #[test]
    fn storage_failure_stops_recording_without_failing_reception() {
        let blocker = temp_dir("storage-failure");
        std::fs::write(&blocker, b"not a directory").unwrap();
        let settings = config(
            &blocker.join("captures"),
            vec![CaptureTrigger::RandomAccess],
            1,
            1,
        );
        let mut recorder = CaptureRecorder::new(&settings, CENTER_HZ, RATE_HZ);
        recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
        assert!(
            !recorder
                .trigger(&Trigger::new(TriggerReason::RandomAccess, 0))
                .unwrap()
        );
        assert!(!recorder.is_armed());
        recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
        recorder.finish().unwrap();
        std::fs::remove_file(&blocker).unwrap();
    }

    #[test]
    fn dispatch_capture_waits_for_ptt_instead_of_registration() {
        let dir = temp_dir("dispatch-access");
        let settings = config(&dir, vec![CaptureTrigger::DispatchAccess], 1, 1);
        let mut recorder = CaptureRecorder::new(&settings, CENTER_HZ, RATE_HZ);
        recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
        for reason in [
            TriggerReason::RandomAccess,
            TriggerReason::Assignment,
            TriggerReason::Always,
        ] {
            assert!(!recorder.trigger(&Trigger::new(reason, 0)).unwrap());
        }
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::DispatchAccess, 1))
                .unwrap()
        );
        recorder.push(&ramp(RATE_HZ as usize / 1000, 1)).unwrap();
        recorder.finish().unwrap();
        assert_eq!(recorder.summary().files_written, 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn speech_recording_waits_for_voice_and_stops_at_the_configured_file_quota() {
        let dir = temp_dir("speech-only");
        let mut settings = config(&dir, vec![CaptureTrigger::Speech], 1, 1);
        settings.max_files = CAPTURE_PAIR_FILES;
        let mut recorder = CaptureRecorder::new(&settings, CENTER_HZ, RATE_HZ);
        recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
        for reason in [TriggerReason::RandomAccess, TriggerReason::ChannelTransfer] {
            assert!(!recorder.trigger(&Trigger::new(reason, 0)).unwrap());
        }
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::Speech, 1))
                .unwrap()
        );
        recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
        recorder.finish().unwrap();
        assert_eq!(recorder.summary().files_written, 1);
        assert!(
            !recorder
                .trigger(&Trigger::new(TriggerReason::Speech, 2))
                .unwrap()
        );
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), CAPTURE_PAIR_FILES);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transfer_only_recording_preserves_quota_until_the_transfer() {
        let dir = temp_dir("transfer-only");
        let mut settings = config(&dir, vec![CaptureTrigger::ChannelTransfer], 0, 1);
        settings.max_files = CAPTURE_PAIR_FILES;
        let mut recorder = CaptureRecorder::new(&settings, CENTER_HZ, RATE_HZ);
        for reason in [
            TriggerReason::RandomAccess,
            TriggerReason::Assignment,
            TriggerReason::DecodeFailure,
        ] {
            assert!(!recorder.trigger(&Trigger::new(reason, 0)).unwrap());
        }
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::ChannelTransfer, 1))
                .unwrap()
        );
        recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
        recorder.finish().unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), CAPTURE_PAIR_FILES);
        assert!(
            config(&dir, vec![CaptureTrigger::Assignment], 0, 1)
                .triggers_on(CaptureTrigger::ChannelTransfer)
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn file_quota_counts_sidecars_and_preserves_completed_captures_across_restart() {
        let dir = temp_dir("file-quota");
        let mut config = config(&dir, vec![CaptureTrigger::AlwaysUplink], 0, 1);
        config.max_files = CAPTURE_PAIR_FILES;
        let trigger = Trigger::new(TriggerReason::Always, 0);
        {
            let mut recorder = CaptureRecorder::new(&config, CENTER_HZ, RATE_HZ);
            assert!(recorder.trigger(&trigger).unwrap());
            recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
            recorder.finish().unwrap();
        }
        let before = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                (path.clone(), std::fs::read(path).unwrap())
            })
            .collect::<Vec<_>>();
        assert_eq!(before.len(), CAPTURE_PAIR_FILES);
        let mut recorder = CaptureRecorder::new(&config, CENTER_HZ, RATE_HZ);
        assert!(!recorder.trigger(&trigger).unwrap());
        assert!(!recorder.is_recording());
        assert_eq!(recorder.summary().triggers_ignored, 1);
        for (path, content) in &before {
            assert_eq!(std::fs::read(path).unwrap(), *content);
        }
        for (path, _) in before {
            std::fs::remove_file(path).unwrap();
        }
        assert!(recorder.trigger(&trigger).unwrap());
        recorder.finish().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn transfer_preserves_active_capture_and_reserves_a_new_pair_within_quota() {
        for max_files in [CAPTURE_PAIR_FILES, CAPTURE_PAIR_FILES * 2] {
            let dir = temp_dir(&format!("transfer-quota-{max_files}"));
            let mut config = config(
                &dir,
                vec![CaptureTrigger::RandomAccess, CaptureTrigger::Assignment],
                0,
                10,
            );
            config.max_files = max_files;
            let mut recorder = CaptureRecorder::new(&config, CENTER_HZ, RATE_HZ);
            assert!(
                recorder
                    .trigger(&Trigger::new(TriggerReason::RandomAccess, 0))
                    .unwrap()
            );
            let samples = ramp(RATE_HZ as usize / 1000, 0);
            recorder.push(&samples).unwrap();
            let opened = recorder
                .trigger(&Trigger::new(TriggerReason::ChannelTransfer, 1))
                .unwrap();
            assert_eq!(opened, max_files == CAPTURE_PAIR_FILES * 2);
            if opened {
                recorder.push(&samples).unwrap();
            }
            recorder.finish().unwrap();
            let paths = std::fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect::<Vec<_>>();
            assert_eq!(paths.len(), max_files);
            for path in paths
                .iter()
                .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
            {
                let reader = hound::WavReader::open(path).unwrap();
                assert_eq!(reader.duration() as usize, samples.len());
                let sidecar: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(path.with_extension("json")).unwrap())
                        .unwrap();
                assert_eq!(sidecar["samples"], samples.len());
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn byte_quota_reserves_the_whole_capture_before_opening() {
        let dir = temp_dir("byte-quota");
        let mut config = config(&dir, vec![CaptureTrigger::AlwaysUplink], 0, 1);
        config.max_bytes = WAV_HEADER_RESERVE_BYTES + SIDECAR_RESERVE_BYTES;
        let mut recorder = CaptureRecorder::new(&config, CENTER_HZ, RATE_HZ);
        assert!(
            !recorder
                .trigger(&Trigger::new(TriggerReason::Always, 0))
                .unwrap()
        );
        recorder.push(&ramp(RATE_HZ as usize / 1000, 0)).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        assert!(!recorder.is_recording());
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dimrs-bts-capture-{name}"));
        std::fs::remove_dir_all(&dir).ok();
        dir
    }

    fn config(
        dir: &Path,
        triggers: Vec<CaptureTrigger>,
        pre_ms: u32,
        post_ms: u32,
    ) -> CaptureConfig {
        CaptureConfig {
            dir: dir.to_path_buf(),
            triggers,
            pre_ms,
            post_ms,
            format: CaptureFormat::WavF32,
            ..CaptureConfig::default()
        }
    }

    fn ramp(count: usize, first: usize) -> Vec<Complex32> {
        (0..count)
            .map(|i| Complex32::new((first + i) as f32 / 1e6, -((first + i) as f32) / 1e6))
            .collect()
    }

    fn read_back(path: &Path) -> Vec<Complex32> {
        let mut reader = hound::WavReader::open(path).expect("the capture opens");
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(reader.spec().sample_rate, RATE_HZ);
        let flat: Vec<f32> = reader.samples::<f32>().map(Result::unwrap).collect();
        flat.as_chunks::<2>()
            .0
            .iter()
            .map(|c| Complex32::new(c[0], c[1]))
            .collect()
    }

    fn only_capture(dir: &Path) -> (PathBuf, PathBuf) {
        let mut wav = None;
        for entry in std::fs::read_dir(dir).expect("the capture directory exists") {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "wav") {
                assert!(wav.is_none(), "more than one capture in {}", dir.display());
                wav = Some(path);
            }
        }
        let wav = wav.expect("one capture was written");
        (wav.clone(), wav.with_extension("json"))
    }

    #[test]
    fn a_sample_gap_closes_the_capture_and_clears_pre_trigger_history() {
        let dir = temp_dir("sample-gap");
        let mut recorder = CaptureRecorder::new(
            &config(&dir, vec![CaptureTrigger::RandomAccess], 5, 2),
            CENTER_HZ,
            RATE_HZ,
        );
        recorder.push(&ramp(100, 0)).unwrap();
        recorder
            .trigger(&Trigger::new(TriggerReason::RandomAccess, 4242))
            .unwrap();
        assert!(recorder.is_recording());
        recorder.discontinuity(500).unwrap();
        assert!(!recorder.is_recording());
        assert!(recorder.ring.is_empty());
        assert_eq!(recorder.samples_seen, 500);
        let (wav, _) = only_capture(&dir);
        assert_eq!(read_back(&wav).len(), 100);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_trigger_includes_the_pre_trigger_history_and_stops_after_the_post_window() {
        let dir = temp_dir("pre-trigger");
        // 5 ms of history (500 samples), 2 ms after the trigger (200 samples).
        let mut recorder = CaptureRecorder::new(
            &config(&dir, vec![CaptureTrigger::RandomAccess], 5, 2),
            CENTER_HZ,
            RATE_HZ,
        );
        let history = ramp(500, 0);
        recorder.push(&history).unwrap();
        assert!(!recorder.is_recording());
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::RandomAccess, 4242))
                .unwrap()
        );
        assert!(recorder.is_recording());
        recorder.push(&ramp(100, 500)).unwrap();
        recorder.push(&ramp(500, 600)).unwrap();
        assert!(!recorder.is_recording(), "the post window has 200 samples");
        recorder.finish().unwrap();

        let (wav, sidecar) = only_capture(&dir);
        let samples = read_back(&wav);
        // 500 of history plus the 200-sample post window.
        assert_eq!(samples.len(), 700);
        assert_eq!(samples[..500], history[..]);
        assert_eq!(samples[500], ramp(1, 500)[0]);
        assert_eq!(recorder.summary().files_written, 1);

        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&sidecar).unwrap()).unwrap();
        assert_eq!(json["center_frequency_hz"], 810_312_500u64);
        assert_eq!(json["sample_rate_hz"], 100_000);
        assert_eq!(json["slot_number"], 4242);
        assert_eq!(json["trigger"], "random_access");
        assert_eq!(json["sample_format"], "f32");
        assert_eq!(json["pre_trigger_samples"], 500);
        assert_eq!(json["first_sample_index"], 0);
        assert_eq!(json["samples"], 700);
        assert!(json.get("assignment").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_assignment_trigger_records_the_assignment_in_the_sidecar() {
        use dimrs_l2::channel::Channel;
        use dimrs_l3::SetupReason;
        use dimrs_l3::ccch::RequestReference;

        use crate::control::DedicatedChannel;

        let dir = temp_dir("assignment");
        let mut recorder = CaptureRecorder::new(
            &config(&dir, vec![CaptureTrigger::Assignment], 0, 1),
            CENTER_HZ,
            RATE_HZ,
        );
        let assignment = Assignment {
            random_reference: 0x12_3456,
            setup_reason: SetupReason::Registration,
            carrier: 345,
            channel_type: dimrs_l3::ie::ChannelType::Dcch,
            channel: DedicatedChannel {
                channel: Channel {
                    interleave: 12,
                    offset: 1,
                },
                channel_identifier: 0x61,
            },
            request_reference: RequestReference {
                sub_slot: 1,
                slot_number: 18,
            },
            assigned_at_slot: 7,
            expires_at_slot: 1340,
        };
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::Assignment, 24).with_assignment(&assignment))
                .unwrap()
        );
        recorder.push(&ramp(100, 0)).unwrap();
        recorder.finish().unwrap();

        let (_, sidecar) = only_capture(&dir);
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&sidecar).unwrap()).unwrap();
        assert_eq!(json["trigger"], "assignment");
        assert_eq!(json["assignment"]["random_reference"], 0x12_3456);
        assert_eq!(json["assignment"]["channel_identifier"], 0x61);
        assert_eq!(json["assignment"]["interleave"], 12);
        assert_eq!(json["assignment"]["offset"], 1);
        assert_eq!(json["assignment"]["carrier"], 345);
        assert_eq!(json["assignment"]["request_reference_sub_slot"], 1);
        assert_eq!(json["assignment"]["request_reference_slot_number"], 18);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_unconfigured_trigger_writes_nothing() {
        let dir = temp_dir("unconfigured");
        let mut recorder = CaptureRecorder::new(
            &config(&dir, vec![CaptureTrigger::Assignment], 1, 1),
            CENTER_HZ,
            RATE_HZ,
        );
        assert!(
            !recorder
                .trigger(&Trigger::new(TriggerReason::RandomAccess, 1))
                .unwrap()
        );
        recorder.push(&ramp(100, 0)).unwrap();
        recorder.finish().unwrap();
        assert_eq!(recorder.summary().files_written, 0);
        assert_eq!(recorder.summary().triggers_ignored, 1);
        assert!(!dir.exists(), "nothing should have been created");
    }

    #[test]
    fn a_second_trigger_during_a_capture_does_not_open_a_second_file() {
        let dir = temp_dir("overlap");
        let mut recorder = CaptureRecorder::new(
            &config(&dir, vec![CaptureTrigger::RandomAccess], 0, 10),
            CENTER_HZ,
            RATE_HZ,
        );
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::RandomAccess, 1))
                .unwrap()
        );
        assert!(
            !recorder
                .trigger(&Trigger::new(TriggerReason::RandomAccess, 2))
                .unwrap()
        );
        recorder.push(&ramp(1000, 0)).unwrap();
        recorder.finish().unwrap();
        only_capture(&dir);
        assert_eq!(recorder.summary().files_written, 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_disarmed_recorder_keeps_no_ring_buffer() {
        let dir = temp_dir("disarmed");
        let mut recorder =
            CaptureRecorder::new(&config(&dir, Vec::new(), 50, 500), CENTER_HZ, RATE_HZ);
        assert!(!recorder.is_armed());
        recorder.push(&ramp(10_000, 0)).unwrap();
        assert!(!recorder.is_recording());
        assert_eq!(recorder.summary(), CaptureSummary::default());
        assert!(!dir.exists());
    }

    #[test]
    fn sixteen_bit_captures_quantize_and_clamp() {
        let dir = temp_dir("i16");
        let mut recorder = CaptureRecorder::new(
            &CaptureConfig {
                format: CaptureFormat::WavI16,
                ..config(&dir, vec![CaptureTrigger::AlwaysUplink], 0, 1)
            },
            CENTER_HZ,
            RATE_HZ,
        );
        assert!(recorder.records_continuously());
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::Always, 0))
                .unwrap()
        );
        recorder
            .push(&[Complex32::new(0.5, -0.5), Complex32::new(2.0, -2.0)])
            .unwrap();
        recorder.finish().unwrap();
        let (wav, _) = only_capture(&dir);
        let mut reader = hound::WavReader::open(&wav).unwrap();
        assert_eq!(reader.spec().bits_per_sample, 16);
        let samples: Vec<i16> = reader.samples::<i16>().map(Result::unwrap).collect();
        assert_eq!(samples, [16383, -16383, 32767, -32767]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn failed_decode_capture_keeps_raw_samples_and_calibrated_slot_timing() {
        let dir = temp_dir("decode-failure");
        let mut recorder = CaptureRecorder::new(
            &config(&dir, vec![CaptureTrigger::DecodeFailure], 5, 2),
            CENTER_HZ,
            RATE_HZ,
        );
        recorder.timing(CaptureTiming {
            timing_offset_samples: -200,
            sub_slot_phase_slots: 1.3783,
            phase_tolerance_slots: 0.04,
            slot_zero: 123,
        });
        let samples = ramp(700, 0);
        recorder.push(&samples[..500]).unwrap();
        assert!(
            recorder
                .trigger(&Trigger::new(TriggerReason::DecodeFailure, 4242))
                .unwrap()
        );
        recorder.push(&samples[500..]).unwrap();
        recorder.finish().unwrap();
        let (wav, sidecar) = only_capture(&dir);
        assert_eq!(read_back(&wav), samples);
        let metadata: serde_json::Value =
            serde_json::from_slice(&std::fs::read(sidecar).unwrap()).unwrap();
        assert_eq!(metadata["trigger"], "decode_failure");
        assert_eq!(metadata["timing"]["timing_offset_samples"], -200);
        assert_eq!(metadata["timing"]["sub_slot_phase_slots"], 1.3783);
        assert_eq!(metadata["timing"]["phase_tolerance_slots"], 0.04);
        assert_eq!(metadata["timing"]["slot_zero"], 123);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
