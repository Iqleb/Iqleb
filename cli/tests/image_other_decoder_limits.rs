#[path = "../../iqleb-image/tests/support/flat_jpeg.rs"]
mod flat_jpeg;
#[path = "../../iqleb-image/tests/support/flat_webp.rs"]
mod flat_webp;

use crate::common::{iqleb, stderr_of, write_file};
use crate::gif_encode_memory::zero_png;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Output;

pub(crate) fn effective_jobs(requested: u64) -> u64 {
    let cpus = std::thread::available_parallelism().map_or(1, |cpus| cpus.get() as u64);
    std::env::var("IQLEB_CPU_BUDGET")
        .ok()
        .and_then(|slots| slots.trim().parse::<u64>().ok())
        .filter(|&slots| slots > 0)
        .unwrap_or(cpus)
        .min(cpus)
        .min(requested)
}

pub(crate) fn write_flat_bmp(dir: &Path, name: &str, width: u32, height: u32) -> PathBuf {
    let stride = (u64::from(width) * 24).div_ceil(32) * 4;
    let pixels = stride * u64::from(height);
    let mut head = b"BM".to_vec();
    head.extend(((54 + pixels) as u32).to_le_bytes());
    head.extend([0; 4]);
    head.extend(54u32.to_le_bytes());
    head.extend(40u32.to_le_bytes());
    head.extend(width.to_le_bytes());
    head.extend(height.to_le_bytes());
    head.extend(1u16.to_le_bytes());
    head.extend(24u16.to_le_bytes());
    head.extend([0; 24]);
    let path = dir.join(name);
    let mut file = std::fs::File::create(&path).unwrap();
    file.write_all(&head).unwrap();
    file.set_len(54 + pixels).unwrap();
    path
}

pub(crate) fn convert_to(input: &Path, budget_mb: &str, extension: &str) -> Output {
    iqleb()
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb)
        .args(["convert", "--overwrite", "-o"])
        .arg(input.with_extension(extension))
        .arg(input)
        .output()
        .unwrap()
}

fn assert_only_the_advised_budget_converts(
    path: &Path,
    extension: &str,
    refused_at: &[(&str, &str)],
    needed: &str,
    advised: &str,
) {
    for (budget, limit) in refused_at {
        let refused = convert_to(path, budget, extension);
        let message = stderr_of(&refused);
        assert_eq!(refused.status.code(), Some(1), "{budget}: {message}");
        assert!(
            message.contains(&format!(
                "decoding it needs {needed} MiB of working memory, above the {limit} MiB limit; \
                 IQLEB_MEMORY_BUDGET_MB={advised} or more would allow it"
            )),
            "{budget}: {message}"
        );
    }
    let allowed = convert_to(path, advised, extension);
    assert!(allowed.status.success(), "{}", stderr_of(&allowed));
    assert!(path.with_extension(extension).is_file());
}

#[test]
fn a_budget_raised_far_enough_converts_a_bmp_the_fixed_limit_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_flat_bmp(dir.path(), "wide.bmp", 13_400, 13_400);
    assert_only_the_advised_budget_converts(&path, "jpg", &[("1536", "512.0")], "616.5", "1850");
}

#[test]
fn a_lowered_budget_refuses_a_bmp_it_cannot_hold_and_the_advised_value_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_flat_bmp(dir.path(), "mid.bmp", 5000, 4000);
    assert_only_the_advised_budget_converts(
        &path,
        "jpg",
        &[("150", "50.0"), ("205", "68.3")],
        "68.7",
        "206",
    );
}

#[test]
fn a_lowered_budget_refuses_a_16_bit_png_it_cannot_hold_and_the_advised_value_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "mid.png", zero_png::zero_png(4000, 4000, 16, 6));
    assert_only_the_advised_budget_converts(
        &path,
        "tiff",
        &[("300", "100.0"), ("561", "187.0")],
        "187.2",
        "562",
    );
}

#[test]
fn a_budget_raised_far_enough_converts_a_jpeg_the_fixed_limit_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "wide.jpg", flat_jpeg::flat_jpeg(14_000, 14_000));
    assert_only_the_advised_budget_converts(
        &path,
        "tiff",
        &[("1536", "512.0"), ("2186", "728.7")],
        "729.0",
        "2187",
    );
}

pub(crate) fn inspect(input: &Path, budget_mb: &str) -> Output {
    iqleb()
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb)
        .arg("inspect")
        .arg(input)
        .output()
        .unwrap()
}

#[test]
fn inspect_reports_a_png_the_decoder_limit_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(dir.path(), "big.png", zero_png::zero_png(9000, 9000, 16, 6));
    assert!(!convert_to(&path, "1536", "tiff").status.success());
    let inspected = inspect(&path, "1536");
    assert!(inspected.status.success(), "{}", stderr_of(&inspected));
    let text = String::from_utf8_lossy(&inspected.stdout);
    assert!(text.contains("format:  PNG"), "{text}");
    assert!(text.contains("size:    9000×9000"), "{text}");
    assert!(text.contains("color:   RGBA16"), "{text}");
}

#[test]
fn inspect_reports_a_bmp_the_decoder_limit_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_flat_bmp(dir.path(), "mid.bmp", 5000, 4000);
    assert!(!convert_to(&path, "150", "jpg").status.success());
    let inspected = inspect(&path, "150");
    assert!(inspected.status.success(), "{}", stderr_of(&inspected));
    let text = String::from_utf8_lossy(&inspected.stdout);
    assert!(text.contains("format:  BMP"), "{text}");
    assert!(text.contains("size:    5000×4000"), "{text}");
    assert!(text.contains("color:   RGB8"), "{text}");
}

fn convert_batch(inputs: &[PathBuf], out: &Path, budget_mb: &str, jobs: &str) -> Output {
    iqleb()
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb)
        .args([
            "convert",
            "--overwrite",
            "--to",
            "jpg",
            "--jobs",
            jobs,
            "--output-dir",
        ])
        .arg(out)
        .args(inputs)
        .output()
        .unwrap()
}

#[test]
fn a_batch_under_jobs_gives_each_bmp_the_decoder_limit_of_its_share() {
    let dir = tempfile::tempdir().unwrap();
    let inputs: Vec<PathBuf> = (0..4)
        .map(|n| write_flat_bmp(dir.path(), &format!("mid{n}.bmp"), 5000, 4000))
        .collect();
    let refused = convert_batch(&inputs, &dir.path().join("refused"), "150", "4");
    let message = stderr_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    assert_eq!(
        message.matches("needs 68.7 MiB of working memory").count(),
        4,
        "{message}"
    );
    let single = convert_batch(&inputs[..1], &dir.path().join("single"), "206", "1");
    assert!(single.status.success(), "{}", stderr_of(&single));
    let batch = convert_batch(&inputs, &dir.path().join("batch"), "824", "4");
    assert!(batch.status.success(), "{}", stderr_of(&batch));
    let expected = std::fs::read(dir.path().join("single/mid0.jpg")).unwrap();
    for n in 0..4 {
        let produced = std::fs::read(dir.path().join(format!("batch/mid{n}.jpg"))).unwrap();
        assert_eq!(produced, expected, "mid{n}");
    }
}

#[test]
fn a_batch_under_jobs_refuses_what_only_its_share_cannot_hold() {
    let dir = tempfile::tempdir().unwrap();
    let inputs: Vec<PathBuf> = (0..4)
        .map(|n| write_flat_bmp(dir.path(), &format!("big{n}.bmp"), 11_000, 11_000))
        .collect();
    let alone = convert_batch(&inputs[..1], &dir.path().join("alone"), "2560", "1");
    assert!(alone.status.success(), "{}", stderr_of(&alone));
    let budget = (640 * effective_jobs(4)).to_string();
    let refused = convert_batch(&inputs, &dir.path().join("refused"), &budget, "4");
    let message = stderr_of(&refused);
    assert_eq!(refused.status.code(), Some(1), "{message}");
    assert_eq!(
        message.matches("above the 213.3 MiB limit").count(),
        4,
        "{message}"
    );
}

#[cfg(target_os = "linux")]
fn under_an_address_space_limit(inputs: &[PathBuf], out: &Path) -> Output {
    std::process::Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -v {} && exec \"$0\" \"$@\"",
            1_000_000 * effective_jobs(4)
        ))
        .arg(env!("CARGO_BIN_EXE_iqleb"))
        .args([
            "convert",
            "--overwrite",
            "--to",
            "tiff",
            "--jobs",
            "4",
            "--output-dir",
        ])
        .arg(out)
        .args(inputs)
        .env("IQLEB_MEMORY_BUDGET_MB", "12000")
        .output()
        .unwrap()
}

#[cfg(target_os = "linux")]
fn eight_files(dir: &Path, name: &str, bytes: &[u8]) -> Vec<PathBuf> {
    (0..8)
        .map(|n| write_file(dir, &format!("{n}{name}"), bytes))
        .collect()
}

#[cfg(target_os = "linux")]
fn webp_of(width: u32, height: u32) -> Vec<u8> {
    let body = [
        b"WEBP".as_slice(),
        &flat_webp::flat_lossless(width, height, [0, 0, 0, 0]),
    ]
    .concat();
    [
        b"RIFF".as_slice(),
        &(body.len() as u32).to_le_bytes(),
        &body,
    ]
    .concat()
}

#[cfg(target_os = "linux")]
#[test]
fn a_jobs_batch_of_large_jpegs_or_webps_under_an_address_space_limit_is_refused_never_aborted() {
    for (name, bytes, needed, advised) in [
        (
            "wide.jpg",
            flat_jpeg::flat_jpeg(13_000, 13_000),
            "628.6",
            2_193_102,
        ),
        ("wide.webp", webp_of(12_000, 12_000), "714.1", 2_455_894),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let inputs = eight_files(dir.path(), name, &bytes);
        let output = under_an_address_space_limit(&inputs, &dir.path().join("out"));
        let message = stderr_of(&output);
        assert_eq!(output.status.code(), Some(1), "{name}: {message}");
        let sentence = format!(
            "decoding it needs {needed} MiB of working memory, above the 240.2 MiB limit; \
             raising the address-space limit (ulimit -v) to {} KiB or more would allow it",
            advised * effective_jobs(4)
        );
        assert_eq!(message.matches(&sentence).count(), 8, "{name}: {message}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_jobs_batch_that_fits_its_share_of_an_address_space_limit_converts_every_file() {
    let dir = tempfile::tempdir().unwrap();
    let jpegs = eight_files(dir.path(), "mid.jpg", &flat_jpeg::flat_jpeg(6000, 6000));
    let output = under_an_address_space_limit(&jpegs, &dir.path().join("jpeg-out"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    let webps = eight_files(dir.path(), "mid.webp", &webp_of(6000, 6000));
    let output = under_an_address_space_limit(&webps, &dir.path().join("webp-out"));
    assert!(output.status.success(), "{}", stderr_of(&output));
    for n in 0..8 {
        assert!(dir.path().join(format!("jpeg-out/{n}mid.tiff")).is_file());
        assert!(dir.path().join(format!("webp-out/{n}mid.tiff")).is_file());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_single_file_under_an_address_space_limit_gets_the_whole_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.jpg");
    std::fs::write(&path, flat_jpeg::flat_jpeg(13_200, 13_200)).unwrap();
    let output = std::process::Command::new("sh")
        .args(["-c", "ulimit -v 2000000 && exec \"$0\" \"$@\""])
        .arg(env!("CARGO_BIN_EXE_iqleb"))
        .args(["convert", "--overwrite", "-o"])
        .arg(path.with_extension("png"))
        .arg(&path)
        .env("IQLEB_MEMORY_BUDGET_MB", "12000")
        .output()
        .unwrap();
    let message = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{message}");
    assert!(
        message.contains(
            "decoding it needs 648.1 MiB of working memory, above the 565.7 MiB limit; \
             raising the address-space limit (ulimit -v) to 2252973 KiB or more would allow it"
        ),
        "{message}"
    );
}
