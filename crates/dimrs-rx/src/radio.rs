//! File-backed receive radio: streams a stereo I/Q WAV one block at a time through the `sdr-hal`
//! [`Radio`] traits, so the receiver runs against a recorded capture without loading the whole
//! file into memory.
//!
//! Column 0 is I and column 1 is Q (STD-32 has no bearing on the container). PCM `s16` and `s32`,
//! IEEE `float32` (format 3) and `WAVE_FORMAT_EXTENSIBLE` wrappers are read, integer samples
//! scaled to +-1.0, and unknown RIFF chunks such as an SDR `auxi` block skipped. The front end
//! removes the mean and normalizes RMS, so the fixed integer scale does not change a decode.
//!
//! This is receive only: the TX half from [`Radio::split`] errors on transmit.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use num_complex::Complex32;

use sdr_hal::error::Error;
use sdr_hal::{Radio, RadioRx, RadioTx, RxReadResult};

const FORMAT_PCM: u16 = 1;
const FORMAT_IEEE_FLOAT: u16 = 3;
const FORMAT_EXTENSIBLE: u16 = 0xFFFE;
/// Offset of the sub-format GUID's leading format tag inside an extensible `fmt ` chunk.
const EXTENSIBLE_SUBFORMAT_OFFSET: usize = 24;

const I16_FULL_SCALE: f32 = 32_768.0;
const I32_FULL_SCALE: f32 = 2_147_483_648.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SampleFormat {
    I16,
    I32,
    F32,
}

impl SampleFormat {
    fn bytes(self) -> usize {
        match self {
            Self::I16 => 2,
            Self::I32 | Self::F32 => 4,
        }
    }

    fn decode(self, b: &[u8]) -> f32 {
        match self {
            Self::I16 => i16::from_le_bytes([b[0], b[1]]) as f32 / I16_FULL_SCALE,
            Self::I32 => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / I32_FULL_SCALE,
            Self::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Layout {
    format: SampleFormat,
    sample_rate_hz: u32,
    data_offset: u64,
    data_len: u64,
}

impl Layout {
    fn frame_bytes(&self) -> usize {
        2 * self.format.bytes()
    }
}

/// `rate_override` supplies the sample rate when the header's rate field is zero.
fn read_layout(path: &Path, rate_override: Option<u32>) -> Result<Layout, Error> {
    let fail = |reason: String| -> Error { format!("{}: {reason}", path.display()).into() };
    let mut f = BufReader::new(File::open(path).map_err(|e| fail(e.to_string()))?);
    let mut riff = [0u8; 12];
    f.read_exact(&mut riff).map_err(|e| fail(e.to_string()))?;
    if &riff[..4] != b"RIFF" || &riff[8..] != b"WAVE" {
        return Err(fail("not a RIFF/WAVE file".into()));
    }
    let mut format: Option<SampleFormat> = None;
    let mut sample_rate_hz = 0u32;
    let mut pos = 12u64;
    loop {
        let mut hdr = [0u8; 8];
        f.read_exact(&mut hdr)
            .map_err(|_| fail("no data chunk".into()))?;
        let size = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64;
        pos += 8;
        match &hdr[..4] {
            b"fmt " => {
                let mut b = vec![0u8; size as usize];
                f.read_exact(&mut b).map_err(|e| fail(e.to_string()))?;
                if b.len() < 16 {
                    return Err(fail("short fmt chunk".into()));
                }
                let mut tag = u16::from_le_bytes([b[0], b[1]]);
                let channels = u16::from_le_bytes([b[2], b[3]]);
                sample_rate_hz = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
                let bits = u16::from_le_bytes([b[14], b[15]]);
                if tag == FORMAT_EXTENSIBLE && b.len() >= EXTENSIBLE_SUBFORMAT_OFFSET + 2 {
                    tag = u16::from_le_bytes([
                        b[EXTENSIBLE_SUBFORMAT_OFFSET],
                        b[EXTENSIBLE_SUBFORMAT_OFFSET + 1],
                    ]);
                }
                if channels != 2 {
                    return Err(fail(format!("{channels} channels, expected stereo I/Q")));
                }
                format = Some(match (tag, bits) {
                    (FORMAT_PCM, 16) => SampleFormat::I16,
                    (FORMAT_PCM, 32) => SampleFormat::I32,
                    (FORMAT_IEEE_FLOAT, 32) => SampleFormat::F32,
                    _ => return Err(fail(format!("unsupported format tag {tag} bits {bits}"))),
                });
                let padded = size + (size & 1);
                f.seek(SeekFrom::Current((padded - size) as i64))
                    .map_err(|e| fail(e.to_string()))?;
                pos += padded;
            }
            b"data" => {
                let format = format.ok_or_else(|| fail("data before fmt".into()))?;
                let sample_rate_hz = match (sample_rate_hz, rate_override) {
                    (0, Some(rate)) => rate,
                    (0, None) => {
                        return Err(fail("no sample rate in header and no override".into()));
                    }
                    (rate, _) => rate,
                };
                return Ok(Layout {
                    format,
                    sample_rate_hz,
                    data_offset: pos,
                    data_len: size,
                });
            }
            _ => {
                let padded = size + (size & 1);
                f.seek(SeekFrom::Current(padded as i64))
                    .map_err(|e| fail(e.to_string()))?;
                pos += padded;
            }
        }
    }
}

/// [`Radio::split`] yields an [`IqFileRadioRx`] that streams the file and an [`IqFileRadioTx`]
/// that refuses to transmit.
#[derive(Clone, Debug)]
pub struct IqFileRadio {
    path: PathBuf,
    layout: Layout,
}

impl IqFileRadio {
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, Error> {
        Self::from_path_with_rate(path, None)
    }

    /// `rate_override` supplies the sample rate when the header's rate field is zero.
    pub fn from_path_with_rate(
        path: impl AsRef<Path>,
        rate_override: Option<u32>,
    ) -> Result<Self, Error> {
        let path = path.as_ref().to_path_buf();
        let layout = read_layout(&path, rate_override)?;
        Ok(Self { path, layout })
    }

    pub fn sample_rate_hz(&self) -> u32 {
        self.layout.sample_rate_hz
    }
}

impl Radio for IqFileRadio {
    fn tx_sample_rate_hz(&self) -> f64 {
        0.0
    }

    fn rx_sample_rate_hz(&self) -> Option<f64> {
        Some(f64::from(self.layout.sample_rate_hz))
    }

    fn tick_rate(&self) -> u64 {
        u64::from(self.layout.sample_rate_hz)
    }

    fn set_tx_frequency(&mut self, _center_frequency: usize) -> Result<(), Error> {
        Err("transmit not supported by a file radio".into())
    }

    fn set_tx_sample_rate(&mut self, _sample_rate: f64) -> Result<f64, Error> {
        Err("transmit not supported by a file radio".into())
    }

    fn set_tx_bandwidth(&mut self, _bandwidth: usize) -> Result<(), Error> {
        Err("transmit not supported by a file radio".into())
    }

    fn split(self: Box<Self>) -> Result<(Box<dyn RadioTx>, Option<Box<dyn RadioRx>>), Error> {
        let mut file = File::open(&self.path)
            .map_err(|e| -> Error { format!("{}: {e}", self.path.display()).into() })?;
        file.seek(SeekFrom::Start(self.layout.data_offset))
            .map_err(|e| -> Error { format!("{}: {e}", self.path.display()).into() })?;
        let rx = IqFileRadioRx {
            reader: BufReader::new(file),
            layout: self.layout,
            bytes_remaining: self.layout.data_len,
            next_tick: 0,
        };
        let tx = IqFileRadioTx {
            tick_rate: u64::from(self.layout.sample_rate_hz),
        };
        Ok((Box::new(tx), Some(Box::new(rx))))
    }
}

pub struct IqFileRadioRx {
    reader: BufReader<File>,
    layout: Layout,
    bytes_remaining: u64,
    next_tick: u64,
}

impl RadioRx for IqFileRadioRx {
    fn rx_sample_rate_hz(&self) -> f64 {
        f64::from(self.layout.sample_rate_hz)
    }

    fn tick_rate(&self) -> u64 {
        u64::from(self.layout.sample_rate_hz)
    }

    fn get_hardware_time(&self) -> Result<u64, Error> {
        Ok(self.next_tick)
    }

    fn rx_read(&mut self, buf: &mut [Complex32], _timeout_us: i64) -> Result<RxReadResult, Error> {
        let frame = self.layout.frame_bytes();
        let frames = buf
            .len()
            .min((self.bytes_remaining / frame as u64) as usize);
        let first_tick = self.next_tick;
        if frames == 0 {
            return Ok(RxReadResult {
                samples_read: 0,
                time_ticks: first_tick,
                overflow: false,
            });
        }
        let mut raw = vec![0u8; frames * frame];
        self.reader
            .read_exact(&mut raw)
            .map_err(|e| -> Error { e.to_string().into() })?;
        let half = frame / 2;
        let format = self.layout.format;
        for (dst, c) in buf.iter_mut().zip(raw.chunks_exact(frame)) {
            *dst = Complex32::new(format.decode(&c[..half]), format.decode(&c[half..]));
        }
        self.bytes_remaining -= raw.len() as u64;
        self.next_tick += frames as u64;
        Ok(RxReadResult {
            samples_read: frames,
            time_ticks: first_tick,
            overflow: false,
        })
    }

    fn rx_activate(&mut self, _time_ticks: Option<u64>) -> Result<(), Error> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), Error> {
        Ok(())
    }
}

pub struct IqFileRadioTx {
    tick_rate: u64,
}

impl RadioTx for IqFileRadioTx {
    fn tx_sample_rate_hz(&self) -> f64 {
        0.0
    }

    fn tick_rate(&self) -> u64 {
        self.tick_rate
    }

    fn get_hardware_time(&self) -> Result<u64, Error> {
        Ok(0)
    }

    fn transmit(&mut self, _samples: &[Complex32]) -> Result<(), Error> {
        Err("transmit not supported by a file radio".into())
    }

    fn enable_transmit(&mut self, _enable: bool) -> Result<(), Error> {
        Err("transmit not supported by a file radio".into())
    }
}
