//! Channelizer benchmark: real-time ratio of each `ChannelizerMethod` on 10 s of baseband.
//! Run alone in release: `cargo test --release -p dimrs-phy --test bench_channelizer --
//! --ignored --nocapture --test-threads=1`.

use std::time::Instant;

use num_complex::Complex32;

use dimrs_phy::{ChannelizerMethod, SAMPLE_RATE_HZ, SubcarrierBankConfig, channelize};

const SIGNAL_SECONDS: usize = 10;
const REPEATS: usize = 3;

#[test]
#[ignore = "benchmark, run explicitly in release"]
fn bench_channelizer_methods() {
    let n = SIGNAL_SECONDS * SAMPLE_RATE_HZ as usize;
    let mut state = 0x1234_5678u32;
    let y: Vec<Complex32> = (0..n)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            Complex32::new(
                (state & 0xffff) as f32 / 65535.0 - 0.5,
                (state >> 16) as f32 / 65535.0 - 0.5,
            )
        })
        .collect();
    for method in [
        ChannelizerMethod::DirectUnfolded,
        ChannelizerMethod::Direct,
        ChannelizerMethod::FftOverlapSave { fft_len: 2000 },
        ChannelizerMethod::FftOverlapSave { fft_len: 4000 },
        ChannelizerMethod::FftOverlapSave { fft_len: 8000 },
        ChannelizerMethod::FftOverlapSave { fft_len: 16000 },
    ] {
        let config = SubcarrierBankConfig {
            cfo_hz: 3.81,
            method,
        };
        let mut best = f64::INFINITY;
        for _ in 0..REPEATS {
            let t = Instant::now();
            let out = channelize(&y, config).unwrap();
            best = best.min(t.elapsed().as_secs_f64());
            assert_eq!(out[3].len(), n);
        }
        println!(
            "{method:?}: {:.1} ms per second of signal, rt_ratio={:.0}x",
            best * 1e3 / SIGNAL_SECONDS as f64,
            SIGNAL_SECONDS as f64 / best
        );
    }
}
