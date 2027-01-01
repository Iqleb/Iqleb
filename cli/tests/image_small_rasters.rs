use crate::common::{run_on, run_on_two, stderr_of};
use crate::formats_plain_text::format_entry;

fn source(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("source.png");
    let mut pixels = image::RgbaImage::new(6, 5);
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        *pixel = image::Rgba([
            (x * 40) as u8,
            (y * 50) as u8,
            7,
            if x == 0 { 90 } else { 255 },
        ]);
    }
    pixels.save(&path).unwrap();
    path
}

#[test]
fn png_converts_to_each_small_format_and_back_with_the_same_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path());
    let original = image::open(&input).unwrap().to_rgba8();
    for target in ["tga", "pnm", "qoi"] {
        let made = dir.path().join(format!("made.{target}"));
        let output = run_on_two(&["convert", "--to", target, "-o"], &made, &input);
        assert!(output.status.success(), "{target}: {}", stderr_of(&output));
        let back = dir.path().join(format!("back-{target}.png"));
        let output = run_on_two(&["convert", "--to", "png", "-o"], &back, &made);
        assert!(output.status.success(), "{target}: {}", stderr_of(&output));
        assert_eq!(image::open(&back).unwrap().to_rgba8(), original, "{target}");
    }
}

#[test]
fn the_pnm_variant_extensions_are_accepted_as_targets_and_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let input = source(dir.path());
    for target in ["pgm", "ppm", "pam", "pnm"] {
        let made = dir.path().join(format!("made.{target}"));
        let output = run_on_two(&["convert", "--to", target, "-o"], &made, &input);
        assert!(output.status.success(), "{target}: {}", stderr_of(&output));
        let output = run_on(&["inspect"], &made);
        assert!(output.status.success(), "{target}: {}", stderr_of(&output));
        assert!(String::from_utf8_lossy(&output.stdout).contains("PNM"));
    }
}

#[test]
fn the_format_catalog_lists_the_small_formats_as_readable_and_writable() {
    for name in ["tga", "pnm", "qoi"] {
        let entry = format_entry(name);
        assert_eq!(entry["inputOnly"], false, "{name}");
        let outputs: Vec<&str> = entry["allowedOutputs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        for target in ["tga", "pnm", "qoi", "png"] {
            assert!(outputs.contains(&target), "{name} -> {target}");
        }
    }
}

#[test]
fn a_hostile_header_is_refused_with_the_memory_wording_and_no_output() {
    let dir = tempfile::tempdir().unwrap();
    let hostile = dir.path().join("huge.qoi");
    let mut bytes = b"qoif".to_vec();
    bytes.extend_from_slice(&30_000u32.to_be_bytes());
    bytes.extend_from_slice(&30_000u32.to_be_bytes());
    bytes.extend_from_slice(&[4, 0]);
    std::fs::write(&hostile, bytes).unwrap();
    let out = dir.path().join("out.png");
    let output = run_on_two(&["convert", "--to", "png", "-o"], &out, &hostile);
    assert!(!output.status.success());
    assert!(
        stderr_of(&output).contains("declares 30000×30000 pixels"),
        "{}",
        stderr_of(&output)
    );
    assert!(!out.exists());
}
