use crate::common::{iqleb, run_on_two, write_file};
use crate::images_support::animation_fixtures as fixture;
use serde_json::Value;
use std::path::Path;

const SAMPLES: [u16; 4] = [0x80FF, 0xFFFF, 0x0100, 0xFFFF];
const FULL: [u32; 4] = [0, 0, 2, 2];

fn wide_apng(frames: usize) -> Vec<u8> {
    fixture::apng_wide(2, 2, 6, &vec![(FULL, 0, 0, SAMPLES); frames])
}

fn convert(input: &Path, to: &str, extra: &[&str], output: &Path) -> (bool, Value) {
    let result = iqleb()
        .args(["convert", "--json", "--to", to])
        .args(extra)
        .arg("-o")
        .arg(output)
        .arg(input)
        .output()
        .unwrap();
    let value = serde_json::from_slice(&result.stdout).unwrap();
    (result.status.success(), value)
}

#[test]
fn lossless_refuses_a_16_bit_apng_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [1, 2] {
        let input = write_file(dir.path(), "wide.png", wide_apng(frames));
        for page in [&[][..], &["--page", "0"], &["--page", "1"]] {
            if frames == 1 && page == ["--page", "1"] {
                continue;
            }
            for verify in [&[][..], &["--verify"]] {
                let output = dir.path().join("out.png");
                let extra = [&["--lossless"][..], page, verify].concat();
                let (ok, value) = convert(&input, "png", &extra, &output);
                let label = format!("{frames} frames {page:?} {verify:?}");
                assert!(!ok, "{label}");
                let result = &value["results"][0];
                assert_eq!(result["errorKind"], "no-lossless-mode", "{label}");
                assert_eq!(result["errorFields"]["color"], "Rgba16", "{label}");
                assert!(!output.exists(), "{label}");
            }
        }
    }
}

#[test]
fn lossless_refuses_every_frame_of_a_16_bit_apng_fan_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "wide.png", wide_apng(2));
    let out_dir = dir.path().join("frames");
    let result = run_on_two(
        &[
            "convert",
            "--lossless",
            "--page",
            "all",
            "--to",
            "png",
            "--output-dir",
        ],
        &out_dir,
        &input,
    );
    assert!(!result.status.success());
    assert!(!out_dir.exists() || std::fs::read_dir(&out_dir).unwrap().count() == 0);
}

#[test]
fn a_depth_reduced_16_bit_apng_is_never_verified_sample_exact() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [1, 2] {
        let input = write_file(dir.path(), "wide.png", wide_apng(frames));
        let output = dir.path().join("out.png");
        let (ok, value) = convert(&input, "png", &["--verify", "--overwrite"], &output);
        assert!(ok, "{frames}");
        assert_eq!(
            value["results"][0]["verification"], "structural",
            "{frames}"
        );
        assert_eq!(std::fs::read(&output).unwrap()[24], 8, "{frames}");
        let pixel = image::open(&output).unwrap().to_rgba8().get_pixel(0, 0).0;
        assert_eq!(pixel, [0x80, 0xFF, 0x01, 0xFF], "{frames}");
    }
}

fn lossless_copy(bytes: Vec<u8>) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.png", bytes);
    let output = dir.path().join("out.png");
    let (ok, value) = convert(&input, "png", &["--lossless", "--verify"], &output);
    assert!(ok, "{value}");
    assert_eq!(value["results"][0]["verification"], "sample-exact");
    std::fs::read(output).unwrap()
}

#[test]
fn an_8_bit_apng_stays_lossless_and_sample_exact() {
    assert_eq!(lossless_copy(fixture::apng())[24], 8);
}

#[test]
fn a_plain_16_bit_png_stays_16_bit_and_sample_exact() {
    let mut png = std::io::Cursor::new(Vec::new());
    image::ImageBuffer::<image::Rgba<u16>, _>::from_raw(2, 2, SAMPLES.repeat(4))
        .unwrap()
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    assert_eq!(lossless_copy(png.into_inner())[24], 16);
}

fn interlaced_8_bit_apng() -> Vec<u8> {
    let frame = ([0, 0, 1, 1], 0, 0, [10, 20, 30, 255]);
    let mut bytes = fixture::apng_with_disposals(1, 1, &[frame, frame]);
    bytes[28] = 1;
    let mut crc = u32::MAX;
    for &byte in &bytes[12..29] {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    bytes[29..33].copy_from_slice(&(!crc).to_be_bytes());
    bytes
}

#[test]
fn an_interlaced_8_bit_apng_stays_lossless_and_sample_exact() {
    let copy = image::load_from_memory(&lossless_copy(interlaced_8_bit_apng())).unwrap();
    assert_eq!(copy.to_rgba8().get_pixel(0, 0).0, [10, 20, 30, 255]);
}

#[test]
fn the_refusal_names_the_colour_type_of_the_16_bit_apng() {
    let dir = tempfile::tempdir().unwrap();
    for (colour_type, name) in [(0, "L16"), (2, "Rgb16"), (4, "La16"), (6, "Rgba16")] {
        let bytes = fixture::apng_wide(2, 2, colour_type, &[(FULL, 0, 0, SAMPLES); 2]);
        let input = write_file(dir.path(), "wide.png", bytes);
        for to in ["png", "tiff"] {
            let output = dir.path().join(format!("out.{to}"));
            let (ok, value) = convert(&input, to, &["--lossless"], &output);
            assert!(!ok, "{name} {to}");
            let fields = &value["results"][0]["errorFields"];
            assert_eq!(fields["color"], name, "{to}");
            assert_eq!(fields["detailTag"], "lossless-apng-read-at-8-bit", "{to}");
            assert_eq!(
                value["results"][0]["error"],
                format!(
                    "Lossless output (--lossless on the command line) isn't available for {}: Iqleb reads a 16-bit animated PNG ({name}) at 8 bits, so exact sample preservation can't be kept for any target.",
                    to.to_uppercase()
                ),
                "{to}"
            );
            assert!(!output.exists(), "{name} {to}");
        }
    }
}
