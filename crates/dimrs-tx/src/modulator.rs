//! Continuous downlink modulator: four sub-carriers of M16QAM at 4000 Bd, summed, scaled and
//! optionally resampled to a radio rate (STD-32 §3.3).
//!
//! A control carrier transmits every slot, so the modulator is a stream and not a per-slot
//! generator: [`Modulator::next_slot`] takes one assembled slot and returns one slot of samples,
//! with the transmit pulse, the sub-carrier mixers and the resampler all keeping their state
//! across the call. Concatenating the blocks gives a seamless waveform with no discontinuity at
//! any slot boundary.
//!
//! The transmit pulse is causal, so the stream lags the slot grid by
//! [`Modulator::pulse_delay_samples`]: block m holds the samples from
//! `m·1500 − delay` to `(m + 1)·1500 − delay` of the signal with its origin at sync symbol 0 of
//! slot 0. The first block therefore opens with the pulse's leading tail and
//! [`Modulator::flush`] emits the trailing one, which is what a silent slot either side of the
//! record would have contained.
//!
//! At a resampled output rate the interpolation filter adds a group delay of its own, so the
//! first block is short by it and every later block holds the nominal
//! `output_rate_hz / 66.67` samples.

use num_complex::Complex32;

use dimrs_coding::Slot;
use dimrs_dsp::{Ratio, RationalResampler, rrc_taps};
use dimrs_phy::air::{RRC_ROLLOFF, RRC_SPAN_SYMBOLS};
use dimrs_phy::{SAMPLE_RATE_HZ, SAMPLES_PER_SYMBOL, SUBCARRIERS};

use crate::TxError;
use crate::power::{Gain, PowerMeter};
use crate::slot_assembler::silent_slot;
use crate::subcarrier_synth::{SLOT_SAMPLES, SubcarrierSynth};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModulatorConfig {
    pub rrc_rolloff: f64,
    /// Transmit RRC span either side of the center, symbols.
    pub rrc_span_symbols: usize,
    /// Sample rate handed to the radio. The modulator synthesizes at [`SAMPLE_RATE_HZ`] and
    /// interpolates to this rate, so it cannot be lower.
    pub output_rate_hz: u32,
    pub gain: Gain,
}

impl Default for ModulatorConfig {
    fn default() -> Self {
        Self {
            rrc_rolloff: RRC_ROLLOFF,
            rrc_span_symbols: RRC_SPAN_SYMBOLS,
            output_rate_hz: SAMPLE_RATE_HZ,
            gain: Gain::UNITY,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Modulator {
    config: ModulatorConfig,
    pulse_delay_samples: usize,
    subcarriers: [SubcarrierSynth; SUBCARRIERS],
    slot_index: usize,
    native: Vec<Complex32>,
    resampler: Option<RationalResampler>,
    resampled: Vec<Complex32>,
    power: PowerMeter,
}

impl Modulator {
    pub fn new(config: ModulatorConfig) -> Result<Self, TxError> {
        if !(config.rrc_rolloff > 0.0 && config.rrc_rolloff <= 1.0) {
            return Err(TxError::InvalidRolloff {
                alpha: config.rrc_rolloff,
            });
        }
        if config.rrc_span_symbols == 0 {
            return Err(TxError::InvalidPulseSpan {
                span_symbols: config.rrc_span_symbols,
            });
        }
        if config.output_rate_hz < SAMPLE_RATE_HZ {
            return Err(TxError::output_rate_too_low(config.output_rate_hz));
        }
        let taps = rrc_taps(
            config.rrc_rolloff,
            SAMPLES_PER_SYMBOL,
            config.rrc_span_symbols,
        );
        let pulse_delay_samples = config.rrc_span_symbols * SAMPLES_PER_SYMBOL;
        let ratio = Ratio::new(u64::from(config.output_rate_hz), u64::from(SAMPLE_RATE_HZ));
        let resampler = (ratio != Ratio::new(1, 1)).then(|| RationalResampler::new(ratio));
        let capacity = SLOT_SAMPLES * ratio.up as usize / ratio.down as usize + 1;
        Ok(Self {
            config,
            pulse_delay_samples,
            subcarriers: std::array::from_fn(|sub| {
                SubcarrierSynth::new(sub, &taps, pulse_delay_samples)
            }),
            slot_index: 0,
            native: vec![Complex32::new(0.0, 0.0); SLOT_SAMPLES],
            resampler,
            resampled: Vec::with_capacity(capacity),
            power: PowerMeter::new(),
        })
    }

    pub fn config(&self) -> &ModulatorConfig {
        &self.config
    }

    pub fn output_rate_hz(&self) -> u32 {
        self.config.output_rate_hz
    }

    /// Bounds legal symbols of magnitude <= sqrt(18), including pulse shaping and interpolation.
    pub fn gain_for_peak(&self, headroom_db: f32) -> Result<Gain, TxError> {
        crate::peak_guard::peak_safe_gain(self.config, headroom_db)
    }

    pub fn gain(&self) -> Gain {
        self.config.gain
    }

    /// Sets the output level. It takes effect on the next slot, so a bring-up loop can measure
    /// [`Self::power`] and correct.
    pub fn set_gain(&mut self, gain: Gain) {
        self.config.gain = gain;
    }

    /// Group delay of the transmit pulse in native samples.
    pub fn pulse_delay_samples(&self) -> usize {
        self.pulse_delay_samples
    }

    pub fn slots_modulated(&self) -> usize {
        self.slot_index
    }

    pub fn power(&self) -> &PowerMeter {
        &self.power
    }

    /// The returned slice is valid until the next call.
    pub fn next_slot(&mut self, slot: &Slot) -> &[Complex32] {
        self.native.fill(Complex32::new(0.0, 0.0));
        for (sub, synth) in self.subcarriers.iter_mut().enumerate() {
            synth.add_slot(&slot[sub], self.slot_index, &mut self.native);
        }
        self.slot_index += 1;
        let scale = self.config.gain.scale();
        if scale != 1.0 {
            for v in &mut self.native {
                *v *= scale;
            }
        }
        let block = match &mut self.resampler {
            None => &self.native,
            Some(r) => {
                self.resampled.clear();
                r.process_into(&self.native, &mut self.resampled);
                &self.resampled
            }
        };
        self.power.push(block);
        block
    }

    pub fn flush(&mut self) -> &[Complex32] {
        self.next_slot(&silent_slot())
    }

    pub fn modulate_record(&mut self, slots: &[Slot], out: &mut Vec<Complex32>) {
        for slot in slots {
            let block = self.next_slot(slot);
            out.extend_from_slice(block);
        }
        let tail = self.flush();
        out.extend_from_slice(tail);
    }
}

#[cfg(test)]
mod tests {
    use dimrs_coding::ColorCode;
    use dimrs_phy::slot_sync::slot_rotation;
    use dimrs_phy::{
        SLOT_SYMBOLS, SubcarrierBankConfig, TimingConfig, TimingTrack, channelize, find_slot_start,
        sample_symbols, slot_tensor,
    };
    use num_complex::Complex64;

    use dimrs_coding::maps::StealCode;
    use dimrs_l2::SdbType;

    use super::*;
    use crate::slot_assembler::SlotAssembler;
    use crate::slot_payload::SlotRealSymbols;

    /// Amplifier back-off the waveform needs, dB.
    const PAPR_CEILING_DB: f32 = 12.0;

    fn test_slots(count: usize) -> Vec<Slot> {
        let assembler = SlotAssembler::new();
        let levels = [-3i8, -1, 1, 3];
        (0..count)
            .map(|m| {
                assembler.assemble(&SlotRealSymbols {
                    color_code: ColorCode::new(12).unwrap(),
                    sdb_type: SdbType::Unassigned,
                    steal_code: StealCode::NoSteal,
                    situ: std::array::from_fn(|i| levels[(i + m) % 4]),
                    ntu: std::array::from_fn(|i| levels[(7 * i + 3 * m) % 4]),
                })
            })
            .collect()
    }

    #[test]
    fn automatic_gain_keeps_legal_corner_symbols_and_filter_tails_in_range() {
        for output_rate_hz in [100_000, 800_000, 1_600_000] {
            let mut modulator = Modulator::new(ModulatorConfig {
                output_rate_hz,
                ..ModulatorConfig::default()
            })
            .unwrap();
            let gain = modulator.gain_for_peak(0.5).unwrap();
            eprintln!("rate={output_rate_hz} automatic_gain_db={}", gain.db());
            modulator.set_gain(gain);
            for slot in test_slots(40) {
                crate::check_sample_range(modulator.next_slot(&slot)).unwrap();
                assert_eq!(modulator.gain(), gain);
            }
            crate::check_sample_range(modulator.flush()).unwrap();
        }
    }

    #[test]
    fn native_rate_emits_one_slot_of_samples_per_call() {
        let mut m = Modulator::new(ModulatorConfig::default()).unwrap();
        for slot in &test_slots(5) {
            assert_eq!(m.next_slot(slot).len(), SLOT_SAMPLES);
        }
        assert_eq!(m.slots_modulated(), 5);
        assert_eq!(m.power().samples(), 5 * SLOT_SAMPLES as u64);
        assert_eq!(m.pulse_delay_samples(), 200);
    }

    #[test]
    fn a_slot_stream_does_not_allocate_after_the_first_call() {
        let mut m = Modulator::new(ModulatorConfig {
            output_rate_hz: 1_000_000,
            ..ModulatorConfig::default()
        })
        .unwrap();
        let slots = test_slots(6);
        m.next_slot(&slots[0]);
        let capacity = m.resampled.capacity();
        for slot in &slots[1..] {
            m.next_slot(slot);
            assert_eq!(m.resampled.capacity(), capacity);
        }
    }

    #[test]
    fn the_configured_rate_sets_the_sample_count_per_slot() {
        for (rate_hz, want) in [
            (100_000u32, 1500usize),
            (1_000_000, 15_000),
            (400_000, 6_000),
        ] {
            let mut m = Modulator::new(ModulatorConfig {
                output_rate_hz: rate_hz,
                ..ModulatorConfig::default()
            })
            .unwrap();
            let lens: Vec<usize> = test_slots(4).iter().map(|s| m.next_slot(s).len()).collect();
            assert!(
                lens[1..].iter().all(|&l| l == want),
                "{rate_hz} Hz: {lens:?}"
            );
            assert!(lens[0] <= want, "{rate_hz} Hz: {lens:?}");
            assert_eq!(m.output_rate_hz(), rate_hz);
        }
    }

    #[test]
    fn gain_scales_the_output_amplitude() {
        let slots = test_slots(4);
        let rms = |gain: Gain| {
            let mut m = Modulator::new(ModulatorConfig {
                gain,
                ..ModulatorConfig::default()
            })
            .unwrap();
            for slot in &slots {
                m.next_slot(slot);
            }
            m.power().rms().unwrap()
        };
        let unity = rms(Gain::UNITY);
        let backed_off = rms(Gain::from_db(-6.0).unwrap());
        assert!(
            ((backed_off / unity).log10() * 20.0 + 6.0).abs() < 1e-3,
            "{unity} {backed_off}"
        );
    }

    #[test]
    fn configuration_errors_are_reported() {
        let bad = |c: ModulatorConfig| Modulator::new(c).unwrap_err();
        assert_eq!(
            bad(ModulatorConfig {
                rrc_rolloff: 0.0,
                ..ModulatorConfig::default()
            }),
            TxError::InvalidRolloff { alpha: 0.0 }
        );
        assert_eq!(
            bad(ModulatorConfig {
                rrc_span_symbols: 0,
                ..ModulatorConfig::default()
            }),
            TxError::InvalidPulseSpan { span_symbols: 0 }
        );
        assert_eq!(
            bad(ModulatorConfig {
                output_rate_hz: 48_000,
                ..ModulatorConfig::default()
            }),
            TxError::OutputRateTooLow {
                rate_hz: 48_000,
                minimum_hz: SAMPLE_RATE_HZ
            }
        );
    }

    /// Uses no equalizer. The matched RRC pair is Nyquist, so the symbols come back as sent once
    /// the per-slot rotation is undone.
    fn recover_slots(samples: &[Complex32], slots: usize) -> Vec<Slot> {
        let streams = channelize(samples, SubcarrierBankConfig::default()).unwrap();
        let timing = TimingTrack::new(TimingConfig::default())
            .estimate(&streams)
            .unwrap();
        let symbols = sample_symbols(&streams, &timing);
        let start = find_slot_start(&symbols.streams).unwrap().start;
        let mut out = Vec::new();
        slot_tensor(&symbols.streams, start, &mut out);
        out.truncate(slots);
        out
    }

    /// Least-squares complex gain of each sub-carrier of `got` against `want`. The receiver
    /// references its mixers to sample 0 of the record and the modulator references its own to
    /// sync symbol 0 of slot 0, which leaves one constant phase per sub-carrier that only the
    /// equalizer's slow gain removes.
    fn subcarrier_gain(want: &[Slot], got: &[Slot]) -> [Complex32; SUBCARRIERS] {
        std::array::from_fn(|sub| {
            let mut num = Complex64::new(0.0, 0.0);
            let mut den = 0.0f64;
            for (w, g) in want.iter().zip(got) {
                for pos in 0..SLOT_SYMBOLS {
                    let a = Complex64::new(f64::from(w[sub][pos].re), f64::from(w[sub][pos].im));
                    let b = Complex64::new(f64::from(g[sub][pos].re), f64::from(g[sub][pos].im));
                    num += b * a.conj();
                    den += a.norm_sqr();
                }
            }
            let g = num / den;
            Complex32::new(g.re as f32, g.im as f32)
        })
    }

    /// RMS error of `got` against `want` relative to the RMS of `want`, and the worst single-cell
    /// error.
    fn symbol_error(want: &[Slot], got: &[Slot], gain: &[Complex32; SUBCARRIERS]) -> (f32, f32) {
        let mut error = 0.0f64;
        let mut reference = 0.0f64;
        let mut worst = 0.0f32;
        for (w, g) in want.iter().zip(got) {
            for sub in 0..SUBCARRIERS {
                for pos in 0..SLOT_SYMBOLS {
                    let d = (w[sub][pos] - g[sub][pos] / gain[sub]).norm();
                    worst = worst.max(d);
                    error += f64::from(d) * f64::from(d);
                    reference += f64::from(w[sub][pos].norm_sqr());
                }
            }
        }
        ((error / reference).sqrt() as f32, worst)
    }

    #[test]
    fn the_receivers_symbol_grid_recovers_every_transmitted_cell() {
        let slots = test_slots(14);
        let mut m = Modulator::new(ModulatorConfig::default()).unwrap();
        let mut samples = Vec::new();
        m.modulate_record(&slots, &mut samples);
        let got = recover_slots(&samples, slots.len());
        assert_eq!(got.len(), slots.len());
        let gain = subcarrier_gain(&slots, &got);
        for (sub, g) in gain.iter().enumerate() {
            assert!((g.norm() - 1.0).abs() < 0.02, "sub {sub} gain {}", g.norm());
        }
        let (evm, worst) = symbol_error(&slots, &got, &gain);
        println!(
            "symbol-grid evm={:.2}% worst={worst:.4} gain={:?}",
            evm * 100.0,
            gain.map(|g| g.norm())
        );
        assert!(evm < 0.08, "symbol-grid EVM {evm:.4}");
    }

    /// Pre-rotating slot m by the receiver's own per-slot rotation cancels the modulator's phase
    /// factor, which produces the waveform a continuous mixer with no restart would emit. The
    /// recovered symbols then turn a quarter of a turn per slot.
    #[test]
    fn removing_the_per_slot_phase_restart_rotates_the_recovered_slots() {
        let slots = test_slots(14);
        let no_restart: Vec<Slot> = slots
            .iter()
            .enumerate()
            .map(|(m, slot)| {
                std::array::from_fn(|sub| {
                    let rot = slot_rotation(m, sub);
                    std::array::from_fn(|pos| slot[sub][pos] * rot)
                })
            })
            .collect();
        let mut m = Modulator::new(ModulatorConfig::default()).unwrap();
        let mut samples = Vec::new();
        m.modulate_record(&no_restart, &mut samples);
        let got = recover_slots(&samples, slots.len());
        let rotated: Vec<Slot> = slots
            .iter()
            .enumerate()
            .map(|(n, slot)| {
                std::array::from_fn(|sub| {
                    let rot = slot_rotation(n, sub);
                    std::array::from_fn(|pos| slot[sub][pos] * rot)
                })
            })
            .collect();
        let gain = subcarrier_gain(&rotated, &got);
        let (evm, _) = symbol_error(&rotated, &got, &gain);
        assert!(
            evm < 0.08,
            "the rotated symbols should still be recovered: EVM {evm:.4}"
        );
        assert!(
            (slots[1][1][3] - got[1][1][3] / gain[1]).norm() > 1.0,
            "slot 1 should not match the transmitted symbol"
        );
    }

    /// Four summed 16QAM sub-carriers peak several decibels above their RMS, and the longer the
    /// record the taller the tallest peak, so the check is a ceiling and not an exact value.
    /// 40 slots measure about 7.5 dB and 300 slots about 9.2 dB.
    #[test]
    fn the_waveform_peak_to_average_ratio_is_measured_and_bounded() {
        let mut m = Modulator::new(ModulatorConfig::default()).unwrap();
        let mut samples = Vec::new();
        m.modulate_record(&test_slots(40), &mut samples);
        let papr_db = m.power().check_papr(PAPR_CEILING_DB).unwrap();
        println!("papr_db={papr_db:.2} rms={:.3}", m.power().rms().unwrap());
        assert!(papr_db > 6.0, "papr_db={papr_db:.2} is implausibly low");
    }
}
