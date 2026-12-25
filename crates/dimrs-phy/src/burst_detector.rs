//! Power detection of a sparse uplink record.
//!
//! An uplink carrier is idle most of the time and its bursts differ widely in level,
//! so a fixed threshold either misses the weak ones or merges the loud ones with the receive
//! filter's ringing. The detector therefore opens on a level relative to the record's median
//! block power and then measures each region's extent relative to **its own** peak:
//!
//! 1. Mean `|x|²` in [`BurstDetectorConfig::block_ms`] blocks over the whole record.
//! 2. Noise floor: the median block power.
//! 3. Smooth with a centered box of [`BurstDetectorConfig::smooth_ms`].
//! 4. Open a region where the smoothed power is [`BurstDetectorConfig::open_db`] over the floor.
//! 5. Widen the search by five smoothing widths either side, take the peak there, and keep the
//!    contiguous run that is within [`BurstDetectorConfig::peak_drop_db`] of that peak.
//! 6. Drop regions shorter than [`BurstDetectorConfig::min_ms`] and merge overlapping ones,
//!    keeping the louder.

use num_complex::Complex32;

use dimrs_dsp::box_sum_same;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BurstDetectorConfig {
    /// Power-averaging block, ms.
    pub block_ms: f64,
    /// Centered box smoother width, ms.
    pub smooth_ms: f64,
    /// Level over the noise floor that opens a region, dB.
    pub open_db: f64,
    /// Level below a region's own peak that bounds its extent, dB.
    pub peak_drop_db: f64,
    /// Shortest region kept, ms.
    pub min_ms: f64,
}

impl Default for BurstDetectorConfig {
    fn default() -> Self {
        Self {
            block_ms: 0.125,
            smooth_ms: 1.0,
            open_db: 8.0,
            peak_drop_db: 6.0,
            min_ms: 1.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PowerRegion {
    pub start_s: f64,
    pub duration_ms: f64,
    /// Smoothed peak power over the noise floor, dB.
    pub peak_db: f64,
    /// Mean block power over the region, over the noise floor, dB.
    pub mean_db: f64,
}

impl PowerRegion {
    pub fn end_s(&self) -> f64 {
        self.start_s + self.duration_ms / 1000.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BurstDetection {
    pub regions: Vec<PowerRegion>,
    pub noise_floor: f64,
}

fn block_power(samples: &[Complex32], block_samples: usize) -> Vec<f64> {
    samples
        .chunks_exact(block_samples)
        .map(|b| b.iter().map(|v| f64::from(v.norm_sqr())).sum::<f64>() / block_samples as f64)
        .collect()
}

fn median(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut sorted = v.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        sorted[mid]
    } else {
        0.5 * (sorted[mid - 1] + sorted[mid])
    }
}

pub fn detect_bursts(
    samples: &[Complex32],
    sample_rate_hz: u32,
    config: BurstDetectorConfig,
) -> BurstDetection {
    let fs = f64::from(sample_rate_hz);
    let block_samples = ((config.block_ms * fs / 1000.0).round() as usize).max(1);
    let power = block_power(samples, block_samples);
    // A 16-bit recording with quiet blocks that quantize to exactly zero has a zero median, which
    // would leave the threshold at zero and open on every block. Its noise floor is below one LSB,
    // so the smallest nonzero power is used instead.
    let noise_floor = match median(&power) {
        m if m > 0.0 => m,
        _ => power
            .iter()
            .copied()
            .filter(|&p| p > 0.0)
            .fold(f64::INFINITY, f64::min),
    };
    let mut detection = BurstDetection {
        regions: Vec::new(),
        noise_floor,
    };
    if power.is_empty() || !noise_floor.is_finite() || noise_floor <= 0.0 {
        return detection;
    }
    let width = ((config.smooth_ms / config.block_ms).round() as usize).max(1);
    let mut smoothed = Vec::new();
    box_sum_same(&power, width, &mut smoothed);
    for v in &mut smoothed {
        *v /= width as f64;
    }
    let open = noise_floor * 10f64.powf(config.open_db / 10.0);
    let drop = 10f64.powf(-config.peak_drop_db / 10.0);
    let block_s = block_samples as f64 / fs;

    let mut candidate: Option<(usize, usize)> = None;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (i, &s) in smoothed.iter().enumerate() {
        match (s > open, candidate) {
            (true, None) => candidate = Some((i, i + 1)),
            (true, Some((lo, _))) => candidate = Some((lo, i + 1)),
            (false, Some(span)) => {
                spans.push(span);
                candidate = None;
            }
            (false, None) => {}
        }
    }
    spans.extend(candidate);

    let mut rows: Vec<PowerRegion> = Vec::new();
    for (lo, hi) in spans {
        let search_lo = lo.saturating_sub(5 * width);
        let search_hi = (hi + 5 * width).min(smoothed.len());
        let segment = &smoothed[search_lo..search_hi];
        let peak = segment.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let kept = segment.iter().position(|&v| v > peak * drop);
        let Some(first) = kept else { continue };
        let last = segment
            .iter()
            .rposition(|&v| v > peak * drop)
            .unwrap_or(first);
        let (i0, i1) = (search_lo + first, search_lo + last + 1);
        let duration_ms = (i1 - i0) as f64 * config.block_ms;
        if duration_ms < config.min_ms {
            continue;
        }
        let mean = power[i0..i1].iter().sum::<f64>() / (i1 - i0) as f64;
        let region = PowerRegion {
            start_s: i0 as f64 * block_s,
            duration_ms,
            peak_db: 10.0 * (peak / noise_floor).log10(),
            mean_db: 10.0 * (mean / noise_floor).log10(),
        };
        rows.push(region);
    }
    // Expanding each span to its own -6 dB extent can reorder and overlap the rows.
    rows.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));
    for region in rows {
        match detection.regions.last_mut() {
            Some(last) if region.start_s < last.end_s() => {
                if region.peak_db > last.peak_db {
                    *last = region;
                }
            }
            _ => detection.regions.push(region),
        }
    }
    detection
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE_HZ: u32 = 200_000;

    /// Noise with bursts of `(start_s, duration_ms, amplitude)`.
    fn record(seconds: f64, bursts: &[(f64, f64, f32)]) -> Vec<Complex32> {
        let n = (seconds * f64::from(RATE_HZ)) as usize;
        let mut state = 0x1234_5678u32;
        let mut noise = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32 - 0.5
        };
        let mut x: Vec<Complex32> = (0..n)
            .map(|_| Complex32::new(1e-3 * noise(), 1e-3 * noise()))
            .collect();
        for &(start_s, duration_ms, amplitude) in bursts {
            let i0 = (start_s * f64::from(RATE_HZ)) as usize;
            let len = (duration_ms / 1000.0 * f64::from(RATE_HZ)) as usize;
            for (i, v) in x.iter_mut().enumerate().take((i0 + len).min(n)).skip(i0) {
                *v += Complex32::from_polar(amplitude, 0.37 * i as f32);
            }
        }
        x
    }

    #[test]
    fn detector_finds_each_burst_once_with_its_extent() {
        let x = record(1.0, &[(0.1, 6.0, 0.2), (0.5, 6.0, 0.02), (0.8, 16.0, 0.2)]);
        let d = detect_bursts(&x, RATE_HZ, BurstDetectorConfig::default());
        assert_eq!(d.regions.len(), 3, "{:?}", d.regions);
        for (region, want_start, want_ms) in d
            .regions
            .iter()
            .zip([(0.1, 6.0), (0.5, 6.0), (0.8, 16.0)])
            .map(|(r, (s, m))| (r, s, m))
        {
            assert!((region.start_s - want_start).abs() < 0.002, "{region:?}");
            assert!((region.duration_ms - want_ms).abs() < 2.0, "{region:?}");
            assert!(region.peak_db > 8.0, "{region:?}");
        }
        assert!(d.noise_floor > 0.0);
    }

    #[test]
    fn a_burst_shorter_than_the_minimum_is_dropped() {
        let x = record(0.5, &[(0.2, 0.5, 0.3)]);
        let config = BurstDetectorConfig::default();
        assert!(detect_bursts(&x, RATE_HZ, config).regions.is_empty());
        let longer = BurstDetectorConfig {
            min_ms: 0.25,
            ..config
        };
        assert_eq!(detect_bursts(&x, RATE_HZ, longer).regions.len(), 1);
    }

    #[test]
    fn an_idle_record_has_no_regions() {
        let x = record(0.5, &[]);
        assert!(
            detect_bursts(&x, RATE_HZ, BurstDetectorConfig::default())
                .regions
                .is_empty()
        );
    }

    #[test]
    fn median_matches_numpy_on_both_parities() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&[]), 0.0);
    }
}
