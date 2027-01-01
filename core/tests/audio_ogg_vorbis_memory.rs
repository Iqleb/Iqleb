#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use std::sync::Mutex;

use iqleb_core::audio::{open_ogg_vorbis, PcmDecoder};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use peak_alloc::{peak_of, ReallocTrackingAllocator};

#[allow(dead_code)]
#[path = "audio_hostile/ogg_support.rs"]
mod ogg_support;

#[global_allocator]
static ALLOCATOR: ReallocTrackingAllocator = ReallocTrackingAllocator;

static SERIAL: Mutex<()> = Mutex::new(());

const MIB: usize = 1 << 20;

fn bounds_fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ogg-vorbis/bounds")
            .join(name),
    )
    .unwrap()
}

fn peak_converting(bytes: &[u8], to: OutputFormat) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.ogg");
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("out.bin");
    let options = ConvertOptions {
        to,
        ..ConvertOptions::default()
    };
    peak_of(|| convert(&input, &output, &options, |_| {})).1
}

#[test]
fn the_allocation_peak_does_not_grow_from_n_to_8n_frames() {
    let _serial = SERIAL.lock().unwrap();
    let small = bounds_fixture("mono-8k-n.ogg");
    let large = bounds_fixture("mono-8k-8n.ogg");
    for to in [
        OutputFormat::Wav,
        OutputFormat::Aiff,
        OutputFormat::Flac,
        OutputFormat::Caf,
        OutputFormat::Au,
    ] {
        let at_n = peak_converting(&small, to);
        let at_8n = peak_converting(&large, to);
        println!("ogg vorbis to {to:?}: {at_n} at N, {at_8n} at 8N");
        assert!(
            at_8n <= at_n + MIB,
            "{to:?}: {at_8n} bytes at 8N against {at_n} at N"
        );
    }
}

#[test]
fn the_allocation_peak_at_8n_frames_stays_under_a_fixed_ceiling() {
    let _serial = SERIAL.lock().unwrap();
    let peak = peak_converting(&bounds_fixture("mono-8k-8n.ogg"), OutputFormat::Wav);
    println!("ogg vorbis: {peak}");
    assert!(peak < 3 * MIB, "{peak}");
}

const CHILD_ENV: &str = "IQLEB_VORBIS_TABLE_CHILD";

fn setup(codebooks: u64, entry_bits: u32) -> Vec<u8> {
    let mut bits = ogg_support::BitWriter::default();
    bits.put(codebooks - 1, 8);
    for _ in 0..codebooks {
        bits.put(0x56_4342, 24)
            .put(1, 16)
            .put(1 << entry_bits, 24)
            .put(1, 1)
            .put(u64::from(entry_bits) - 1, 5)
            .put(1 << entry_bits, entry_bits + 1)
            .put(0, 4);
    }
    [b"\x05vorbis".as_slice(), &bits.finish()].concat()
}

fn check_child(dir: &std::path::Path) {
    for codebooks in [1, 8] {
        let input = dir.join(format!("{codebooks}.ogg"));
        let headers = [
            ogg_support::ident(1, 8_000),
            ogg_support::comment(&[]),
            setup(codebooks, 17),
        ];
        std::fs::write(&input, ogg_support::stream_of(&headers, &[&[0]], 64)).unwrap();
        let options = ConvertOptions {
            to: OutputFormat::Wav,
            ..ConvertOptions::default()
        };
        let output = input.with_extension("wav");
        let (result, peak) = peak_of(|| convert(&input, &output, &options, |_| {}));
        let error = result.unwrap_err();
        assert!(peak < 16 * MIB, "{peak}: {error}");
        assert!(error.to_string().contains("working memory"), "{error}");
    }
}

#[test]
fn codebook_tables_over_the_memory_budget_are_refused_before_they_are_built() {
    let _serial = SERIAL.lock().unwrap();
    if let Some(dir) = std::env::var_os(CHILD_ENV) {
        check_child(std::path::Path::new(&dir));
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "codebook_tables_over_the_memory_budget_are_refused_before_they_are_built",
            "--nocapture",
        ])
        .env(CHILD_ENV, dir.path())
        .env("IQLEB_MEMORY_BUDGET_MB", "128")
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_charge_covers_the_allocation_peak_of_building_the_tables() {
    let _serial = SERIAL.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.ogg");
    for codebooks in [1, 3] {
        let headers = [
            ogg_support::ident(1, 8_000),
            ogg_support::comment(&[]),
            setup(codebooks, 16),
        ];
        std::fs::write(&input, ogg_support::stream_of(&headers, &[&[0]], 64)).unwrap();
        let mut decoder = open_ogg_vorbis(&input).unwrap();
        let charge = decoder.working_set_bytes();
        let (result, peak) = peak_of(|| decoder.next_chunk(1));
        assert!(result.is_err());
        assert!(peak > codebooks as usize * MIB, "{peak}");
        assert!(peak <= charge, "{peak} allocated, {charge} charged");
    }
}
