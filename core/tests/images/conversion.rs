use super::make_test_image;
use crate::common::convert_to;
use crate::common::options::options_for;
use iqleb_core::{
    allowed_outputs, convert, inspect, ConvertOptions, Family, InputFormat, OutputFormat,
};
use std::path::Path;

#[test]
fn lossless_round_trip_through_convert() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());

    let output = dir.path().join("out.png");
    let report = convert(&input, &output, &options_for(OutputFormat::Png), |_| {})
        .expect("PNG → PNG conversion should succeed");

    assert_eq!(report.rows, 0, "image conversions report 0 rows");
    assert!(output.exists(), "output file must exist");

    let decoded = iqleb_image::decode_from_path(&output).expect("output must decode");
    assert_eq!((decoded.width(), decoded.height()), (4, 4));
    let (_, _, pixels) = decoded.to_rgba8();
    assert_eq!(pixels.len(), 64);
    for (i, px) in pixels.chunks(4).enumerate() {
        let y = i / 4;
        let x = i % 4;
        assert_eq!(
            px,
            &[
                (x as u32 * 60) as u8,
                (y as u32 * 60) as u8,
                (x as u32 * 40 + y as u32 * 30) as u8,
                255,
            ],
            "pixel {x},{y} mismatch in lossless PNG round-trip"
        );
    }
}

#[test]
fn image_to_jpeg_round_trip_is_dimensions_preserving() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());
    let output = convert_to(&input, OutputFormat::Jpeg);
    let decoded = iqleb_image::decode_from_path(&output).expect("JPEG output must decode");
    assert_eq!((decoded.width(), decoded.height()), (4, 4));
}

#[test]
fn cross_family_request_is_rejected_with_human_message() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());
    let output = dir.path().join("out.csv");
    let result = convert(&input, &output, &options_for(OutputFormat::Csv), |_| {});
    let err = result.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("image data"),
        "cross-family message must name the families: {msg}"
    );
    assert!(
        msg.contains("tabular data"),
        "cross-family message must name the families: {msg}"
    );
    assert!(msg.contains("PNG"), "message should name the format: {msg}");
    assert!(msg.contains("CSV"), "message should name the format: {msg}");
    assert!(
        msg.contains("no converter between these two formats"),
        "message should explain the constraint: {msg}"
    );
}

#[test]
fn cross_family_tabular_to_image_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("data.csv");
    std::fs::write(&csv, "a,b\n1,2\n").unwrap();
    let output = dir.path().join("out.png");
    let result = convert(&csv, &output, &options_for(OutputFormat::Png), |_| {});
    let err = result.unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("tabular data"), "must name families: {msg}");
    assert!(msg.contains("image data"), "must name families: {msg}");
}

#[test]
fn inspect_reports_image_shape() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());

    let info = inspect(&input, None).expect("inspect should succeed");
    assert_eq!(info.family, Family::Image);
    assert!(info.columns.is_empty(), "image inspection has no columns");
    assert_eq!(info.row_count, None, "images have no row count");

    let img = info.image.as_ref().expect("image field must be set");
    assert_eq!(img.width, 4);
    assert_eq!(img.height, 4);
    assert_eq!(img.color_type, "RGBA8");
}

#[test]
fn inspect_json_is_self_describing() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());

    let info = inspect(&input, None).expect("inspect should succeed");
    let json = serde_json::to_value(&info).expect("must serialize");

    assert_eq!(json["family"], "image");
    assert_eq!(json["format"], "png");

    assert_eq!(json["image"]["width"], 4);
    assert_eq!(json["image"]["height"], 4);
    assert_eq!(json["image"]["colorType"], "RGBA8");

    assert_eq!(json["columns"].as_array().unwrap().len(), 0);
    assert_eq!(json["rowCount"], serde_json::Value::Null);
    assert_eq!(json["sample"].as_array().unwrap().len(), 0);
}

#[test]
fn image_conversion_writes_no_partial_output_on_failure() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("bad.png"), b"not an image").unwrap();
    let output = dir.path().join("out.jpg");
    let result = convert(
        &dir.path().join("bad.png"),
        &output,
        &options_for(OutputFormat::Jpeg),
        |_| {},
    );
    assert!(result.is_err(), "must fail for a non-image file");
    assert!(
        !output.exists(),
        "no partial output should be left after a failed conversion"
    );
}

#[test]
fn image_matrix_matches_crate_capabilities() {
    use iqleb_image::{EncodeFormat, DECODE_EXTENSIONS, ENCODE_EXTENSIONS};

    for (ext, expected_format) in [
        ("png", InputFormat::Png),
        ("jpg", InputFormat::Jpeg),
        ("jpeg", InputFormat::Jpeg),
        ("jfif", InputFormat::Jpeg),
        ("bmp", InputFormat::Bmp),
        ("tif", InputFormat::Tiff),
        ("tiff", InputFormat::Tiff),
        ("webp", InputFormat::Webp),
        ("gif", InputFormat::Gif),
    ] {
        assert_eq!(
            InputFormat::from_extension(ext),
            Some(expected_format),
            "InputFormat extension {ext} must mirror DecodeFormat"
        );
    }
    for ext in DECODE_EXTENSIONS {
        let input = InputFormat::from_extension(ext)
            .expect("every DECODE_EXTENSIONS entry must have a matching InputFormat");
        assert_eq!(input.family(), Family::Image, ".{ext} must be image-family");
    }
    for ext in ENCODE_EXTENSIONS {
        let output = OutputFormat::from_extension(ext)
            .expect("every ENCODE_EXTENSIONS entry must have a matching OutputFormat");
        assert_eq!(
            output.family(),
            Family::Image,
            ".{ext} must be image-family"
        );
    }
    let image_outputs: Vec<_> = allowed_outputs(InputFormat::Png)
        .iter()
        .filter(|output| output.family() == Family::Image)
        .collect();
    assert_eq!(image_outputs.len(), EncodeFormat::ALL.len());
    assert!(allowed_outputs(InputFormat::Png).contains(&OutputFormat::Pdf));
    for enc in EncodeFormat::ALL {
        assert!(
            image_outputs
                .iter()
                .any(|o| o.extension() == enc.extension()),
            "encode format {} must appear in IMAGE_OUTPUTS",
            enc.extension()
        );
    }
}

#[test]
fn verify_of_image_conversion_is_rejected_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());
    let output = convert_to(&input, OutputFormat::Jpeg);

    let result = iqleb_core::verify_output(
        &input,
        &output,
        OutputFormat::Jpeg,
        0,
        None,
        &Default::default(),
        &Default::default(),
    );
    let err = result.expect_err("verify must fail for images");
    let msg = err.to_string();
    assert!(
        msg.contains("image"),
        "error must explain why verify failed: {msg}"
    );
}

#[test]
fn default_output_for_images_is_png() {
    use iqleb_core::default_output_format;
    for input in [
        InputFormat::Png,
        InputFormat::Jpeg,
        InputFormat::Bmp,
        InputFormat::Tiff,
        InputFormat::Webp,
        InputFormat::Gif,
    ] {
        assert_eq!(
            default_output_format(input),
            OutputFormat::Png,
            "{input:?} should default to PNG"
        );
    }
}

#[test]
fn a_declared_decode_bomb_is_refused_by_convert() {
    let dir = tempfile::tempdir().unwrap();
    let bomb = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fuzz/corpus/image_header/png_declares_20000x20000"),
    )
    .expect("read the committed bomb seed");
    assert!(bomb.len() < 128, "the seed is meant to be tiny");
    let input = dir.path().join("panorama.png");
    std::fs::write(&input, &bomb).unwrap();

    let output = dir.path().join("out.jpg");
    let err = convert(&input, &output, &options_for(OutputFormat::Jpeg), |_| {})
        .expect_err("a 400-megapixel declaration must not be decoded");

    assert_eq!(err.kind(), "needs-memory", "{err}");
    let message = err.to_string();
    assert!(message.contains("panorama.png"), "{message}");
    assert!(message.contains("20000×20000"), "{message}");
    assert!(
        !output.exists(),
        "a refused conversion must leave no output behind"
    );
}

#[test]
fn a_declared_decode_bomb_is_refused_by_inspect() {
    let dir = tempfile::tempdir().unwrap();
    let bomb = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fuzz/corpus/image_header/png_declares_64000x64000"),
    )
    .expect("read the committed bomb seed");
    let input = dir.path().join("bomb.png");
    std::fs::write(&input, &bomb).unwrap();

    let err = inspect(&input, None).expect_err("inspect must refuse a decode bomb too");
    assert_eq!(err.kind(), "needs-memory", "{err}");
}

#[test]
fn an_ordinary_image_is_not_mistaken_for_a_bomb() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());
    let info = inspect(&input, None).expect("a 4×4 PNG must inspect");
    assert_eq!(info.family, Family::Image);
    let output = convert_to(&input, OutputFormat::Jpeg);
    assert!(output.exists());
}

#[test]
fn the_image_options_reach_the_encoder() {
    let dir = tempfile::tempdir().unwrap();
    let mut pixels = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            pixels.extend_from_slice(&[(x * 4) as u8, (y * 4) as u8, ((x + y) * 2) as u8, 255]);
        }
    }
    let source = iqleb_image::DecodedImage::from_rgba8(64, 64, pixels).unwrap();
    let input = dir.path().join("gradient.png");
    iqleb_image::encode_to_path(&input, &source, iqleb_image::ImageOptions::default()).unwrap();

    let mut sizes = Vec::new();
    for quality in [5u8, 95] {
        let output = dir.path().join(format!("q{quality}.jpg"));
        convert(
            &input,
            &output,
            &ConvertOptions {
                to: OutputFormat::Jpeg,
                image: iqleb_core::ImageOptions::default()
                    .with_quality(quality)
                    .unwrap(),
                ..Default::default()
            },
            |_| {},
        )
        .unwrap();
        sizes.push(std::fs::metadata(&output).unwrap().len());
    }
    assert!(
        sizes[0] < sizes[1],
        "quality 5 should compress harder than 95 ({} vs {} bytes)",
        sizes[0],
        sizes[1]
    );

    let output = dir.path().join("lossless.jpg");
    let err = convert(
        &input,
        &output,
        &ConvertOptions {
            to: OutputFormat::Jpeg,
            image: iqleb_core::ImageOptions::default().with_lossless(true),
            ..Default::default()
        },
        |_| {},
    )
    .expect_err("JPEG has no lossless mode");
    assert_eq!(err.kind(), "no-lossless-mode", "{err}");
    assert!(err.to_string().contains("--lossless"), "{err}");
    assert!(!output.exists());
}

#[test]
fn a_lossless_refusal_names_the_flag_not_the_output_path() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());

    let cases = [
        (
            OutputFormat::Jpeg,
            "out.jpg",
            "Lossless output (--lossless on the command line) isn't available for JPEG: its compression is lossy by design — choose \
             PNG, BMP, TIFF or WebP for lossless output.",
        ),
        (
            OutputFormat::Gif,
            "out.gif",
            "Lossless output (--lossless on the command line) isn't available for GIF: it is palette-quantized by design — choose PNG, \
             BMP, TIFF or WebP for lossless output.",
        ),
    ];

    for (to, name, expected) in cases {
        let output = dir.path().join(name);
        let err = convert(
            &input,
            &output,
            &ConvertOptions {
                to,
                image: iqleb_core::ImageOptions::default().with_lossless(true),
                ..Default::default()
            },
            |_| {},
        )
        .expect_err("a format with no lossless encoder must refuse --lossless");

        assert_eq!(err.kind(), "no-lossless-mode", "{err}");
        assert_eq!(err.to_string(), expected);
        assert!(
            !err.to_string().contains("isn't valid"),
            "the refusal must not claim the output path is invalid: {err}"
        );
        assert!(
            !err.to_string().contains(&output.display().to_string()),
            "the refusal must not name the output path at all: {err}"
        );
        assert!(!output.exists(), "a refused conversion writes nothing");
    }
}

#[test]
fn frame_count_refuses_a_tabular_input() {
    let dir = tempfile::tempdir().unwrap();
    let csv = dir.path().join("data.csv");
    std::fs::write(&csv, "id,name\n1,Amina\n").unwrap();
    assert!(iqleb_core::frame_count(&csv).is_err());
}

#[test]
fn tabular_matrix_rows_are_unchanged() {
    const TABULAR_FROZEN: &str = "\
csv -> parquet,arrow,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md,pdf
tsv -> parquet,arrow,csv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md,pdf
psv -> parquet,arrow,csv,tsv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md
txt -> parquet,arrow,csv,tsv,psv,json,jsonl,msgpack,bson,cbor,xlsx,ods
json -> parquet,arrow,csv,tsv,psv,txt,jsonl,msgpack,bson,cbor,xlsx,ods,md
jsonl -> parquet,arrow,csv,tsv,psv,txt,json,msgpack,bson,cbor,xlsx,ods,md
ndjson -> parquet,arrow,csv,tsv,psv,txt,json,msgpack,bson,cbor,xlsx,ods,md
xlsx -> parquet,arrow,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,ods,md,pdf
xlsm -> parquet,arrow,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,ods,md,pdf
xls -> parquet,arrow,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md,pdf
xlsb -> parquet,arrow,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md,pdf
ods -> parquet,arrow,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,md,pdf
parquet -> parquet,arrow,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md
arrow -> parquet,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md
feather -> parquet,csv,tsv,psv,txt,json,jsonl,msgpack,bson,cbor,xlsx,ods,md
";
    let tabular_exts = [
        "csv", "tsv", "psv", "txt", "json", "jsonl", "ndjson", "xlsx", "xlsm", "xls", "xlsb",
        "ods", "parquet", "arrow", "feather",
    ];
    let mut rendered = String::new();
    for ext in tabular_exts {
        let input = InputFormat::from_extension(ext).unwrap();
        let targets: Vec<&str> = allowed_outputs(input)
            .iter()
            .map(|o| o.extension())
            .collect();
        rendered.push_str(ext);
        rendered.push_str(" -> ");
        rendered.push_str(&targets.join(","));
        rendered.push('\n');
    }
    assert_eq!(rendered, TABULAR_FROZEN);
}

#[test]
fn verified_image_conversions_report_their_declared_level() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());
    for (to, name, level) in [
        (OutputFormat::Png, "out.png", "sample-exact"),
        (OutputFormat::Webp, "out.webp", "sample-exact"),
        (OutputFormat::Tiff, "out.tiff", "sample-exact"),
        (OutputFormat::Bmp, "out.bmp", "sample-exact"),
        (OutputFormat::Jpeg, "out.jpg", "structural"),
        (OutputFormat::Gif, "out.gif", "structural"),
    ] {
        let report = convert(
            &input,
            &dir.path().join(name),
            &ConvertOptions {
                to,
                image: iqleb_image::ImageOptions::default().with_verify(true),
                ..Default::default()
            },
            |_| {},
        )
        .unwrap();
        assert_eq!(report.verification, Some(level), "{to:?}");
    }
}

#[test]
fn an_unverified_image_conversion_reports_no_level() {
    let dir = tempfile::tempdir().unwrap();
    let input = make_test_image(dir.path());
    let report = convert(
        &input,
        &dir.path().join("out.png"),
        &options_for(OutputFormat::Png),
        |_| {},
    )
    .unwrap();
    assert_eq!(report.verification, None);
}
