use crate::common;
#[path = "../../iqleb-image/tests/support/sample_depth.rs"]
mod sample_depth;

use common::{iqleb, stderr_of};
use image::{ColorType, ImageFormat};
use sample_depth::patterns16;

#[test]
fn lossless_depth_refusal_is_typed_and_preserves_destinations() {
    let dir = tempfile::tempdir().unwrap();
    for source in patterns16() {
        let input = dir.path().join("source.png");
        source.save(&input).unwrap();
        let original = std::fs::read(&input).unwrap();
        for (extension, label) in [("bmp", "BMP"), ("webp", "WebP")] {
            for existing in [false, true] {
                let destination = dir.path().join(format!("out.{extension}"));
                if existing {
                    std::fs::write(&destination, b"sentinel").unwrap();
                }
                let output = iqleb()
                    .args([
                        "convert",
                        "--lossless",
                        "--json",
                        "--overwrite",
                        "--to",
                        extension,
                        "-o",
                    ])
                    .arg(&destination)
                    .arg(&input)
                    .output()
                    .unwrap();
                assert!(!output.status.success(), "{extension} {:?}", source.color());
                let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
                let result = &value["results"][0];
                assert_eq!(result["status"], "failed");
                assert_eq!(result["errorKind"], "no-lossless-mode");
                assert_eq!(result["errorFields"]["format"], label);
                assert_eq!(
                    result["errorFields"]["detailTag"],
                    "lossless-image-color-unsupported"
                );
                assert_eq!(
                    result["errorFields"]["color"],
                    format!("{:?}", source.color())
                );
                if existing {
                    assert_eq!(std::fs::read(&destination).unwrap(), b"sentinel");
                    std::fs::remove_file(destination).unwrap();
                } else {
                    assert!(!destination.exists());
                }
                assert_eq!(std::fs::read(&input).unwrap(), original);
                assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
            }
        }
    }
}

#[test]
fn lossless_png_and_tiff_keep_16_bit_dynamic_range_through_cli() {
    let dir = tempfile::tempdir().unwrap();
    for source in patterns16() {
        for (input_extension, input_format) in
            [("png", ImageFormat::Png), ("tiff", ImageFormat::Tiff)]
        {
            if input_format == ImageFormat::Tiff && source.color() == ColorType::La16 {
                continue;
            }
            let input = dir.path().join(format!("source.{input_extension}"));
            source.save_with_format(&input, input_format).unwrap();
            for extension in ["png", "tiff"] {
                if extension == "tiff" && source.color() == ColorType::La16 {
                    continue;
                }
                let destination = dir.path().join(format!("out.{extension}"));
                let output = iqleb()
                    .args([
                        "convert",
                        "--overwrite",
                        "--lossless",
                        "--to",
                        extension,
                        "-o",
                    ])
                    .arg(&destination)
                    .arg(&input)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{}", stderr_of(&output));
                let actual = image::open(&destination).unwrap();
                assert_eq!(
                    actual.color(),
                    source.color(),
                    "{input_extension} -> {extension}"
                );
                assert_eq!(
                    actual.as_bytes(),
                    source.as_bytes(),
                    "{input_extension} -> {extension}"
                );
            }
        }
    }
}

#[test]
fn inspect_reports_the_real_sample_depth_layout() {
    let dir = tempfile::tempdir().unwrap();
    for source in patterns16() {
        let input = dir.path().join("source.png");
        source.save(&input).unwrap();
        let value = common::inspect_json(&input);
        let expected = match source.color() {
            ColorType::L16 => "L16",
            ColorType::La16 => "LA16",
            ColorType::Rgb16 => "RGB16",
            ColorType::Rgba16 => "RGBA16",
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(value["image"]["colorType"], expected);
    }
}
