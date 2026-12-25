use std::collections::HashMap;
use std::num::NonZeroU16;
use std::path::PathBuf;

use clap::Parser;
use dimrs_bts::BtsConfig;
use dimrs_coding::SlotNumber;
use dimrs_coding::acch::{AcchMessage, DispatchAcchAssembler, InterconnectAcchAssembler};
use dimrs_coding::maps::StealCode;
use dimrs_l2::{DcchFrame, DcchFrameOutcome, DcchLink};
use dimrs_rx::uplink::BASIC_RACH_MATCH_TOLERANCE_S;
use dimrs_rx::uplink_basic::BURST_DURATION_S;
use dimrs_rx::{
    BasicSlotConfig, BasicSlotReceiver, FrameCounterSlots, SubSlotGrid, UplinkConfig,
    UplinkReceiver,
};
use num_complex::Complex32;
use serde_json::{Value, json};

const SLOT_SECONDS: f64 = 0.015;
const BASIC_INTERLEAVE: u16 = 12;
const MAX_LANES: usize = 256;
const MAX_DISPATCH_INTERLEAVE: u16 = 24;
const STEAL_LEVEL_TOLERANCE: f32 = 1.0;
const INTERCONNECT_INTERLEAVE: u16 = 3;
const MIN_INTERCONNECT_STEAL_AMPLITUDE: f32 = 0.5;
const SAPI_BITS: usize = 3;
const CONTROL_HEADER_OCTETS: usize = 2;
const DISPATCH_FIRST_PDU_BITS: usize = 51;
const DISPATCH_EXTRA_PDU_BITS: usize = 80;

#[derive(Parser)]
#[command(about = "Decode captured uplink I/Q offline with wider CFO and CRC-list searches")]
struct Args {
    #[arg(long)]
    config: PathBuf,
    #[arg(long)]
    capture: PathBuf,
    #[arg(long, default_value_t = 64)]
    list_lanes: usize,
    #[arg(long, default_value_t = 300.0)]
    cfo_span_hz: f64,
    #[arg(long, default_value_t = 10)]
    max_seconds: u32,
    #[arg(
        long,
        help = "Decode STD-32 dispatch ACCH on channels with this slot interleave"
    )]
    dispatch_interleave: Option<NonZeroU16>,
    #[arg(
        long,
        conflicts_with = "dispatch_interleave",
        help = "Decode two-slot uplink ACCH on 3:1 channels"
    )]
    interconnect_acch: bool,
    #[arg(
        long,
        help = "Decode 8 kb/s speech channel bits from no-steal uplink slots, without PCM synthesis"
    )]
    speech_8k: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if !(1..=MAX_LANES).contains(&args.list_lanes)
        || !args.cfo_span_hz.is_finite()
        || !(0.0..=2000.0).contains(&args.cfo_span_hz)
        || args.max_seconds == 0
        || args
            .dispatch_interleave
            .is_some_and(|value| value.get() > MAX_DISPATCH_INTERLEAVE)
    {
        return Err("Invalid recovery limits".into());
    }
    let config = BtsConfig::load(&args.config)?;
    let metadata: Value =
        serde_json::from_slice(&std::fs::read(args.capture.with_extension("json"))?)?;
    let mut wav = hound::WavReader::open(&args.capture)?;
    let spec = wav.spec();
    if spec.channels != 2 || spec.sample_rate != config.radio.sample_rate_hz {
        return Err("Capture must be stereo I/Q at the configured sample rate".into());
    }
    let limit = usize::try_from(u64::from(args.max_seconds) * u64::from(spec.sample_rate) * 2)?;
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => wav.samples::<f32>().take(limit).collect::<Result<_, _>>()?,
        hound::SampleFormat::Int if spec.bits_per_sample == 16 => wav
            .samples::<i16>()
            .take(limit)
            .map(|v| v.map(|v| f32::from(v) / 32768.0))
            .collect::<Result<_, _>>()?,
        _ => return Err("Capture format must be float32 or signed16".into()),
    };
    let iq: Vec<_> = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| Complex32::new(p[0], p[1]))
        .collect();
    let timing = &metadata["timing"];
    let offset = timing["timing_offset_samples"].as_i64().map_or_else(
        || {
            dimrs_bts::downlink::DownlinkScheduler::new(&config)
                .map(|scheduler| -(scheduler.pulse_delay_samples() as i64))
        },
        Ok,
    )?;
    let phase = timing["sub_slot_phase_slots"]
        .as_f64()
        .unwrap_or(dimrs_bts::protocol::SUB_SLOT_PHASE_SLOTS);
    let zero = timing["slot_zero"].as_u64().unwrap_or(0);
    let first = metadata["first_sample_index"]
        .as_u64()
        .ok_or("Capture has no first_sample_index")?;
    let sample_rate = f64::from(spec.sample_rate);
    let samples_per_slot = i64::from(config.samples_per_slot()?);
    let aligned = i64::try_from(first)? + offset;
    let slot = aligned.div_euclid(samples_per_slot);
    let grid = SubSlotGrid {
        slot_reference_s: -(aligned.rem_euclid(samples_per_slot) as f64) / sample_rate,
        slot_period_s: SLOT_SECONDS,
        sn0: SlotNumber::new((zero as i64 + slot).rem_euclid(i64::from(SlotNumber::COUNT)) as u32)?,
        phase_slots: phase,
        tolerance_slots: timing["phase_tolerance_slots"]
            .as_f64()
            .unwrap_or(config.uplink.phase_tolerance_slots),
    };
    println!(
        "{}",
        json!({"kind":"timing", "source":if timing.is_object() { "capture" } else { "configuration" }, "timing_offset_samples":offset,"sub_slot_phase_slots":phase,"phase_tolerance_slots":grid.tolerance_slots,"slot_zero":zero,"first_sample_index":first})
    );
    let mut rx_config = UplinkConfig {
        basic_slot: None,
        rach_list_lanes: args.list_lanes,
        ..Default::default()
    };
    rx_config.burst.carrier_offset_span_hz = args.cfo_span_hz;
    let result =
        UplinkReceiver::new(rx_config).run(&iq, spec.sample_rate, &FrameCounterSlots { grid })?;
    let mut requests = 0;
    let mut assignment_accesses = 0;
    let mut other_access_messages = 0;
    let mut unresolved = Vec::new();
    for b in &result.bursts {
        if !b.crc_valid || !b.color_code_is(config.color_code()?) {
            unresolved.push(b.time_s);
            continue;
        }
        let kind = match &b.message {
            Some(dimrs_l3::RachMessage::ChannelRequest(_)) => {
                requests += 1;
                "channel_request"
            }
            Some(dimrs_l3::RachMessage::AssignmentAccess { .. }) => {
                assignment_accesses += 1;
                "assignment_access"
            }
            Some(_) => {
                other_access_messages += 1;
                "random_access_message"
            }
            None => {
                unresolved.push(b.time_s);
                continue;
            }
        };
        println!(
            "{}",
            json!({"kind":kind,"time_s":b.time_s,"position":b.position.map(|p|(p.slot_number.get(),p.sub_slot)),"message":b.message,"request":b.channel_request(),"cfo_hz":b.carrier_offset_hz,"evm":b.data_evm})
        );
    }
    let mut basic_config = BasicSlotConfig {
        list_lanes: args.list_lanes,
        ..Default::default()
    };
    basic_config.burst.carrier_offset_span_hz = args.cfo_span_hz;
    let basic = BasicSlotReceiver::new(basic_config, spec.sample_rate)?;
    let first_slot = (-grid.slot_reference_s / SLOT_SECONDS - phase).ceil() as i64;
    let last_slot = ((iq.len() as f64 / sample_rate - BURST_DURATION_S - grid.slot_reference_s)
        / SLOT_SECONDS
        - phase)
        .floor() as i64;
    let mut valid_basic = Vec::new();
    let mut links = HashMap::<u16, DcchLink>::new();
    let mut acch = HashMap::<u16, (DispatchAcchAssembler, DcchLink)>::new();
    let mut interconnect = HashMap::<u16, (InterconnectAcchAssembler, DcchLink)>::new();
    let mut interconnect_valid = 0;
    let mut interconnect_failed = 0;
    let mut interconnect_short_valid = 0;
    let mut interconnect_short_failed = 0;
    let mut acch_valid = 0;
    let mut acch_failed = 0;
    let mut speech_valid = 0;
    let mut speech_failed = 0;
    let mut speech_slots = Vec::new();
    let mut acch_slots = Vec::new();
    for slot in first_slot..=last_slot {
        let at = grid.slot_reference_s + (slot as f64 + phase) * SLOT_SECONDS;
        let sn = SlotNumber::new(
            (i64::from(grid.sn0.get()) + slot).rem_euclid(i64::from(SlotNumber::COUNT)) as u32,
        )?;
        if let Some(b) = basic.read_at(
            &iq,
            at,
            slot.rem_euclid(i64::from(SlotNumber::COUNT)) as usize,
            Some(sn),
        )? && b.color_code_is(config.color_code()?)
        {
            if args.speech_8k
                && !b.crc_valid
                && b.steal_code
                    .iter()
                    .all(|&level| level < -MIN_INTERCONNECT_STEAL_AMPLITUDE)
            {
                const SPEECH_START_RS: usize = 2;
                let rs = std::array::from_fn(|index| b.ntu_rs[SPEECH_START_RS + index]);
                let var = std::array::from_fn(|index| b.ntu_var[SPEECH_START_RS + index]);
                match dimrs_coding::speech::decode(&rs, &var) {
                    Ok(unit) => {
                        speech_valid += 1;
                        speech_slots.push(at);
                        let frames = unit.frames.map(|frame| frame.bits().to_string());
                        let parameter_bits =
                            unit.frames.map(|frame| frame.parameter_bits().to_string());
                        let parameters = unit.frames.map(|frame| {
                            speech_parameters_json(
                                &dimrs_coding::speech::SpeechParameters::from_bits(
                                    &frame.parameter_bits(),
                                ),
                            )
                        });
                        let encoded = dimrs_coding::speech::encode(&unit.frames);
                        let mean_square_error = rs
                            .iter()
                            .zip(encoded)
                            .map(|(&received, level)| (received - f32::from(level)).powi(2))
                            .sum::<f32>()
                            / dimrs_coding::speech::UNIT_REAL_SYMBOLS as f32;
                        println!(
                            "{}",
                            json!({"kind":"speech_8k","time_s":at,"slot_number":sn.get(),"prioritized_bits":frames,"parameter_bits":parameter_bits,"parameters":parameters,"metric":unit.metric,"mean_squared_symbol_error":mean_square_error,"crc6_protected_bits_per_frame":dimrs_coding::speech::CLASS_I_BITS})
                        );
                    }
                    Err(error) => {
                        speech_failed += 1;
                        println!(
                            "{}",
                            json!({"kind":"speech_8k_error","time_s":at,"slot_number":sn.get(),"error":error.to_string()})
                        );
                    }
                }
            }
            if args.interconnect_acch {
                let channel = sn.get() % INTERCONNECT_INTERLEAVE;
                let (assembler, link) = interconnect
                    .entry(channel)
                    .or_insert_with(|| (InterconnectAcchAssembler::new(), DcchLink::new()));
                let code = StealCode::nearest(&b.steal_code);
                let legal = b
                    .steal_code
                    .iter()
                    .zip(code.levels())
                    .all(|(&value, level)| {
                        value.is_finite()
                            && value.abs() > MIN_INTERCONNECT_STEAL_AMPLITUDE
                            && value.is_sign_positive() == level.is_positive()
                    });
                if !legal {
                    assembler.reset();
                    *link = DcchLink::new();
                } else if let Some(result) = assembler.push(&b.ntu_rs, &b.ntu_var, sn, code) {
                    match result {
                        Ok(message) => {
                            let result = if message.bits().len()
                                == dimrs_coding::acch::INTERCONNECT_SHORT_PDU_BITS
                            {
                                interconnect_short_valid += 1;
                                recover_acch::<2>(&message, link)
                            } else {
                                interconnect_valid += 1;
                                acch_slots
                                    .push(at - f64::from(INTERCONNECT_INTERLEAVE) * SLOT_SECONDS);
                                recover_acch::<6>(&message, link)
                            };
                            acch_slots.push(at);
                            println!(
                                "{}",
                                json!({"kind":"interconnect_acch", "time_s":at, "slot_number":sn.get(), "channel_offset":channel, "interleave":INTERCONNECT_INTERLEAVE, "pdu_bits":message.bits().len(), "frame":result})
                            );
                        }
                        Err(error) => {
                            *link = DcchLink::new();
                            if matches!(
                                &error,
                                dimrs_coding::CodingError::CrcMismatch {
                                    width: dimrs_coding::crc::CrcWidth::Crc19,
                                    ..
                                }
                            ) {
                                interconnect_short_failed += 1;
                            } else {
                                interconnect_failed += 1;
                            }
                            println!(
                                "{}",
                                json!({"kind":"interconnect_acch_error", "time_s":at, "slot_number":sn.get(), "channel_offset":channel, "error":error.to_string()})
                            );
                        }
                    }
                }
            }
            if let Some(step) = args.dispatch_interleave {
                let channel = sn.get() % step;
                let (assembler, link) = acch
                    .entry(channel)
                    .or_insert_with(|| (DispatchAcchAssembler::new(step), DcchLink::new()));
                let code = StealCode::nearest(&b.steal_code);
                let legal = b
                    .steal_code
                    .iter()
                    .zip(code.levels())
                    .all(|(&value, level)| {
                        (value - f32::from(level)).abs() < STEAL_LEVEL_TOLERANCE
                    });
                if !legal {
                    assembler.reset();
                    *link = DcchLink::new();
                } else if let Some(result) = assembler.push(&b.ntu_rs, &b.ntu_var, sn, code) {
                    match result {
                        Ok(message) => {
                            acch_valid += 1;
                            let slots = (message.bits().len() - DISPATCH_FIRST_PDU_BITS)
                                / DISPATCH_EXTRA_PDU_BITS
                                + 1;
                            acch_slots.extend((0..slots).map(|offset| {
                                at - offset as f64 * f64::from(step.get()) * SLOT_SECONDS
                            }));
                            let result = match message.bits().len() {
                                51 => recover_acch::<6>(&message, link),
                                131 => recover_acch::<16>(&message, link),
                                211 => recover_acch::<26>(&message, link),
                                291 => recover_acch::<36>(&message, link),
                                371 => recover_acch::<46>(&message, link),
                                451 => recover_acch::<56>(&message, link),
                                _ => unreachable!("ACCH decoder returns one of six coded lengths"),
                            };
                            println!(
                                "{}",
                                json!({"kind":"dispatch_acch","time_s":at,"slot_number":sn.get(),"channel_offset":channel,"interleave":step.get(),"pdu_bits":message.bits().len(),"frame":result})
                            );
                        }
                        Err(error) => {
                            *link = DcchLink::new();
                            acch_failed += 1;
                            println!(
                                "{}",
                                json!({"kind":"dispatch_acch_error","time_s":at,"slot_number":sn.get(),"channel_offset":channel,"error":error.to_string()})
                            );
                        }
                    }
                }
            }
            if !b.crc_valid {
                continue;
            }
            valid_basic.push(at);
            if let Some(frame) = b.frame {
                let channel = sn.get() % BASIC_INTERLEAVE;
                let link = links.entry(channel).or_default();
                let message = if let DcchFrameOutcome::Message(m) = link.push(&frame)? {
                    Some(m.octets.to_vec())
                } else {
                    None
                };
                let decoded = message.as_ref().map(|raw| {
                    if let Ok(request) = dimrs_l3::registration::DispatchRequest::parse(raw) {
                        json!(request)
                    } else if let Ok(control) =
                        dimrs_l3::registration::RegistrationControl::parse(raw)
                    {
                        json!(control)
                    } else if let Ok(update) =
                        dimrs_l3::registration::LocationUpdateRequest::parse(raw)
                    {
                        json!(update)
                    } else if let Ok(sms) = dimrs_l3::sms::parse(raw) {
                        json!(sms)
                    } else {
                        json!(dimrs_l3::DcchL3Message::parse(raw))
                    }
                });
                println!(
                    "{}",
                    json!({"kind":"basic_slot","time_s":at,"slot_number":sn.get(),"channel_offset":channel,"sapi":frame.sapi,"control":frame.control_octet(),"more":frame.more,"length":frame.length,"payload_hex":frame.payload().iter().map(|o|format!("{o:02X}")).collect::<String>(),"decoded":decoded})
                );
            }
        }
    }
    let basic_candidates = unresolved
        .iter()
        .filter(|&&t| {
            valid_basic
                .iter()
                .any(|&basic| candidate_in_basic_slot(t, basic))
        })
        .count();
    let speech_candidates = unresolved
        .iter()
        .filter(|&&time| {
            !valid_basic
                .iter()
                .any(|&basic| candidate_in_basic_slot(time, basic))
                && speech_slots
                    .iter()
                    .any(|&speech| candidate_in_basic_slot(time, speech))
        })
        .count();
    let acch_candidates = unresolved
        .iter()
        .filter(|&&time| {
            !valid_basic
                .iter()
                .chain(speech_slots.iter())
                .any(|&slot| candidate_in_basic_slot(time, slot))
                && acch_slots
                    .iter()
                    .any(|&slot| candidate_in_basic_slot(time, slot))
        })
        .count();
    let remaining = unresolved.len() - basic_candidates - speech_candidates - acch_candidates;
    println!(
        "{}",
        json!({"kind":"summary","samples":iq.len(),"list_lanes":args.list_lanes,"cfo_span_hz":args.cfo_span_hz,"channel_requests":requests,"assignment_accesses":assignment_accesses,"other_access_messages":other_access_messages,"basic_crc29_valid":valid_basic.len(),"speech_crc6_valid":speech_valid,"speech_crc6_failed":speech_failed,"interconnect_acch_crc19_valid":interconnect_short_valid,"interconnect_acch_crc19_failed":interconnect_short_failed,"interconnect_acch_crc29_valid":interconnect_valid,"interconnect_acch_crc29_failed":interconnect_failed,"dispatch_acch_crc29_valid":acch_valid,"dispatch_acch_crc29_failed":acch_failed,"rach_candidates_that_are_valid_basic_slots":basic_candidates,"rach_candidates_that_are_speech_crc6_slots":speech_candidates,"rach_candidates_that_are_crc_valid_acch_slots":acch_candidates,"unresolved_candidates":remaining})
    );
    Ok(())
}

fn candidate_in_basic_slot(candidate_s: f64, first_sync_s: f64) -> bool {
    (-BASIC_RACH_MATCH_TOLERANCE_S..=BURST_DURATION_S + BASIC_RACH_MATCH_TOLERANCE_S)
        .contains(&(candidate_s - first_sync_s))
}

fn recover_acch<const OCTETS: usize>(message: &AcchMessage, link: &mut DcchLink) -> Value {
    let bits = message.bits();
    let sapi = bits[..SAPI_BITS]
        .iter()
        .fold(0u8, |value, bit| (value << 1) | bit);
    let octets = std::array::from_fn(|i| {
        let start = SAPI_BITS + i * u8::BITS as usize;
        bits[start..start + u8::BITS as usize]
            .iter()
            .fold(0u8, |value, bit| (value << 1) | bit)
    });
    let frame = DcchFrame::<OCTETS>::from_octets(sapi, octets);
    if usize::from(frame.length) > OCTETS - CONTROL_HEADER_OCTETS {
        *link = DcchLink::new();
        return json!({"error":"ACCH frame length exceeds coded PDU","length":frame.length,"capacity":OCTETS - CONTROL_HEADER_OCTETS});
    }
    let decoded = match link.push(&frame) {
        Ok(DcchFrameOutcome::Message(message)) => {
            json!({"raw_pdu":message.octets.iter().map(|byte| format!("{byte:02X}")).collect::<String>(),"decoded":dimrs_l3::DcchL3Message::parse(message.octets)})
        }
        Ok(outcome) => json!({"link":format!("{outcome:?}")}),
        Err(error) => json!({"error":error.to_string()}),
    };
    json!({"sapi":sapi,"control":frame.control_octet(),"more":frame.more,"length":frame.length,"payload_hex":frame.payload().iter().map(|byte|format!("{byte:02X}")).collect::<String>(),"message":decoded})
}

fn speech_parameters_json(parameters: &dimrs_coding::speech::SpeechParameters) -> Value {
    use dimrs_coding::speech::Excitation;
    let excitation = match parameters.excitation {
        Excitation::Unvoiced { subframes, padding } => json!({
            "mode": 0,
            "subframes": subframes.map(|subframe| json!({"code":subframe.code,"gain":subframe.gain})),
            "padding": padding,
        }),
        Excitation::Voiced { mode, subframes } => json!({
            "mode": mode as u8,
            "subframes": subframes.map(|subframe| json!({"lag":subframe.lag,"code":subframe.code,"gain":subframe.gain})),
        }),
    };
    json!({
        "r0": parameters.r0,
        "lpc": parameters.lpc,
        "soft_interpolation": parameters.soft_interpolation,
        "excitation": excitation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dimrs_coding::acch::{Acch2, Acch6};
    use dimrs_coding::{Bits, ColorCode};

    #[test]
    fn known_basic_bursts_cover_both_random_access_halves_but_not_adjacent_slots() {
        let first_sync_s = 1.0;
        assert!(candidate_in_basic_slot(first_sync_s, first_sync_s));
        assert!(candidate_in_basic_slot(
            first_sync_s + SLOT_SECONDS / 2.0,
            first_sync_s
        ));
        assert!(candidate_in_basic_slot(
            first_sync_s + BURST_DURATION_S,
            first_sync_s
        ));
        assert!(!candidate_in_basic_slot(
            first_sync_s + SLOT_SECONDS,
            first_sync_s
        ));
        assert!(!candidate_in_basic_slot(
            first_sync_s - SLOT_SECONDS / 2.0,
            first_sync_s
        ));
    }

    fn pdu<const P: usize>(payload: &[u8], length: usize) -> Bits<P> {
        let mut pdu = Bits::zeros();
        pdu.set_uint(
            SAPI_BITS + u8::BITS as usize,
            u8::BITS as usize,
            length as u64,
        );
        for (index, &octet) in payload.iter().enumerate() {
            pdu.set_uint(
                SAPI_BITS + (CONTROL_HEADER_OCTETS + index) * u8::BITS as usize,
                u8::BITS as usize,
                u64::from(octet),
            );
        }
        pdu
    }

    #[test]
    fn interconnect_short_ack_prints_a_header_only_frame_without_l3() {
        use dimrs_coding::acch::{
            INTERCONNECT_SHORT_PDU_BITS, INTERCONNECT_SHORT_RS, InterconnectShort,
        };
        let sn = SlotNumber::new(1243).unwrap();
        let mut bits = pdu::<INTERCONNECT_SHORT_PDU_BITS>(&[], 0);
        bits.set_uint(SAPI_BITS, 8, 0x81);
        let encoded = InterconnectShort::encode(&bits, sn);
        const FIRST_CONTROL_RS: usize = 2;
        let mut ntu = [0.0; dimrs_coding::maps::NTU_RS];
        ntu[FIRST_CONTROL_RS..FIRST_CONTROL_RS + INTERCONNECT_SHORT_RS]
            .copy_from_slice(&encoded.map(f32::from));
        let message = InterconnectAcchAssembler::new()
            .push(
                &ntu,
                &[0.5; dimrs_coding::maps::NTU_RS],
                sn,
                StealCode::StolenLast,
            )
            .unwrap()
            .unwrap();
        let frame = recover_acch::<2>(&message, &mut DcchLink::new());
        assert_eq!(frame["control"], 0x81);
        assert_eq!(frame["length"], 0);
        assert_eq!(frame["payload_hex"], "");
        assert_eq!(frame["message"]["link"], "NoPayload");
    }

    #[test]
    fn speech_frames_cross_the_uplink_waveform_with_no_steal_flags() {
        use dimrs_coding::speech::{PrioritizedSpeechFrame, UNIT_REAL_SYMBOLS};
        const RATE: u32 = 100_000;
        const FIRST_SPEECH_RS: usize = 2;
        let frames = std::array::from_fn(|frame| {
            PrioritizedSpeechFrame::from_prioritized_bits(Bits::from_fn(|bit| {
                (bit + frame) % 3 == 0
            }))
        });
        let encoded = dimrs_coding::speech::encode(&frames);
        let mut ntu = [0; dimrs_coding::maps::NTU_RS];
        ntu[FIRST_SPEECH_RS..FIRST_SPEECH_RS + UNIT_REAL_SYMBOLS].copy_from_slice(&encoded);
        for (index, level) in dimrs_coding::maps::STEAL_CODE_NTU_INDEX
            .into_iter()
            .zip(StealCode::NoSteal.levels())
        {
            ntu[index] = level;
        }
        let receiver = BasicSlotReceiver::new(BasicSlotConfig::default(), RATE).unwrap();
        let samples = receiver.modulate(&ntu, ColorCode::new(4).unwrap());
        let time = receiver.modulate_lead_samples() as f64 / f64::from(RATE);
        let burst = receiver
            .read_at(&samples, time, 0, Some(SlotNumber::new(1).unwrap()))
            .unwrap()
            .unwrap();
        assert_eq!(StealCode::nearest(&burst.steal_code), StealCode::NoSteal);
        let rs = std::array::from_fn(|index| burst.ntu_rs[FIRST_SPEECH_RS + index]);
        let var = std::array::from_fn(|index| burst.ntu_var[FIRST_SPEECH_RS + index]);
        assert_eq!(
            dimrs_coding::speech::decode(&rs, &var).unwrap().frames,
            frames
        );
    }

    #[test]
    fn dispatch_acch_crosses_the_uplink_waveform_noise_estimates_and_l3_decode() {
        const RATE: u32 = 100_000;
        let payload = [0x83, 8, 4, 1, 0x80];
        let first = SlotNumber::new(1).unwrap();
        let last = first.wrapping_add(6);
        let coded = Acch2::encode(&pdu(&payload, payload.len()), last);
        let mut ntus = [[1; dimrs_coding::maps::NTU_RS]; 2];
        Acch2::overlay_dispatch(&coded, &mut ntus);
        let receiver = BasicSlotReceiver::new(BasicSlotConfig::default(), RATE).unwrap();
        let mut assembler = DispatchAcchAssembler::new(NonZeroU16::new(6).unwrap());
        let mut complete = None;
        for (index, ntu) in ntus.iter().enumerate() {
            let sn = first.wrapping_add(index as u16 * 6);
            let samples = receiver.modulate(ntu, ColorCode::new(4).unwrap());
            let time = receiver.modulate_lead_samples() as f64 / f64::from(RATE);
            let burst = receiver
                .read_at(&samples, time, index, Some(sn))
                .unwrap()
                .unwrap();
            assert!(burst.color_code_is(ColorCode::new(4).unwrap()));
            assert!(
                burst
                    .ntu_var
                    .iter()
                    .all(|value| value.is_finite() && *value > 0.0)
            );
            complete = assembler.push(
                &burst.ntu_rs,
                &burst.ntu_var,
                sn,
                StealCode::nearest(&burst.steal_code),
            );
        }
        let message = complete.unwrap().unwrap();
        let decoded = recover_acch::<16>(&message, &mut DcchLink::new());
        assert_eq!(decoded["message"]["raw_pdu"], "8308040180");
        assert_eq!(
            decoded["message"]["decoded"]["Ok"]["kind"],
            "call_confirmed"
        );
    }

    fn six_slot_message(payload: &[u8], length: usize) -> AcchMessage {
        let first = SlotNumber::new(1).unwrap();
        let last = first.wrapping_add(30);
        let coded = Acch6::encode(&pdu(payload, length), last);
        let mut ntus = [[1; dimrs_coding::maps::NTU_RS]; 6];
        Acch6::overlay_dispatch(&coded, &mut ntus);
        let mut assembler = DispatchAcchAssembler::new(NonZeroU16::new(6).unwrap());
        let mut result = None;
        for (index, ntu) in ntus.iter().enumerate() {
            result = assembler.push(
                &ntu.map(f32::from),
                &[0.5; dimrs_coding::maps::NTU_RS],
                first.wrapping_add(index as u16 * 6),
                if index + 1 == ntus.len() {
                    StealCode::StolenLast
                } else {
                    StealCode::StolenMoreFollow
                },
            );
        }
        result.unwrap().unwrap()
    }

    #[test]
    fn six_slot_acch_keeps_all_54_payload_octets_and_rejects_an_oversized_length() {
        const PAYLOAD: usize = 54;
        let payload = [0x5A; PAYLOAD];
        let message = six_slot_message(&payload, payload.len());
        let decoded = recover_acch::<56>(&message, &mut DcchLink::new());
        assert_eq!(decoded["message"]["raw_pdu"], "5A".repeat(PAYLOAD));
        let malformed = six_slot_message(&payload, PAYLOAD + 1);
        let decoded = recover_acch::<56>(&malformed, &mut DcchLink::new());
        assert_eq!(decoded["error"], "ACCH frame length exceeds coded PDU");
    }
}
