use super::images_support::{flat, gradient, write_image};
use crate::common::{iqleb, run_args, run_between, run_on_last, stderr_of, stdout_of};
use iqleb_image::{DecodedImage, EncodeFormat, ImageOptions};

#[test]
fn quality_outside_the_range_is_rejected_with_a_readable_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));

    for bad in ["0", "101", "255"] {
        let output = run_between(&["convert"], &input, &["--to", "jpg", "--quality", bad]);
        assert!(!output.status.success(), "--quality {bad} should fail");
        let stderr = stderr_of(&output);
        assert!(stderr.contains("--quality"), "{bad}: {stderr}");
        assert!(stderr.contains("between 1 and 100"), "{bad}: {stderr}");
        assert!(
            stderr.contains(bad),
            "{bad}: message should quote the value: {stderr}"
        );
    }

    let output = run_between(
        &["convert"],
        &input,
        &["--to", "jpg", "--quality", "banana"],
    );
    assert!(!output.status.success());

    for good in ["1", "100"] {
        let out = dir.path().join(format!("q{good}.jpg"));
        let output = run_on_last(
            &["convert"],
            &input,
            &["--to", "jpg", "--quality", good, "-o"],
            &out,
        );
        assert!(
            output.status.success(),
            "--quality {good}: {}",
            stderr_of(&output)
        );
        assert!(out.exists());
    }
}

#[test]
fn lossless_against_a_lossy_only_format_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "photo.png", &gradient(16, 16));
    let out = dir.path().join("photo.jpg");

    let output = run_on_last(
        &["convert"],
        &input,
        &["--to", "jpg", "--lossless", "-o"],
        &out,
    );
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains(
            "Lossless output (--lossless on the command line) isn't available for JPEG: its compression is lossy by design — choose \
             PNG, BMP, TIFF or WebP for lossless output."
        ),
        "{stderr}"
    );
    assert!(
        !stderr.contains("isn't valid"),
        "the refusal must not claim the output file is invalid: {stderr}"
    );
    assert!(
        !stderr.contains(&out.display().to_string()),
        "the refusal must not name a path it never wrote: {stderr}"
    );
    assert!(!out.exists(), "a refused conversion must write nothing");

    let webp = dir.path().join("photo.webp");
    let output = run_on_last(
        &["convert"],
        &input,
        &["--to", "webp", "--lossless", "-o"],
        &webp,
    );
    assert!(output.status.success());
}

#[test]
fn the_image_flags_are_labelled_as_image_flags() {
    let output = run_args(&["convert", "--help"]);
    let help = stdout_of(&output);
    for flag in [
        "--quality",
        "--lossless",
        "--strip-metadata",
        "--png-preset",
    ] {
        let line = help
            .lines()
            .position(|l| l.contains(flag))
            .unwrap_or_else(|| panic!("{flag} missing from --help:\n{help}"));
        let context = help.lines().skip(line).take(4).collect::<String>();
        assert!(
            context.contains("Images:"),
            "{flag} is not labelled as an image flag: {context}"
        );
    }
    assert!(help.contains("--page"), "{help}");
}

#[test]
fn png_preset_invalid_value_is_rejected_with_readable_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "in.png", &flat(8, [1, 2, 3, 255]));
    let output = run_between(
        &["convert"],
        &input,
        &["--to", "png", "--png-preset", "turbo"],
    );
    assert!(!output.status.success(), "invalid preset should fail");
    let stderr = stderr_of(&output);
    assert!(stderr.contains("--png-preset"), "{stderr}");
    assert!(
        stderr.contains("must be one of: default, fast, best"),
        "{stderr}"
    );
}

#[test]
fn png_preset_is_ignored_for_non_png_targets() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "in.png", &gradient(16, 16));
    let out_plain = dir.path().join("plain.jpg");
    let out_preset = dir.path().join("preset.jpg");

    let output = run_on_last(&["convert"], &input, &["--to", "jpg", "-o"], &out_plain);
    assert!(output.status.success());

    let output = run_on_last(
        &["convert"],
        &input,
        &["--to", "jpg", "--png-preset", "fast", "-o"],
        &out_preset,
    );
    assert!(output.status.success());

    let bytes_plain = std::fs::read(&out_plain).unwrap();
    let bytes_preset = std::fs::read(&out_preset).unwrap();
    assert_eq!(
        bytes_plain, bytes_preset,
        "non-PNG output should ignore --png-preset"
    );
}

#[test]
fn png_presets_encode_and_preserve_pixel_values() {
    let dir = tempfile::tempdir().unwrap();
    let source = gradient(32, 32);
    let input = write_image(dir.path(), "in.png", &source);

    for preset in ["fast", "default", "best"] {
        let out = dir.path().join(format!("{preset}.png"));
        let output = run_on_last(
            &["convert"],
            &input,
            &["--to", "png", "--png-preset", preset, "-o"],
            &out,
        );
        assert!(output.status.success(), "preset {preset} failed");

        let decoded = iqleb_image::decode_from_path(&out).expect("output must decode");
        assert_eq!(
            decoded.to_rgba8(),
            source.to_rgba8(),
            "{preset} altered pixels"
        );
    }
}

fn noisy(side: u32) -> DecodedImage {
    let mut state = 0x2545_f491_u32;
    let pixels = (0..side * side * 4)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect();
    DecodedImage::from_rgba8(side, side, pixels).expect("synthesise noise")
}

fn jpeg_size_at(image: &DecodedImage, quality: u8) -> u64 {
    iqleb_image::encode_to_memory(
        EncodeFormat::Jpeg,
        image,
        ImageOptions::new(quality, false).unwrap(),
    )
    .unwrap()
    .len() as u64
}

#[test]
fn max_size_writes_a_jpeg_within_the_limit_and_reports_quality() {
    let dir = tempfile::tempdir().unwrap();
    let source = noisy(96);
    let input = write_image(dir.path(), "in.png", &source);
    let output = dir.path().join("out.jpg");
    let limit = (jpeg_size_at(&source, 1) + jpeg_size_at(&source, 100)) / 2;
    let result = iqleb()
        .args(["convert"])
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .args(["--json", "--max-size", &limit.to_string()])
        .output()
        .expect("run iqleb");
    assert!(result.status.success(), "{}", stderr_of(&result));
    let json: serde_json::Value = serde_json::from_str(&stdout_of(&result)).unwrap();
    let report = &json["results"][0];
    assert_eq!(report["image"]["width"], 96);
    assert_eq!(report["image"]["height"], 96);
    assert_eq!(report["image"]["maxBytes"], limit);
    let quality = report["image"]["quality"].as_u64().unwrap();
    assert!((2..100).contains(&quality), "{quality}");
    assert!(std::fs::metadata(&output).unwrap().len() <= limit);
}

#[test]
fn max_size_that_cannot_be_met_keeps_the_existing_destination() {
    let dir = tempfile::tempdir().unwrap();
    let source = noisy(96);
    let input = write_image(dir.path(), "in.png", &source);
    let output = dir.path().join("out.jpg");
    std::fs::write(&output, b"keep me").unwrap();
    let result = iqleb()
        .args(["convert"])
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .args(["--overwrite", "--max-size", "100"])
        .output()
        .expect("run iqleb");
    assert!(!result.status.success());
    let stderr = stderr_of(&result);
    assert!(stderr.contains("within 100 bytes"), "{stderr}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(leftovers.len(), 2, "{leftovers:?}");
}

#[test]
fn max_size_is_refused_with_quality_lossless_and_non_jpeg_targets() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_image(dir.path(), "in.png", &flat(8, [1, 2, 3, 255]));
    let attempt = |extra: &[&str]| {
        let result = iqleb()
            .args(["convert"])
            .arg(&input)
            .args(extra)
            .args(["--max-size", "1MB"])
            .output()
            .expect("run iqleb");
        assert!(!result.status.success());
        stderr_of(&result)
    };
    assert!(attempt(&["--to", "jpg", "--quality", "50"]).contains("--quality"));
    assert!(attempt(&["--to", "jpg", "--lossless"]).contains("--lossless"));
    assert!(attempt(&["--to", "bmp"])
        .contains("--max-size only applies to JPEG output from an image, not BMP."));
    assert!(attempt(&["--to", "tiff"])
        .contains("--max-size only applies to JPEG output from an image, not TIFF."));
}
