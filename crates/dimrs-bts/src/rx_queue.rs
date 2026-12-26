//! Decoder backpressure must not stop radio reads. Queue losses mark the next admitted batch as discontinuous.

use crate::operations::Counters;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, TrySendError, bounded};
use log::{info, warn};
use num_complex::Complex32;
use sdr_hal::error::{Error, ErrorKind};
use sdr_hal::{RadioRx, ReadTimeout, RxReadResult};

use crate::BtsError;

pub(crate) const READ_BLOCK_SAMPLES: usize = 15_000;
const BUFFERED_MS: usize = 1500;
const MIN_BUFFERED_WINDOWS: usize = 2;
const MAX_TIMESTAMP_ERROR_SAMPLES: f64 = 1.5;
const READ_TIMEOUT: ReadTimeout = ReadTimeout::For(Duration::from_millis(100));
const RESTART_LIMIT: Duration = Duration::from_secs(5);
const RESTART_INTERVAL: Duration = Duration::from_millis(20);

struct Block {
    samples: Vec<Complex32>,
    count: usize,
    time_ticks: u64,
    overflow: bool,
}

pub(crate) struct RxQueue {
    blocks: Receiver<Block>,
    recycled: Sender<Vec<Complex32>>,
    pending: Option<(Block, usize)>,
    sample_rate_hz: f64,
    tick_rate: u64,
    ended: bool,
    metrics: Option<Arc<Counters>>,
}

pub(crate) struct RxWriter {
    batch_samples: usize,
    blocks: Sender<Block>,
    recycled: Receiver<Vec<Complex32>>,
    recycle: Sender<Vec<Complex32>>,
    hardware_timestamps: bool,
    metrics: Option<Arc<Counters>>,
}

impl RxQueue {
    pub(crate) fn new(rx: &dyn RadioRx, window_samples: usize) -> (Self, RxWriter) {
        let batch_samples = window_samples.clamp(1, READ_BLOCK_SAMPLES);
        let buffered_samples = (rx.rx_sample_rate_hz() * BUFFERED_MS as f64 / 1000.0) as usize;
        let capacity = buffered_samples
            .max(window_samples * MIN_BUFFERED_WINDOWS)
            .div_ceil(batch_samples);
        let (send, blocks) = bounded(capacity);
        let (recycled, buffers) = bounded(capacity + 1);
        for _ in 0..=capacity {
            recycled
                .try_send(vec![Complex32::default(); batch_samples])
                .expect("the buffer pool has capacity for every preallocated buffer");
        }
        (
            Self {
                blocks,
                recycled: recycled.clone(),
                pending: None,
                sample_rate_hz: rx.rx_sample_rate_hz(),
                tick_rate: rx.tick_rate(),
                ended: false,
                metrics: None,
            },
            RxWriter {
                batch_samples,
                blocks: send,
                recycled: buffers,
                recycle: recycled,
                hardware_timestamps: false,
                metrics: None,
            },
        )
    }

    pub(crate) fn observe(&mut self, metrics: Arc<Counters>) {
        self.metrics = Some(metrics);
    }

    pub(crate) fn ended(&self) -> bool {
        self.ended
    }
}

impl RadioRx for RxQueue {
    fn rx_sample_rate_hz(&self) -> f64 {
        self.sample_rate_hz
    }
    fn tick_rate(&self) -> u64 {
        self.tick_rate
    }
    fn get_hardware_time(&self) -> Result<u64, Error> {
        Err(Error::unsupported(
            "reading the live clock from the RX sample queue",
        ))
    }
    fn rx_activate(&mut self, time_ticks: Option<u64>) -> Result<(), Error> {
        if time_ticks.is_some() {
            return Err(Error::unsupported("scheduled RX queue activation"));
        }
        Ok(())
    }
    fn stop(&mut self) -> Result<(), Error> {
        Ok(())
    }
    fn rx_read(&mut self, out: &mut [Complex32], timeout_us: i64) -> Result<RxReadResult, Error> {
        if out.is_empty() {
            return Ok(RxReadResult {
                samples_read: 0,
                time_ticks: 0,
                overflow: false,
            });
        }
        let (block, consumed) = match self.pending.take() {
            Some(block) => block,
            None => {
                let received = if timeout_us < 0 {
                    self.blocks
                        .recv()
                        .map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    self.blocks
                        .recv_timeout(Duration::from_micros(timeout_us as u64))
                };
                match received {
                    Ok(block) => {
                        if let Some(metrics) = &self.metrics {
                            metrics
                                .rx_queue_samples
                                .fetch_sub(block.count as u64, Ordering::Relaxed);
                        }
                        (block, 0)
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        return Ok(RxReadResult {
                            samples_read: 0,
                            time_ticks: 0,
                            overflow: false,
                        });
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        self.ended = true;
                        return Ok(RxReadResult {
                            samples_read: 0,
                            time_ticks: 0,
                            overflow: false,
                        });
                    }
                }
            }
        };
        let count = out.len().min(block.count - consumed);
        out[..count].copy_from_slice(&block.samples[consumed..consumed + count]);
        let delta_ticks =
            (consumed as f64 * self.tick_rate as f64 / self.sample_rate_hz).round() as u64;
        let result = RxReadResult {
            samples_read: count,
            time_ticks: block.time_ticks.saturating_add(delta_ticks),
            overflow: consumed == 0 && block.overflow,
        };
        if consumed + count < block.count {
            self.pending = Some((block, consumed + count));
        } else {
            if let Err(TrySendError::Full(_)) = self.recycled.try_send(block.samples) {
                return Err(Error::new(
                    ErrorKind::Backend,
                    "RX buffer pool exceeded its capacity",
                ));
            }
        }
        Ok(result)
    }
}

impl RxWriter {
    pub(crate) fn observe(&mut self, metrics: Arc<Counters>) {
        self.metrics = Some(metrics);
    }
    /// Without a hardware clock, timestamps follow host time and jump between contiguous reads.
    pub(crate) fn use_hardware_timestamps(&mut self) {
        self.hardware_timestamps = true;
    }
    fn dropped(&self, count: usize) {
        if let Some(metrics) = &self.metrics {
            metrics.rx_drops.fetch_add(count as u64, Ordering::Relaxed);
        }
    }

    fn submit(
        &self,
        scratch: &[Complex32],
        count: usize,
        time_ticks: u64,
        gap: &mut bool,
        dropped_samples: &mut u64,
    ) -> Result<bool, BtsError> {
        let Ok(mut samples) = self.recycled.try_recv() else {
            if *dropped_samples == 0 {
                warn!("RX decoder queue is full, dropping samples while the reader keeps draining");
            }
            *gap = true;
            *dropped_samples += count as u64;
            self.dropped(count);
            return Ok(true);
        };
        samples[..count].copy_from_slice(&scratch[..count]);
        let block = Block {
            samples,
            count,
            time_ticks,
            overflow: *gap,
        };
        if let Some(metrics) = &self.metrics {
            metrics
                .rx_queue_samples
                .fetch_add(count as u64, Ordering::Relaxed);
        }
        match self.blocks.try_send(block) {
            Ok(()) => {
                if let Some(metrics) = &self.metrics {
                    metrics.rx_high_water_samples.fetch_max(
                        metrics.rx_queue_samples.load(Ordering::Relaxed),
                        Ordering::Relaxed,
                    );
                }
                if *dropped_samples != 0 {
                    warn!("RX decoder queue recovered after dropping {dropped_samples} samples");
                    *dropped_samples = 0;
                }
                *gap = false;
            }
            Err(TrySendError::Full(block)) => {
                if *dropped_samples == 0 {
                    warn!(
                        "RX decoder queue is full, dropping samples while the reader keeps draining"
                    );
                }
                *gap = true;
                *dropped_samples += block.count as u64;
                self.dropped(block.count);
                if let Some(metrics) = &self.metrics {
                    metrics
                        .rx_queue_samples
                        .fetch_sub(block.count as u64, Ordering::Relaxed);
                }
                self.recycle
                    .try_send(block.samples)
                    .map_err(|error| BtsError::radio(error.to_string().into()))?;
            }
            Err(TrySendError::Disconnected(_)) => {
                if let Some(metrics) = &self.metrics {
                    metrics
                        .rx_queue_samples
                        .fetch_sub(count as u64, Ordering::Relaxed);
                }
                return Ok(false);
            }
        }
        Ok(true)
    }
}

pub(crate) fn drain(
    mut rx: Box<dyn RadioRx>,
    writer: RxWriter,
    shutdown: &AtomicBool,
) -> Result<(), BtsError> {
    let batch_samples = writer.batch_samples;
    let ticks_per_sample = rx.tick_rate() as f64 / rx.rx_sample_rate_hz();
    let mut scratch = vec![Complex32::default(); batch_samples];
    let activated = rx.rx_activate(None).map_err(BtsError::radio);
    let result = activated.and_then(|()| {
        info!(
            "radio reader started: batch_samples={batch_samples} queue_blocks={}",
            writer.blocks.capacity().unwrap_or_default()
        );
        let mut dropped_samples = 0u64;
        let mut gap = false;
        let mut filled = 0;
        let mut first_tick = 0;
        let mut end_tick = 0;
        let mut failing_since: Option<Instant> = None;
        while !shutdown.load(Ordering::Relaxed) {
            let read = match rx.read(&mut scratch[filled..], READ_TIMEOUT) {
                Ok(read) => read,
                Err(error) if error.kind() == ErrorKind::Timeout => RxReadResult {
                    samples_read: 0,
                    time_ticks: 0,
                    overflow: false,
                },
                Err(_) if shutdown.load(Ordering::Relaxed) => break,
                Err(error) => {
                    let since = *failing_since.get_or_insert_with(Instant::now);
                    if !writer.hardware_timestamps
                        || error.kind() != ErrorKind::Backend
                        || since.elapsed() >= RESTART_LIMIT
                    {
                        return Err(BtsError::radio(error));
                    }
                    warn!("radio read failed, restarting the receive stream: {error}");
                    if let Err(error) = rx.stop().and_then(|()| rx.rx_activate(None)) {
                        warn!("the receive stream did not restart: {error}");
                    }
                    std::thread::sleep(RESTART_INTERVAL);
                    RxReadResult {
                        samples_read: 0,
                        time_ticks: 0,
                        overflow: true,
                    }
                }
            };
            if read.samples_read > 0 {
                if let Some(since) = failing_since.take() {
                    if read.time_ticks < end_tick {
                        return Err(BtsError::radio(Error::new(
                            ErrorKind::Backend,
                            "radio timestamps moved backwards after the receive stream restarted",
                        )));
                    }
                    info!(
                        "receive stream restarted after {} ms",
                        since.elapsed().as_millis()
                    );
                }
                end_tick = read.time_ticks + (read.samples_read as f64 * ticks_per_sample) as u64;
            }
            if read.samples_read > 0
                && let Some(metrics) = &writer.metrics
            {
                metrics.last_rx_unix_ms.store(
                    crate::operations::unix_ms().max(0) as u64,
                    Ordering::Relaxed,
                );
            }
            if read.overflow
                && let Some(metrics) = &writer.metrics
            {
                metrics.rx_overflows.fetch_add(1, Ordering::Relaxed);
            }
            // Only the first timestamp of a batch is kept, so a batch must be contiguous.
            let resumed = writer.hardware_timestamps && read.samples_read > 0 && filled > 0 && {
                let expected = first_tick as f64 + filled as f64 * ticks_per_sample;
                read.time_ticks as f64 - expected > MAX_TIMESTAMP_ERROR_SAMPLES * ticks_per_sample
            };
            if (read.overflow || resumed) && filled > 0 {
                if !writer.submit(&scratch, filled, first_tick, &mut gap, &mut dropped_samples)? {
                    filled = 0;
                    break;
                }
                scratch.copy_within(filled..filled + read.samples_read, 0);
                filled = 0;
            }
            gap |= read.overflow || resumed;
            if filled == 0 && read.samples_read > 0 {
                first_tick = read.time_ticks;
            }
            filled += read.samples_read;
            if filled == 0 || (filled < batch_samples && read.samples_read > 0) {
                continue;
            }
            if !writer.submit(&scratch, filled, first_tick, &mut gap, &mut dropped_samples)? {
                filled = 0;
                break;
            }
            filled = 0;
        }
        if filled > 0 {
            writer.submit(&scratch, filled, first_tick, &mut gap, &mut dropped_samples)?;
        }
        if dropped_samples != 0 {
            warn!("RX decoder queue dropped {dropped_samples} samples before shutdown");
        }
        Ok(())
    });
    let stopped = rx.stop().map_err(BtsError::radio);
    if result.is_err() || stopped.is_err() {
        shutdown.store(true, Ordering::Relaxed);
    }
    info!("radio reader stopped");
    result.and(stopped)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;
    use std::thread;

    use super::*;

    const RATE_HZ: f64 = 1_000_000.0;
    const TICK_RATE: u64 = 1_000_000;
    const INITIAL_BLOCKS: usize = 128;

    struct TestRadio {
        reads: Arc<AtomicUsize>,
        stopped: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
        ready: Sender<()>,
        resume: Receiver<()>,
        batch_samples: usize,
    }

    impl RadioRx for TestRadio {
        fn rx_sample_rate_hz(&self) -> f64 {
            RATE_HZ
        }
        fn tick_rate(&self) -> u64 {
            TICK_RATE
        }
        fn get_hardware_time(&self) -> Result<u64, Error> {
            Ok(0)
        }
        fn rx_activate(&mut self, _: Option<u64>) -> Result<(), Error> {
            Ok(())
        }
        fn stop(&mut self) -> Result<(), Error> {
            self.stopped.store(true, Ordering::Relaxed);
            Ok(())
        }
        fn rx_read(&mut self, out: &mut [Complex32], _: i64) -> Result<RxReadResult, Error> {
            let index = self.reads.load(Ordering::Relaxed);
            if index == INITIAL_BLOCKS {
                self.ready.send(()).unwrap();
                self.resume.recv().unwrap();
            }
            if index > INITIAL_BLOCKS {
                self.shutdown.store(true, Ordering::Relaxed);
                return Ok(RxReadResult {
                    samples_read: 0,
                    time_ticks: 0,
                    overflow: false,
                });
            }
            let count = out.len().min(self.batch_samples);
            out[..count].fill(Complex32::new(index as f32, 0.0));
            self.reads.store(index + 1, Ordering::Relaxed);
            Ok(RxReadResult {
                samples_read: count,
                time_ticks: (index * self.batch_samples) as u64,
                overflow: false,
            })
        }
    }

    fn radio() -> (TestRadio, Receiver<()>, Sender<()>) {
        let (ready, observe) = bounded(1);
        let (resume, proceed) = bounded(1);
        (
            TestRadio {
                reads: Arc::new(AtomicUsize::new(0)),
                stopped: Arc::new(AtomicBool::new(false)),
                shutdown: Arc::new(AtomicBool::new(false)),
                ready,
                resume: proceed,
                batch_samples: READ_BLOCK_SAMPLES,
            },
            observe,
            resume,
        )
    }

    #[test]
    fn a_stalled_decoder_does_not_stop_radio_reads_and_resumed_data_marks_the_gap() {
        let (radio, ready, resume) = radio();
        let reads = Arc::clone(&radio.reads);
        let stopped = Arc::clone(&radio.stopped);
        let shutdown = Arc::clone(&radio.shutdown);
        let (mut queue, writer) = RxQueue::new(&radio, READ_BLOCK_SAMPLES);
        let capacity = queue.blocks.capacity().unwrap();
        let reader = thread::spawn(move || drain(Box::new(radio), writer, &shutdown));
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(reads.load(Ordering::Relaxed), INITIAL_BLOCKS);
        assert_eq!(queue.blocks.len(), capacity);
        assert!(INITIAL_BLOCKS > capacity);
        let mut out = vec![Complex32::default(); READ_BLOCK_SAMPLES];
        for index in 0..capacity {
            let read = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
            assert_eq!(read.samples_read, READ_BLOCK_SAMPLES);
            assert_eq!(read.time_ticks, (index * READ_BLOCK_SAMPLES) as u64);
            assert!(!read.overflow);
        }
        resume.send(()).unwrap();
        reader.join().unwrap().unwrap();
        let read = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
        assert!(read.overflow);
        assert_eq!(
            read.time_ticks,
            (INITIAL_BLOCKS * READ_BLOCK_SAMPLES) as u64
        );
        assert_eq!(out[0].re, INITIAL_BLOCKS as f32);
        assert!(stopped.load(Ordering::Relaxed));
        assert_eq!(
            queue
                .read(&mut out, ReadTimeout::NonBlocking)
                .unwrap()
                .samples_read,
            0
        );
        assert!(queue.ended());
    }

    #[test]
    fn short_radio_reads_form_full_batches_and_shutdown_flushes_the_final_partial_batch() {
        const SHORT_READ_SAMPLES: usize = 1000;
        let (mut radio, ready, resume) = radio();
        radio.batch_samples = SHORT_READ_SAMPLES;
        let shutdown = Arc::clone(&radio.shutdown);
        let (mut queue, writer) = RxQueue::new(&radio, READ_BLOCK_SAMPLES);
        let reader = thread::spawn(move || drain(Box::new(radio), writer, &shutdown));
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        resume.send(()).unwrap();
        reader.join().unwrap().unwrap();
        let mut out = vec![Complex32::default(); READ_BLOCK_SAMPLES];
        let mut total = 0;
        let sent = (INITIAL_BLOCKS + 1) * SHORT_READ_SAMPLES;
        assert_ne!(sent % READ_BLOCK_SAMPLES, 0);
        while total < sent {
            let read = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
            assert_eq!(read.samples_read, READ_BLOCK_SAMPLES.min(sent - total));
            assert_eq!(read.time_ticks, total as u64);
            assert!(!read.overflow);
            total += read.samples_read;
        }
        assert_eq!(
            queue
                .read(&mut out, ReadTimeout::NonBlocking)
                .unwrap()
                .samples_read,
            0
        );
    }

    #[test]
    fn split_reads_advance_timestamps_and_report_the_gap_only_once() {
        let (radio, _, _) = radio();
        let (mut queue, writer) = RxQueue::new(&radio, READ_BLOCK_SAMPLES);
        let mut samples = writer.recycled.try_recv().unwrap();
        samples[..3].fill(Complex32::new(1.0, 2.0));
        writer
            .blocks
            .send(Block {
                samples,
                count: 3,
                time_ticks: 42,
                overflow: true,
            })
            .unwrap();
        let mut out = [Complex32::default(); 2];
        let first = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
        assert_eq!(first.samples_read, 2);
        assert_eq!(first.time_ticks, 42);
        assert!(first.overflow);
        let second = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
        assert_eq!(second.samples_read, 1);
        assert_eq!(second.time_ticks, 44);
        assert!(!second.overflow);
        assert_eq!(writer.recycled.len(), writer.blocks.capacity().unwrap() + 1);
        assert_eq!(
            queue
                .read(&mut out, ReadTimeout::NonBlocking)
                .unwrap()
                .samples_read,
            0
        );
        assert!(!queue.ended());
    }

    #[test]
    fn buffered_time_does_not_depend_on_the_window() {
        for window_ms in [15, 45, 90] {
            let radio = ScriptedRadio {
                reads: Default::default(),
                shutdown: Default::default(),
            };
            let window_samples = RATE_HZ as usize * window_ms / 1000;
            let (_queue, writer) = RxQueue::new(&radio, window_samples);
            let buffered = writer.blocks.capacity().unwrap() * writer.batch_samples;
            assert!(buffered >= radio.rx_sample_rate_hz() as usize * BUFFERED_MS / 1000);
            assert!(buffered >= window_samples * MIN_BUFFERED_WINDOWS);
        }
    }

    struct ScriptedRadio {
        reads: std::collections::VecDeque<(u64, usize, bool)>,
        shutdown: Arc<AtomicBool>,
    }

    struct FailingRadio {
        failures: usize,
        resume_tick: u64,
        reads: usize,
        active: bool,
        shutdown: Arc<AtomicBool>,
    }

    impl RadioRx for FailingRadio {
        fn rx_sample_rate_hz(&self) -> f64 {
            RATE_HZ
        }
        fn tick_rate(&self) -> u64 {
            TICK_RATE
        }
        fn get_hardware_time(&self) -> Result<u64, Error> {
            Ok(0)
        }
        fn rx_activate(&mut self, _: Option<u64>) -> Result<(), Error> {
            self.active = true;
            Ok(())
        }
        fn stop(&mut self) -> Result<(), Error> {
            self.active = false;
            Ok(())
        }
        fn rx_read(&mut self, _: &mut [Complex32], _: i64) -> Result<RxReadResult, Error> {
            assert!(self.active);
            self.reads += 1;
            let time_ticks = if self.reads == 1 {
                1000
            } else if self.reads <= 1 + self.failures {
                return Err(Error::new(ErrorKind::Backend, "stream failed"));
            } else {
                self.shutdown.store(true, Ordering::Relaxed);
                self.resume_tick
            };
            Ok(RxReadResult {
                samples_read: 500,
                time_ticks,
                overflow: false,
            })
        }
    }

    fn drain_failing_radio(
        resume_tick: u64,
        hardware_timestamps: bool,
    ) -> (RxQueue, Result<(), BtsError>) {
        let shutdown = Arc::new(AtomicBool::new(false));
        let radio = FailingRadio {
            failures: 3,
            resume_tick,
            reads: 0,
            active: false,
            shutdown: Arc::clone(&shutdown),
        };
        let (queue, mut writer) = RxQueue::new(&radio, READ_BLOCK_SAMPLES);
        if hardware_timestamps {
            writer.use_hardware_timestamps();
        }
        let result = drain(Box::new(radio), writer, &shutdown);
        (queue, result)
    }

    #[test]
    fn a_failed_read_restarts_the_stream_and_marks_the_gap() {
        let (mut queue, result) = drain_failing_radio(90_000, true);
        result.unwrap();
        let mut out = vec![Complex32::default(); READ_BLOCK_SAMPLES];
        let before = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
        assert_eq!((before.time_ticks, before.samples_read), (1000, 500));
        assert!(!before.overflow);
        let after = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
        assert_eq!((after.time_ticks, after.samples_read), (90_000, 500));
        assert!(after.overflow);
    }

    #[test]
    fn a_failed_read_ends_reception_when_the_radio_clock_cannot_place_the_gap() {
        assert!(drain_failing_radio(0, true).1.is_err());
        assert!(drain_failing_radio(90_000, false).1.is_err());
    }

    impl RadioRx for ScriptedRadio {
        fn rx_sample_rate_hz(&self) -> f64 {
            RATE_HZ
        }
        fn tick_rate(&self) -> u64 {
            TICK_RATE
        }
        fn get_hardware_time(&self) -> Result<u64, Error> {
            Ok(0)
        }
        fn rx_activate(&mut self, _: Option<u64>) -> Result<(), Error> {
            Ok(())
        }
        fn stop(&mut self) -> Result<(), Error> {
            Ok(())
        }
        fn rx_read(&mut self, out: &mut [Complex32], _: i64) -> Result<RxReadResult, Error> {
            let (time_ticks, samples_read, overflow) =
                self.reads.pop_front().unwrap_or_else(|| {
                    self.shutdown.store(true, Ordering::Relaxed);
                    (0, 0, false)
                });
            for (offset, sample) in out[..samples_read].iter_mut().enumerate() {
                *sample = Complex32::new((time_ticks + offset as u64) as f32, 0.0);
            }
            Ok(RxReadResult {
                samples_read,
                time_ticks,
                overflow,
            })
        }
    }

    #[test]
    fn a_gap_inside_a_batch_keeps_the_samples_on_both_sides_at_their_own_times() {
        for reads in [
            vec![(0, 1000, false), (0, 0, true), (5000, 1000, false)],
            vec![(0, 400, false), (400, 600, true), (5000, 1000, false)],
            vec![(0, 1000, false), (5000, 1000, false)],
        ] {
            let shutdown = Arc::new(AtomicBool::new(false));
            let radio = ScriptedRadio {
                reads: reads.into(),
                shutdown: Arc::clone(&shutdown),
            };
            let (mut queue, mut writer) = RxQueue::new(&radio, READ_BLOCK_SAMPLES);
            writer.use_hardware_timestamps();
            drain(Box::new(radio), writer, &shutdown).unwrap();
            let mut out = vec![Complex32::default(); READ_BLOCK_SAMPLES];
            let mut received = Vec::new();
            loop {
                let read = queue.read(&mut out, ReadTimeout::NonBlocking).unwrap();
                if read.samples_read == 0 {
                    break;
                }
                for (offset, sample) in out[..read.samples_read].iter().enumerate() {
                    assert_eq!(sample.re, (read.time_ticks + offset as u64) as f32);
                }
                received.push((read.time_ticks, read.samples_read));
            }
            let total: usize = received.iter().map(|(_, count)| count).sum();
            assert_eq!(total, 2000);
            assert_eq!(received.last(), Some(&(5000, 1000)));
        }
    }
}
