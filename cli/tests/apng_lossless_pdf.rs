use crate::common;

use crate::images_support::animation_fixtures as fixture;
use common::iqleb;
use serde_json::Value;
use std::path::Path;

const SAMPLES: [u16; 4] = [0x80FF, 0xFFFF, 0x0100, 0xFFFF];
const FULL: [u32; 4] = [0, 0, 2, 2];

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
fn lossless_pdf_refuses_a_16_bit_apng_like_every_other_target() {
    let dir = tempfile::tempdir().unwrap();
    for (colour_type, name) in [(0, "L16"), (2, "Rgb16"), (4, "La16"), (6, "Rgba16")] {
        for frames in [1, 2] {
            let input = dir.path().join("wide.png");
            let bytes = fixture::apng_wide(2, 2, colour_type, &vec![(FULL, 0, 0, SAMPLES); frames]);
            std::fs::write(&input, bytes).unwrap();
            for page in [
                &[][..],
                &["--page", "0"],
                &["--page", "1"],
                &["--page", "all"],
            ] {
                if frames == 1 && page == ["--page", "1"] {
                    continue;
                }
                let output = dir.path().join("out.pdf");
                let extra = [&["--lossless"][..], page].concat();
                let (ok, value) = convert(&input, "pdf", &extra, &output);
                let label = format!("{name} {frames} frames {page:?}");
                assert!(!ok, "{label}");
                let result = &value["results"][0];
                assert_eq!(result["errorKind"], "no-lossless-mode", "{label}");
                assert_eq!(result["errorFields"]["color"], name, "{label}");
                assert_eq!(
                    result["errorFields"]["detailTag"], "lossless-apng-read-at-8-bit",
                    "{label}"
                );
                assert_eq!(
                    result["error"],
                    format!("Lossless output (--lossless on the command line) isn't available for PDF: Iqleb reads a 16-bit animated PNG ({name}) at 8 bits, so exact sample preservation can't be kept for any target."),
                    "{label}"
                );
                assert!(!output.exists(), "{label}");
            }
        }
    }
}

#[test]
fn a_16_bit_apng_still_converts_to_pdf_without_lossless() {
    let dir = tempfile::tempdir().unwrap();
    for frames in [1, 2] {
        let input = dir.path().join("wide.png");
        let bytes = fixture::apng_wide(2, 2, 6, &vec![(FULL, 0, 0, SAMPLES); frames]);
        std::fs::write(&input, bytes).unwrap();
        let output = dir.path().join("out.pdf");
        let (ok, _) = convert(&input, "pdf", &["--overwrite"], &output);
        assert!(ok, "{frames}");
        assert!(std::fs::read(&output).unwrap().starts_with(b"%PDF-"));
    }
}

#[test]
fn lossless_pdf_of_a_plain_16_bit_png_is_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("plain.png");
    image::ImageBuffer::<image::Rgba<u16>, _>::from_raw(2, 2, SAMPLES.repeat(4))
        .unwrap()
        .save(&input)
        .unwrap();
    let output = dir.path().join("out.pdf");
    let (ok, value) = convert(&input, "pdf", &["--lossless"], &output);
    assert!(ok, "{value}");
    assert!(std::fs::read(&output).unwrap().starts_with(b"%PDF-"));
}
