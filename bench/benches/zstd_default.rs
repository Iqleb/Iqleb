use std::path::Path;
use std::time::{Duration, Instant};

use iqleb_core::{convert, Codec, ConvertOptions};

use iqleb_bench as corpus;

const ROUNDS: usize = 3;
const MAX_ZSTD_TIME_FACTOR: f64 = 3.0;

fn best_of(input: &Path, output: &Path, codec: Codec) -> (Duration, u64) {
    let options = ConvertOptions {
        codec,
        ..Default::default()
    };
    let elapsed = (0..ROUNDS)
        .map(|_| {
            let start = Instant::now();
            convert(input, output, &options, |_| {}).expect("benchmark conversion succeeds");
            start.elapsed()
        })
        .min()
        .expect("at least one round");
    let size = std::fs::metadata(output).expect("output exists").len();
    (elapsed, size)
}

fn main() {
    if std::env::args()
        .skip(1)
        .any(|argument| argument != "--bench")
    {
        println!("zstd_default: skipped, it measures only when run without a filter or flag");
        return;
    }
    let input = corpus::huge_csv();
    let output = corpus::scratch_dir().join("zstd_default.parquet");
    let bare_zstd: Codec = "zstd".parse().expect("bare zstd parses");

    let (snappy_time, snappy_size) = best_of(&input, &output, Codec::Snappy);
    let (zstd_time, zstd_size) = best_of(&input, &output, bare_zstd);
    let time_factor = zstd_time.as_secs_f64() / snappy_time.as_secs_f64();
    let size_ratio = snappy_size as f64 / zstd_size as f64;

    println!("snappy       {snappy_time:>10.3?}  {snappy_size} bytes");
    println!("{bare_zstd:<12} {zstd_time:>10.3?}  {zstd_size} bytes");
    println!("zstd time factor {time_factor:.2} (limit {MAX_ZSTD_TIME_FACTOR})");
    println!("snappy size / zstd size {size_ratio:.2}");

    assert!(
        time_factor <= MAX_ZSTD_TIME_FACTOR,
        "bare zstd took {time_factor:.2} times the default codec, limit {MAX_ZSTD_TIME_FACTOR}"
    );
    assert!(
        zstd_size < snappy_size,
        "bare zstd must write a smaller file than snappy"
    );
}
