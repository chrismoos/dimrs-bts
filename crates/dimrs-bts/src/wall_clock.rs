//! Host local wall-clock time encoded as STD-32 Table 4.5.3.6-42 Local Time.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use chrono::{DateTime, Datelike, Local, Offset, TimeZone, Timelike, Utc};

use crate::BtsError;

const UPDATE_INTERVAL: Duration = Duration::from_secs(1);
const NIBBLE_BITS: u32 = 4;

fn encoded_time<T: Datelike + Timelike>(now: &T) -> u32 {
    let bcd = |value: u32| (((value % 10) << NIBBLE_BITS) | (value / 10)) as u8;
    u32::from_be_bytes([
        ((now.month() << NIBBLE_BITS) | now.weekday().number_from_sunday()) as u8,
        now.day() as u8,
        bcd(now.hour()),
        bcd(now.minute()),
    ])
}

pub(crate) fn current_time() -> u32 {
    encoded_time(&Local::now())
}

const SECONDS_PER_QUARTER_HOUR: i32 = 15 * 60;
const SMS_NEGATIVE_ZONE: u8 = 0x08;
const MAX_SMS_ZONE_QUARTERS: u32 = 79;

// TS 23.040 §9.2.3.11 encodes local calendar digits and a signed quarter-hour offset.
fn encoded_sms_time<T: TimeZone>(now: &DateTime<T>) -> Result<[u8; 7], BtsError> {
    let seconds = now.offset().fix().local_minus_utc();
    if seconds % SECONDS_PER_QUARTER_HOUR != 0 {
        return Err(BtsError::SmsTimezoneOffset { seconds });
    }
    let quarters = seconds.unsigned_abs() / SECONDS_PER_QUARTER_HOUR as u32;
    if quarters > MAX_SMS_ZONE_QUARTERS {
        return Err(BtsError::SmsTimezoneOffset { seconds });
    }
    let bcd = |value: u32| (((value % 10) << NIBBLE_BITS) | (value / 10)) as u8;
    let zone = bcd(quarters) | if seconds < 0 { SMS_NEGATIVE_ZONE } else { 0 };
    Ok([
        bcd(now.year().rem_euclid(100) as u32),
        bcd(now.month()),
        bcd(now.day()),
        bcd(now.hour()),
        bcd(now.minute()),
        bcd(now.second()),
        zone,
    ])
}

pub(crate) fn sms_timestamp(unix_ms: i64) -> Result<[u8; 7], BtsError> {
    let utc = DateTime::<Utc>::from_timestamp_millis(unix_ms)
        .ok_or(BtsError::SmsTimestamp { unix_ms })?;
    encoded_sms_time(&utc.with_timezone(&Local))
}

pub(crate) struct LocalClock {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl LocalClock {
    pub(crate) fn start(value: Arc<AtomicU32>) -> Result<Self, BtsError> {
        log::info!(
            "Local-time overhead uses host clock: {}",
            Local::now().format("%Y-%m-%d %H:%M %:z")
        );
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let worker = thread::Builder::new()
            .name("iden-local-time".into())
            .spawn(move || {
                // Both atomic values are independent scalars and publish no other memory.
                while !stopped.load(Ordering::Relaxed) {
                    value.store(current_time(), Ordering::Relaxed);
                    thread::park_timeout(UPDATE_INTERVAL);
                }
            })
            .map_err(|source| BtsError::ThreadSpawn {
                name: "iden-local-time",
                source,
            })?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }
}
impl Drop for LocalClock {
    fn drop(&mut self) {
        // The flag holds no associated state and unpark wakes a pending shutdown.
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            if worker.join().is_err() {
                log::warn!("Local-time publisher stopped unexpectedly");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, TimeZone};
    #[test]
    fn local_time_uses_local_calendar_and_swapped_bcd_across_midnight() {
        let offset = FixedOffset::west_opt(7 * 3600).unwrap();
        let before = offset.with_ymd_and_hms(2026, 10, 14, 23, 59, 59).unwrap();
        let after = before + chrono::Duration::seconds(1);
        assert_eq!(encoded_time(&before).to_be_bytes(), [0xA4, 14, 0x32, 0x95]);
        assert_eq!(encoded_time(&after).to_be_bytes(), [0xA5, 15, 0, 0]);
    }
    #[test]
    fn sms_timestamp_matches_overhead_calendar_and_includes_signed_timezone() {
        for (offset_seconds, zone) in [(-7 * 3600, 0x8A), (0, 0), (19_800, 0x22), (20_700, 0x32)] {
            let offset = FixedOffset::east_opt(offset_seconds).unwrap();
            let now = offset.with_ymd_and_hms(2026, 10, 14, 23, 59, 58).unwrap();
            let sms = encoded_sms_time(&now).unwrap();
            let overhead = encoded_time(&now).to_be_bytes();
            let pdu = dimrs_l3::sms::deliver("1001", "time check", 1, sms).unwrap();
            let dimrs_l3::sms::CpMessage::Data {
                rp: dimrs_l3::sms::RpMessage::Data { tpdu, .. },
                ..
            } = dimrs_l3::sms::parse(&pdu).unwrap()
            else {
                panic!("SMS delivery expected")
            };
            assert_eq!(tpdu.timestamp, Some(sms));
            assert_eq!(
                sms,
                [0x62, 0x01, 0x41, overhead[2], overhead[3], 0x85, zone]
            );
            let after = now + chrono::Duration::seconds(2);
            assert_eq!(
                encoded_sms_time(&after).unwrap(),
                [0x62, 0x01, 0x51, 0, 0, 0, zone]
            );
        }
    }

    #[test]
    fn sms_timestamp_uses_the_offset_at_the_message_instant() {
        let utc = Utc.with_ymd_and_hms(2026, 11, 1, 6, 30, 0).unwrap();
        let summer = utc.with_timezone(&FixedOffset::west_opt(4 * 3600).unwrap());
        let winter = utc.with_timezone(&FixedOffset::west_opt(5 * 3600).unwrap());
        assert_eq!(
            &encoded_sms_time(&summer).unwrap()[3..],
            &[0x20, 0x03, 0, 0x69]
        );
        assert_eq!(
            &encoded_sms_time(&winter).unwrap()[3..],
            &[0x10, 0x03, 0, 0x0A]
        );
        let historic = utc.with_timezone(&FixedOffset::east_opt(1).unwrap());
        assert!(matches!(
            encoded_sms_time(&historic),
            Err(BtsError::SmsTimezoneOffset { seconds: 1 })
        ));
        assert!(matches!(
            sms_timestamp(i64::MAX),
            Err(BtsError::SmsTimestamp { .. })
        ));
    }
}
