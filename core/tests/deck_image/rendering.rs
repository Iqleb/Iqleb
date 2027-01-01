use iqleb_core::{NoteKind, OutputFormat};

use super::support::{contains, convert, convert_png, deck, kinds, options};

fn dimensions(path: &std::path::Path) -> (u32, u32) {
    let image = image::open(path).unwrap();
    (image.width(), image.height())
}

#[test]
fn the_image_is_the_slide_size_at_96_pixels_per_inch_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let (output, result) = convert_png("small-slide", dir.path(), Some(0));
    result.unwrap();
    assert_eq!(dimensions(&output), (960, 540));
}

#[test]
fn the_resolution_option_scales_the_image() {
    let dir = tempfile::tempdir().unwrap();
    let mut options = options(OutputFormat::Png, Some(0));
    options.slide_dpi = Some(192);
    let (output, result) = convert(&deck("small-slide"), dir.path(), &options);
    result.unwrap();
    assert_eq!(dimensions(&output), (1920, 1080));
}

#[test]
fn png_and_jpg_carry_an_srgb_profile_and_no_transparency() {
    let dir = tempfile::tempdir().unwrap();
    let (png, result) = convert_png("small-slide", dir.path(), Some(0));
    result.unwrap();
    let png_bytes = std::fs::read(&png).unwrap();
    assert!(contains(&png_bytes, b"iCCP"));
    assert!(!image::open(&png).unwrap().color().has_alpha());
    let (jpg, result) = convert(
        &deck("small-slide"),
        dir.path(),
        &options(OutputFormat::Jpeg, Some(0)),
    );
    let report = result.unwrap();
    assert!(contains(&std::fs::read(jpg).unwrap(), b"ICC_PROFILE"));
    assert!(!kinds(&report).contains(&NoteKind::TransparencyFlattened));
    assert!(!kinds(&report).contains(&NoteKind::ColorProfileDropped));
}

#[test]
fn the_same_slide_is_written_byte_for_byte_twice() {
    let dir = tempfile::tempdir().unwrap();
    let (first, result) = convert_png("rtl-arabic", dir.path(), Some(0));
    result.unwrap();
    let first = std::fs::read(first).unwrap();
    let (second, result) = convert_png("rtl-arabic", dir.path(), Some(0));
    result.unwrap();
    assert_eq!(std::fs::read(second).unwrap(), first);
}

#[test]
fn a_chart_is_a_placeholder_and_a_loss_that_fail_on_loss_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let (output, result) = convert_png("unsupported-chart", dir.path(), Some(0));
    let report = result.unwrap();
    assert!(kinds(&report).contains(&NoteKind::SlideObjectsUnsupported));
    assert!(report
        .notes
        .iter()
        .any(|note| note.contains("chart on slide")));
    assert!(NoteKind::SlideObjectsUnsupported.is_loss());
    std::fs::remove_file(output).unwrap();
    let mut strict = options(OutputFormat::Png, Some(0));
    strict.fail_on_loss = true;
    let (refused, result) = convert(&deck("unsupported-chart"), dir.path(), &strict);
    assert!(result.is_err());
    assert!(!refused.exists());
}

#[test]
fn verification_re_reads_the_slide_image() {
    let dir = tempfile::tempdir().unwrap();
    let mut verified = options(OutputFormat::Png, Some(0));
    verified.image = verified.image.with_verify(true);
    let (_, result) = convert(&deck("small-slide"), dir.path(), &verified);
    assert!(result.unwrap().verification.is_some());
}
