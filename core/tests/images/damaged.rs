use super::{make_test_image, multi_scan_fixtures};
use crate::common::convert_to;
use crate::common::options::options_for;
use iqleb_core::{allowed_outputs, convert, inspect, Family, InputFormat, OutputFormat};

#[test]
fn jfif_alias_decodes_and_converts_identically_to_jpeg() {
    let dir = tempfile::tempdir().unwrap();
    let png_input = make_test_image(dir.path());
    let jpeg_out = convert_to(&png_input, OutputFormat::Jpeg);
    let jpeg_bytes = std::fs::read(&jpeg_out).expect("read converted jpeg fixture");

    let filenames = ["sample.jpg", "sample.jpeg", "sample.jfif", "SAMPLE.JFIF"];
    let mut outputs = Vec::new();

    for name in filenames {
        let path = dir.path().join(name);
        std::fs::write(&path, &jpeg_bytes).expect("write fixture copy");

        let rep = inspect(&path, None).expect("inspect must accept jfif and jpeg aliases");
        assert_eq!(rep.format, InputFormat::Jpeg);
        assert_eq!(rep.family, Family::Image);

        let input_fmt = InputFormat::from_path(&path).expect("from_path must recognize jfif");
        assert_eq!(input_fmt, InputFormat::Jpeg);
        assert_eq!(
            allowed_outputs(input_fmt),
            allowed_outputs(InputFormat::Jpeg)
        );

        let out_png = dir.path().join(format!("out_{name}.png"));
        convert(&path, &out_png, &options_for(OutputFormat::Png), |_| {})
            .expect("conversion of jfif alias to png must succeed");

        let decoded = iqleb_image::decode_from_path(&out_png).expect("decoded png");
        assert_eq!((decoded.width(), decoded.height()), (4, 4));
        outputs.push(decoded.to_rgba8());
    }

    for window in outputs.windows(2) {
        assert_eq!(
            window[0], window[1],
            "decoded outputs from .jpg, .jpeg, .jfif and .JFIF must be identical"
        );
    }
}

#[test]
fn corrupt_jfif_is_rejected_and_cannot_replace_destination() {
    let dir = tempfile::tempdir().unwrap();
    let corrupt_path = dir.path().join("corrupt.jfif");
    std::fs::write(&corrupt_path, b"not a real jfif image").expect("write corrupt jfif");

    let dest = dir.path().join("existing.png");
    let original_bytes = b"pre-existing destination content";
    std::fs::write(&dest, original_bytes).expect("write existing dest");

    let err = convert(
        &corrupt_path,
        &dest,
        &options_for(OutputFormat::Png),
        |_| {},
    )
    .expect_err("corrupt jfif must fail convert");

    assert!(
        err.to_string().contains("corrupt.jfif"),
        "error must cite corrupt file: {err}"
    );
    assert_eq!(
        std::fs::read(&dest).expect("read dest"),
        original_bytes,
        "failed convert must never overwrite destination"
    );

    let fresh_dest = dir.path().join("uncreated.png");
    convert(
        &corrupt_path,
        &fresh_dest,
        &options_for(OutputFormat::Png),
        |_| {},
    )
    .expect_err("corrupt jfif must fail convert");

    assert!(!fresh_dest.exists(), "failed convert must not leave a file");
}

fn encoded_with_image_crate(format: image::ImageFormat) -> Vec<u8> {
    let image = image::RgbImage::from_fn(50, 40, |x, y| {
        image::Rgb([(x * 5) as u8, (y * 6) as u8, 90])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut bytes, format)
        .expect("encode fixture");
    bytes.into_inner()
}

#[test]
fn header_truncated_bmp_tiff_webp_say_the_file_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (image::ImageFormat::Bmp, "bmp", "BMP"),
        (image::ImageFormat::Tiff, "tif", "TIFF"),
        (image::ImageFormat::WebP, "webp", "WebP"),
    ];
    for (format, extension, label) in cases {
        let full = encoded_with_image_crate(format);
        let input = dir.path().join(format!("header.{extension}"));
        std::fs::write(&input, &full[..20]).unwrap();
        let expected = format!(
            "'{}' isn't valid — expected {label}: the file is truncated or empty",
            input.display()
        );
        let output = dir.path().join("out.png");
        let converted = convert(&input, &output, &options_for(OutputFormat::Png), |_| {})
            .expect_err("a truncated image must be refused");
        assert_eq!(converted.to_string(), expected);
        let inspected = inspect(&input, None).expect_err("a truncated image must be refused");
        assert_eq!(inspected.to_string(), expected);
    }
}

#[test]
fn a_multi_scan_sequential_jpeg_is_refused_by_inspect_and_every_raster_target() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("scans.jpg");
    std::fs::write(&input, multi_scan_fixtures::subsampled()).unwrap();
    let inspected = inspect(&input, None).unwrap_err().to_string();
    assert!(
        inspected.contains("a multi-scan sequential JPEG is not supported"),
        "{inspected}"
    );
    for (to, name) in [
        (OutputFormat::Png, "out.png"),
        (OutputFormat::Jpeg, "out.jpg"),
        (OutputFormat::Webp, "out.webp"),
        (OutputFormat::Tiff, "out.tiff"),
        (OutputFormat::Bmp, "out.bmp"),
        (OutputFormat::Gif, "out.gif"),
    ] {
        let output = dir.path().join(name);
        let options = options_for(to);
        let error = convert(&input, &output, &options, |_| {}).unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("a multi-scan sequential JPEG is not supported"),
            "{text}"
        );
        assert!(!output.exists(), "{name} must not be written");
    }
}

fn unsupported_variant_jpeg(frame: u8) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8, 0xFF, frame, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0];
    bytes.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0, 0x12, 0xFF, 0xD9]);
    bytes
}

#[test]
fn an_unsupported_jpeg_variant_is_named_by_inspect_and_every_target() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("variant.jpg");
    for (frame, variant) in [
        (0xC3, "lossless (SOF3)"),
        (0xC5, "differential (SOF5)"),
        (0xC9, "arithmetic-coded (SOF9)"),
        (0xCA, "arithmetic-coded (SOF10)"),
        (0xCF, "arithmetic-coded (SOF15)"),
    ] {
        std::fs::write(&input, unsupported_variant_jpeg(frame)).unwrap();
        let mut errors = vec![inspect(&input, None).unwrap_err()];
        for (to, name) in [
            (OutputFormat::Png, "out.png"),
            (OutputFormat::Pdf, "out.pdf"),
            (OutputFormat::Jpeg, "out.jpg"),
        ] {
            let output = dir.path().join(name);
            let options = options_for(to);
            errors.push(convert(&input, &output, &options, |_| {}).unwrap_err());
            assert!(!output.exists(), "{name} must not be written");
        }
        for error in errors {
            let fields = error.fields();
            assert_eq!(error.kind(), "read-failed", "{error}");
            for field in [
                ("detailTag", "jpeg-variant-unsupported".to_string()),
                ("variant", variant.to_string()),
            ] {
                assert!(fields.contains(&field), "{error}");
            }
            let text = error.to_string();
            assert!(!text.contains("isn't valid"), "{error}");
            assert!(
                text.contains(&format!("it is a JPEG variant Iqleb can't read ({variant}); re-save it as a baseline or progressive Huffman JPEG")),
                "{error}"
            );
        }
    }
}
