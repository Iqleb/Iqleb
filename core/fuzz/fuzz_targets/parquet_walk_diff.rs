#![no_main]

use libfuzzer_sys::fuzz_target;

const CHILD_CAP_MB: u64 = 2048;

fn diff_init() {
    iqleb_core::fuzz::install_panic_hook();
    if std::env::var("IQLEB_DIFF_CHILD").as_deref() != Ok("1") {
        return;
    }
    let seed = std::env::var("IQLEB_DIFF_SEED").expect("IQLEB_DIFF_SEED must name the input file");
    let _ = iqleb_core::walk_diff::run_bare_decode(std::path::Path::new(&seed));
    std::process::exit(0);
}

fn hash64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

fuzz_target!(init: diff_init(), |data: &[u8]| {
    if !iqleb_core::walk_diff::walk_accepts_bytes(data) {
        return;
    }

    let dir = std::env::temp_dir().join("iqleb_walk_diff");
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let seed_path = dir.join(format!("{:016x}", hash64(data)));
    std::fs::write(&seed_path, data).expect("write scratch input");
    let exe = std::env::current_exe().expect("current exe");
    let status = std::process::Command::new(&exe)
        .env("IQLEB_DIFF_CHILD", "1")
        .env("IQLEB_DIFF_SEED", &seed_path)
        .env(
            "ASAN_OPTIONS",
            format!("hard_rss_limit_mb={CHILD_CAP_MB}"),
        )
        .status()
        .expect("spawn decode child");
    if status.code() != Some(0) {
        panic!(
            "walk_diff: the decoder died on a footer the walk accepted ({} bytes) — a guard gap",
            data.len()
        );
    }
});
