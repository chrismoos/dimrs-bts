use std::io::{BufRead, Write};
use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use dimrs_coding::Bits;
use dimrs_coding::speech::{FRAME_BITS, PrioritizedSpeechFrame};
use dimrs_vocoder::dispatch::{FRAME_BYTES, Parameters};
use dimrs_vocoder::{Rate, SAMPLE_RATE, SpeechFrame, Transcoder};

#[derive(Parser)]
#[command(about = "Converts PCM to and from iDEN speech frames at either rate")]
struct Arguments {
    #[arg(long, value_enum, default_value_t = SpeechRate::Interconnect, global = true)]
    rate: SpeechRate,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum SpeechRate {
    Interconnect,
    Dispatch,
}

impl From<SpeechRate> for Rate {
    fn from(rate: SpeechRate) -> Self {
        match rate {
            SpeechRate::Interconnect => Self::Interconnect,
            SpeechRate::Dispatch => Self::Dispatch,
        }
    }
}

#[derive(Subcommand)]
enum Command {
    Encode { input: PathBuf, output: PathBuf },
    Decode { input: PathBuf, output: PathBuf },
}

type Failure = Box<dyn std::error::Error>;

fn read_wav(path: PathBuf) -> Result<Vec<f32>, Failure> {
    let mut source = hound::WavReader::open(path)?;
    let spec = source.spec();
    if spec.channels != 1
        || spec.sample_rate != SAMPLE_RATE
        || spec.bits_per_sample != 16
        || spec.sample_format != hound::SampleFormat::Int
    {
        return Err("input must be mono 16-bit PCM at 8000 Hz".into());
    }
    Ok(source
        .samples::<i16>()
        .map(|sample| sample.map(|value| f32::from(value) / 32768.0))
        .collect::<Result<_, _>>()?)
}

fn write_frame(destination: &mut impl Write, frame: &SpeechFrame) -> Result<(), Failure> {
    match frame {
        SpeechFrame::Interconnect(frame) => {
            for bit in frame.bits().as_slice() {
                write!(destination, "{bit}")?;
            }
            writeln!(destination)?;
        }
        SpeechFrame::Dispatch(parameters) => destination.write_all(&parameters.to_frame()?)?,
    }
    Ok(())
}

fn read_frames(path: PathBuf, rate: Rate) -> Result<Vec<SpeechFrame>, Failure> {
    match rate {
        Rate::Interconnect => std::io::BufReader::new(std::fs::File::open(path)?)
            .lines()
            .map(|line| {
                let bits: Bits<FRAME_BITS> = line?.trim().parse()?;
                Ok(SpeechFrame::Interconnect(
                    PrioritizedSpeechFrame::from_prioritized_bits(bits),
                ))
            })
            .collect(),
        Rate::Dispatch => {
            let blob = std::fs::read(path)?;
            if blob.len() % FRAME_BYTES != 0 {
                return Err("dispatch frames must be a whole number of 16-byte frames".into());
            }
            Ok(blob
                .as_chunks::<FRAME_BYTES>()
                .0
                .iter()
                .map(|frame| SpeechFrame::Dispatch(Parameters::from_frame(frame)))
                .collect())
        }
    }
}

fn main() -> Result<(), Failure> {
    let arguments = Arguments::parse();
    let rate: Rate = arguments.rate.into();
    let mut transcoder = Transcoder::new(rate);
    match arguments.command {
        Command::Encode { input, output } => {
            let pcm = read_wav(input)?;
            let mut destination = std::io::BufWriter::new(std::fs::File::create(output)?);
            let mut frames = 0;
            for chunk in pcm.chunks(rate.frame_samples()) {
                let mut padded = vec![0.0; rate.frame_samples()];
                padded[..chunk.len()].copy_from_slice(chunk);
                write_frame(&mut destination, &transcoder.encode(&padded)?)?;
                frames += 1;
            }
            eprintln!(
                "encoded {frames} frames at {} bit/s",
                rate.bits_per_second()
            );
        }
        Command::Decode { input, output } => {
            let frames = read_frames(input, rate)?;
            let mut destination = hound::WavWriter::create(
                output,
                hound::WavSpec {
                    channels: 1,
                    sample_rate: SAMPLE_RATE,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )?;
            for frame in &frames {
                for sample in transcoder.decode(frame)? {
                    destination.write_sample((sample * f32::from(i16::MAX)) as i16)?;
                }
            }
            destination.finalize()?;
            eprintln!(
                "decoded {} frames at {} bit/s",
                frames.len(),
                rate.bits_per_second()
            );
        }
    }
    Ok(())
}
