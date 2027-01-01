mod support {
    pub mod declared_tiff;
    pub mod gif_fixtures;
    pub mod limit_message;
}

use std::path::PathBuf;

use iqleb_image::{
    decode_frame, decode_from_path, frame_count, frame_decode_concurrency, inspect_summary,
    ColorType,
};
use support::declared_tiff::{declared_tiff, Declared};
use support::gif_fixtures::one_pixel_frame;
use support::limit_message::limit_message;

fn write(name: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

#[test]
fn a_gif_canvas_over_the_floor_is_refused_with_its_size_the_limit_and_the_remedy() {
    let (_dir, path) = write("wide.gif", &one_pixel_frame(8200, 8200));
    let (max_alloc, message) = limit_message(decode_frame(&path, 0).unwrap_err());
    assert_eq!(max_alloc, "512.0 MiB");
    assert_eq!(
        message,
        "decoding it needs 513.0 MiB of working memory, above the 512.0 MiB limit; \
         IQLEB_MEMORY_BUDGET_MB=1540 or more would allow it"
    );
}

#[test]
fn inspect_still_reports_a_gif_the_decoder_limit_refuses() {
    let (_dir, path) = write("wide.gif", &one_pixel_frame(8200, 8200));
    assert!(decode_from_path(&path).is_err());
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!((summary.width, summary.height), (8200, 8200));
    assert_eq!(summary.color_type, ColorType::Rgba8);
}

#[test]
fn inspect_still_reports_a_tiff_the_decoder_limit_refuses() {
    let declared = Declared {
        width: 14_000,
        height: 14_000,
        bits: 8,
        samples: 3,
        rows_per_strip: 14_000,
        byte_count: 16,
        ..Declared::default()
    };
    let (_dir, path) = write("big.tif", &declared_tiff(&declared, &[0; 16]));
    let (max_alloc, message) = limit_message(decode_from_path(&path).unwrap_err());
    assert_eq!(max_alloc, "512.0 MiB");
    assert!(
        message.starts_with("decoding this page needs 560.8 MiB of working memory"),
        "{message}"
    );
    assert!(
        message.ends_with("IQLEB_MEMORY_BUDGET_MB=1683 or more would allow it"),
        "{message}"
    );
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!((summary.width, summary.height), (14_000, 14_000));
    assert_eq!(summary.color_type, ColorType::Rgb8);
}

#[test]
fn inspect_reports_each_declared_tiff_colour_like_the_decode_does() {
    for (bits, samples, colour) in [
        (8, 1, ColorType::L8),
        (16, 1, ColorType::L16),
        (8, 3, ColorType::Rgb8),
        (16, 3, ColorType::Rgb16),
    ] {
        let declared = Declared {
            width: 2,
            height: 2,
            bits,
            samples,
            rows_per_strip: 2,
            byte_count: 4 * u32::from(samples) * u32::from(bits / 8),
            ..Declared::default()
        };
        let data = vec![7u8; declared.byte_count as usize];
        let (_dir, path) = write("small.tif", &declared_tiff(&declared, &data));
        let decoded = decode_from_path(&path).unwrap();
        assert_eq!(decoded.color_type(), colour);
        assert_eq!(inspect_summary(&path, None).unwrap().color_type, colour);
    }
}

#[test]
fn without_a_budget_source_a_frame_fan_out_is_unbounded() {
    let (_dir, path) = write("small.gif", &one_pixel_frame(10, 10));
    assert_eq!(frame_decode_concurrency(&path), usize::MAX);
}

#[test]
fn a_canvas_past_the_header_estimate_of_the_floor_names_its_full_need() {
    let (_dir, path) = write("huge.gif", &one_pixel_frame(12_000, 12_000));
    let expected = "decoding it needs 1098.6 MiB of working memory, above the 512.0 MiB limit; \
                    no setting raises it above 1.0 GiB, so only a smaller image fits";
    assert_eq!(
        limit_message(decode_frame(&path, 0).unwrap_err()).1,
        expected
    );
    assert_eq!(limit_message(frame_count(&path).unwrap_err()).1, expected);
    let summary = inspect_summary(&path, None).unwrap();
    assert_eq!(
        (summary.width, summary.height, summary.frames),
        (12_000, 12_000, 1)
    );
}

#[test]
fn a_declared_strip_is_counted_at_the_bytes_of_the_decoded_sample_and_its_samples() {
    let message = |bits: u16, samples: u16, tiled: bool| {
        let declared = Declared {
            width: 14_000,
            height: 14_000,
            bits,
            samples,
            rows_per_strip: 14_000,
            byte_count: 4_000_000_000,
            tiled,
            ..Declared::default()
        };
        let (_dir, path) = write("lying.tif", &declared_tiff(&declared, &[0; 16]));
        limit_message(decode_from_path(&path).unwrap_err()).1
    };
    let tail = "; no setting raises it above 1.0 GiB, so only a smaller image fits";
    let restrip =
        "; no setting raises it above 1.0 GiB, but re-saving it in strips of a few rows would fit";
    assert_eq!(
        message(1, 1, false),
        format!("decoding this page needs 4001.6 MiB of working memory, above the 512.0 MiB limit{restrip}")
    );
    assert_eq!(
        message(8, 4, false),
        format!("decoding this page needs 4562.4 MiB of working memory, above the 512.0 MiB limit{tail}")
    );
    assert_eq!(message(8, 4, true), message(8, 4, false));
}
