//! Batch front end: prep, channelizer, timing, symbol sampling, slot sync and slot tensor.

use num_complex::Complex32;

use crate::PhyError;
use crate::air::{Slot, Streams};
use crate::prep::{Prep, PrepConfig, PrepInfo};
use crate::sampler::{Symbols, sample_symbols};
use crate::slot_sync::{SlotAlignment, find_slot_start, slot_tensor};
use crate::subcarrier_bank::{SubcarrierBankConfig, channelize};
use crate::timing::{TimingConfig, TimingEstimate, TimingTrack};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spectrum {
    #[default]
    Normal,
    /// I and Q swapped by the recording chain. The prepped baseband is conjugated before the
    /// channelizer.
    Inverted,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrontEndConfig {
    pub prep: PrepConfig,
    pub spectrum: Spectrum,
    pub channelizer: SubcarrierBankConfig,
    pub timing: TimingConfig,
    /// Fixed slot start instead of the lattice search.
    pub slot_start: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct FrontEndOutput {
    pub prep: PrepInfo,
    pub baseband: Vec<Complex32>,
    pub streams: Streams,
    pub timing: TimingEstimate,
    pub symbols: Symbols,
    /// Lattice search result, `None` when the start was fixed by the configuration.
    pub alignment: Option<SlotAlignment>,
    pub slot_start: usize,
    pub slots: Vec<Slot>,
}

#[derive(Clone, Debug, Default)]
pub struct FrontEnd {
    config: FrontEndConfig,
}

impl FrontEnd {
    pub fn new(config: FrontEndConfig) -> Self {
        Self { config }
    }

    pub fn run(&self, input: &[Complex32], input_rate_hz: u32) -> Result<FrontEndOutput, PhyError> {
        let mut prepared = Prep::new(self.config.prep).run(input, input_rate_hz)?;
        if self.config.spectrum == Spectrum::Inverted {
            for v in &mut prepared.baseband {
                *v = v.conj();
            }
        }
        self.run_baseband(prepared.baseband, prepared.info)
    }

    /// Run from an already prepped 100 kS/s baseband (`prep` is reported back unchanged). The
    /// spectrum orientation is not applied here.
    pub fn run_baseband(
        &self,
        baseband: Vec<Complex32>,
        prep: PrepInfo,
    ) -> Result<FrontEndOutput, PhyError> {
        let streams = channelize(&baseband, self.config.channelizer)?;
        let timing = TimingTrack::new(self.config.timing).estimate(&streams)?;
        let symbols = sample_symbols(&streams, &timing);
        let (alignment, slot_start) = match self.config.slot_start {
            Some(start) => (None, start),
            None => {
                let a = find_slot_start(&symbols.streams)?;
                let start = a.start;
                (Some(a), start)
            }
        };
        let mut slots = Vec::new();
        slot_tensor(&symbols.streams, slot_start, &mut slots);
        Ok(FrontEndOutput {
            prep,
            baseband,
            streams,
            timing,
            symbols,
            alignment,
            slot_start,
            slots,
        })
    }
}
