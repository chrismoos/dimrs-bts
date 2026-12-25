//! Batch, single-threaded receiver for one carrier of a recorded file: front end, known-reference
//! equalizer and slot decoder over the whole record.
//!
//! 1. Front end ([`FrontEnd`]) to the slot tensor.
//! 2. Equalizer ([`Equalizer`]) against the configured known symbols.
//! 3. With [`ReferenceAdaptation::DropDeviating`], known cells with a 1/nvar-weighted
//!    mean more than the threshold from their reference value are removed, and the record is
//!    equalized again. This drops the inner pilots at 49 and 57, which hold code copies in some
//!    slots.
//! 4. Slot decoder ([`decode_record`]): SDB on every slot, then by slot the PCCH, TCCH or DCCH
//!    blocks, and Layer 2 and the broadcast and common control part of Layer 3.

use num_complex::Complex32;

use dimrs_coding::ColorCode;
use dimrs_phy::{
    DeviatingCell, Equalizer, EqualizerConfig, FrontEnd, FrontEndConfig, KnownSymbols, PrepInfo,
    Slot, deviating_cells,
};

use crate::RxError;
use crate::slot_decoder::{DecodedRecord, SlotNumberingSource, decode_record};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ReferenceAdaptation {
    Fixed,
    /// Drops known cells with a mean that deviates by more than `max_deviation_deg`, then
    /// equalizes again.
    DropDeviating {
        max_deviation_deg: f64,
    },
}

/// Threshold in degrees for dropping a known cell.
pub const DEFAULT_MAX_REFERENCE_DEVIATION_DEG: f64 = 15.0;

impl Default for ReferenceAdaptation {
    fn default() -> Self {
        Self::DropDeviating {
            max_deviation_deg: DEFAULT_MAX_REFERENCE_DEVIATION_DEG,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BatchConfig {
    pub front_end: FrontEndConfig,
    pub reference: KnownSymbols,
    pub reference_adaptation: ReferenceAdaptation,
    pub equalizer: EqualizerConfig,
    /// Color code for SDB descrambling, estimated from the record when `None`.
    pub color_code: Option<ColorCode>,
    pub slot_numbering: SlotNumberingSource,
}

impl Default for BatchConfig {
    fn default() -> Self {
        Self {
            front_end: FrontEndConfig::default(),
            reference: KnownSymbols::std32(),
            reference_adaptation: ReferenceAdaptation::default(),
            equalizer: EqualizerConfig::default(),
            color_code: None,
            slot_numbering: SlotNumberingSource::FromBcch,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BatchOutput {
    pub prep: PrepInfo,
    pub slot_start: usize,
    pub dropped_reference_cells: Vec<DeviatingCell>,
    pub data_evm: f64,
    pub record: DecodedRecord,
}

#[derive(Clone, Debug, Default)]
pub struct BatchReceiver {
    config: BatchConfig,
}

struct Equalized {
    slots: Vec<dimrs_phy::EqSlot>,
    dropped: Vec<DeviatingCell>,
    data_evm: f64,
}

impl BatchReceiver {
    pub fn new(config: BatchConfig) -> Self {
        Self { config }
    }

    pub fn run(&self, input: &[Complex32], input_rate_hz: u32) -> Result<BatchOutput, RxError> {
        let fe = FrontEnd::new(self.config.front_end).run(input, input_rate_hz)?;
        let eq = self.equalize(&fe.slots)?;
        Ok(BatchOutput {
            prep: fe.prep,
            slot_start: fe.slot_start,
            dropped_reference_cells: eq.dropped,
            data_evm: eq.data_evm,
            record: decode_record(eq.slots, self.config.color_code, self.config.slot_numbering),
        })
    }

    pub fn decode_slots(&self, slots: &[Slot]) -> Result<DecodedRecord, RxError> {
        let eq = self.equalize(slots)?;
        Ok(decode_record(
            eq.slots,
            self.config.color_code,
            self.config.slot_numbering,
        ))
    }

    fn equalize(&self, slots: &[Slot]) -> Result<Equalized, RxError> {
        let mut equalizer = Equalizer::new(self.config.equalizer);
        let out = equalizer.run(slots, &self.config.reference)?;
        let ReferenceAdaptation::DropDeviating { max_deviation_deg } =
            self.config.reference_adaptation
        else {
            return Ok(Equalized {
                slots: out.slots,
                dropped: Vec::new(),
                data_evm: out.data_evm,
            });
        };
        let dropped = deviating_cells(
            out.slots.iter().map(|s| (&s.symbols, &s.nvar)),
            &self.config.reference,
            max_deviation_deg,
        );
        if dropped.is_empty() {
            return Ok(Equalized {
                slots: out.slots,
                dropped,
                data_evm: out.data_evm,
            });
        }
        let reference = dropped.iter().fold(self.config.reference.clone(), |r, d| {
            r.without(d.sub, d.pos)
        });
        drop(out);
        let out = equalizer.run(slots, &reference)?;
        Ok(Equalized {
            slots: out.slots,
            dropped,
            data_evm: out.data_evm,
        })
    }
}
