use crate::common::options::options_for as to;
use std::path::{Path, PathBuf};

use crate::common::inspect;
use iqleb_core::{
    allowed_outputs, convert, convert_images_to_icon, ConversionCancellation, ConvertOptions,
    Family, InputFormat, IqlebError, OnExisting, OutputFormat, SheetSelector,
};

#[path = "../../../iqleb-image/tests/support/icon_fixtures.rs"]
mod fixtures;

const RASTER_EXTENSIONS: [&str; 13] = [
    "png", "jpg", "bmp", "tiff", "webp", "gif", "tga", "pbm", "pgm", "ppm", "pnm", "pam", "qoi",
];

fn write_png(dir: &Path, name: &str, side: u32) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(
        &path,
        fixtures::png(side, side, &fixtures::gradient(side, side)),
    )
    .unwrap();
    path
}

fn pixels(path: &Path) -> Vec<u8> {
    iqleb_image::decode_from_path(path).unwrap().to_rgba8().2
}

#[test]
fn every_raster_and_both_icon_formats_offer_ico_and_icns() {
    for extension in RASTER_EXTENSIONS.into_iter().chain(["ico", "icns"]) {
        let input = InputFormat::from_extension(extension).unwrap();
        assert_eq!(input.family(), Family::Image, ".{extension}");
        for output in [OutputFormat::Ico, OutputFormat::Icns] {
            assert!(allowed_outputs(input).contains(&output), ".{extension}");
        }
        assert!(
            allowed_outputs(input).contains(&OutputFormat::Png),
            ".{extension}"
        );
    }
    assert_eq!(OutputFormat::from_extension("ICO"), Some(OutputFormat::Ico));
    assert_eq!(
        OutputFormat::from_extension("icns"),
        Some(OutputFormat::Icns)
    );
    assert_eq!(OutputFormat::Ico.family(), Family::Image);
    assert_eq!(OutputFormat::Icns.token(), "icns");
}

#[test]
fn a_256_pixel_picture_converts_to_both_icons_and_back_with_exact_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_png(dir.path(), "source.png", 256);
    for format in [OutputFormat::Ico, OutputFormat::Icns] {
        let made = dir.path().join(format!("made.{}", format.extension()));
        convert(&source, &made, &to(format), |_| {}).unwrap();
        assert_eq!(pixels(&made), pixels(&source), "{format}");
        let info = inspect(&made);
        assert_eq!(info.family, Family::Image);
        let image = info.image.as_ref().unwrap();
        assert_eq!((image.width, image.height), (256, 256));
    }
}

#[test]
fn a_300_pixel_picture_is_refused_naming_the_sizes_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_png(dir.path(), "big.png", 300);
    for format in [OutputFormat::Ico, OutputFormat::Icns] {
        let made = dir.path().join(format!("made.{}", format.extension()));
        let error = convert(&source, &made, &to(format), |_| {}).unwrap_err();
        let text = error.to_string();
        assert!(text.contains("300×300 px"), "{text}");
        assert!(text.contains("doesn't resize"), "{text}");
        assert!(
            text.contains("1 to 256 px") || text.contains("16×16, 32×32, 64×64"),
            "{text}"
        );
        assert!(!made.exists());
    }
}

fn three_size_icon(dir: &Path, format: OutputFormat) -> PathBuf {
    let inputs = [32, 16, 64].map(|side| write_png(dir, &format!("s{side}.png"), side));
    let made = dir.join(format!("set.{}", format.extension()));
    convert_images_to_icon(
        &inputs,
        &made,
        &to(format),
        OnExisting::Replace,
        &ConversionCancellation::default(),
        |_| {},
    )
    .unwrap();
    made
}

#[test]
fn a_page_picks_one_entry_and_the_default_keeps_the_first_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for format in [OutputFormat::Ico, OutputFormat::Icns] {
        let set = three_size_icon(dir.path(), format);
        assert_eq!(iqleb_core::frame_count(&set).unwrap(), 3);
        for (index, side) in [(0usize, 16u32), (1, 32), (2, 64)] {
            let made = dir.path().join(format!("page-{index}.png"));
            let options = ConvertOptions {
                to: OutputFormat::Png,
                sheet: Some(SheetSelector::Index(index)),
                ..Default::default()
            };
            convert(&set, &made, &options, |_| {}).unwrap();
            assert_eq!(
                pixels(&made),
                fixtures::flat(&fixtures::gradient(side, side))
            );
        }
        let first = dir.path().join("first.png");
        let report = convert(&set, &first, &to(OutputFormat::Png), |_| {}).unwrap();
        assert_eq!(report.notes.len(), 1, "{format}");
        assert!(report.notes[0].contains("3 frames"));
        let missing = ConvertOptions {
            to: OutputFormat::Png,
            sheet: Some(SheetSelector::Index(3)),
            ..Default::default()
        };
        assert!(matches!(
            convert(&set, &first, &missing, |_| {}),
            Err(IqlebError::FrameIndexOutOfRange {
                index: 3,
                count: 3,
                ..
            })
        ));
    }
}

#[test]
fn combined_sizes_are_stored_smallest_first_whatever_order_they_are_given() {
    let dir = tempfile::tempdir().unwrap();
    for format in [OutputFormat::Ico, OutputFormat::Icns] {
        let made = three_size_icon(dir.path(), format);
        let mut sides = Vec::new();
        iqleb_image::decode_frames(&made, |frame| {
            let frame = frame.unwrap();
            sides.push(frame.width());
            assert_eq!(
                frame.to_rgba8().2,
                fixtures::flat(&fixtures::gradient(frame.width(), frame.width()))
            );
            true
        })
        .unwrap();
        assert_eq!(sides, vec![16, 32, 64], "{format}");
    }
}

#[test]
fn combining_refuses_a_bad_size_a_repeat_and_a_non_picture_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let small = write_png(dir.path(), "small.png", 16);
    let big = write_png(dir.path(), "big.png", 300);
    let twin = write_png(dir.path(), "twin.png", 16);
    let text = dir.path().join("notes.csv");
    std::fs::write(&text, "a,b\n1,2\n").unwrap();
    let made = dir.path().join("set.ico");
    let run = |inputs: &[PathBuf]| {
        convert_images_to_icon(
            inputs,
            &made,
            &to(OutputFormat::Ico),
            OnExisting::Replace,
            &ConversionCancellation::default(),
            |_| {},
        )
    };
    let error = run(&[small.clone(), big]).unwrap_err().to_string();
    assert!(
        error.contains("big.png") && error.contains("300×300 px"),
        "{error}"
    );
    let error = run(&[small.clone(), twin]).unwrap_err().to_string();
    assert!(error.contains("both 16×16 px"), "{error}");
    assert!(matches!(
        run(&[small.clone(), text]),
        Err(IqlebError::UnsupportedConversion { .. })
    ));
    assert!(matches!(run(&[]), Err(IqlebError::WriteFailed { .. })));
    assert!(!made.exists());
}

#[test]
fn combining_honours_skip_existing_and_a_cancelled_run() {
    let dir = tempfile::tempdir().unwrap();
    let small = write_png(dir.path(), "small.png", 16);
    let made = dir.path().join("set.ico");
    std::fs::write(&made, b"keep me").unwrap();
    let preserved = convert_images_to_icon(
        std::slice::from_ref(&small),
        &made,
        &to(OutputFormat::Ico),
        OnExisting::Preserve,
        &ConversionCancellation::default(),
        |_| {},
    );
    assert!(preserved.is_err());
    assert_eq!(std::fs::read(&made).unwrap(), b"keep me");
    let cancellation = ConversionCancellation::default();
    cancellation.cancel();
    let gone = dir.path().join("gone.ico");
    let cancelled = convert_images_to_icon(
        &[small],
        &gone,
        &to(OutputFormat::Ico),
        OnExisting::Replace,
        &cancellation,
        |_| {},
    );
    assert!(cancelled.is_err());
    assert!(!gone.exists());
}

#[test]
fn icon_entries_keep_alpha_and_decode_through_every_other_picture_format() {
    let dir = tempfile::tempdir().unwrap();
    let source = write_png(dir.path(), "source.png", 64);
    let ico = dir.path().join("source.ico");
    convert(&source, &ico, &to(OutputFormat::Ico), |_| {}).unwrap();
    for format in [
        OutputFormat::Tiff,
        OutputFormat::Webp,
        OutputFormat::Bmp,
        OutputFormat::Qoi,
        OutputFormat::Icns,
    ] {
        let made = dir.path().join(format!("from-ico.{}", format.extension()));
        convert(&ico, &made, &to(format), |_| {}).unwrap();
        assert_eq!(pixels(&made), pixels(&source), "{format}");
    }
}
