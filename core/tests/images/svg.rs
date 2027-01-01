use crate::common::options::options_for;
use crate::common::{inspect, write_file};
use iqleb_core::{
    allowed_outputs, convert, convert_with_cancellation, route_maturity, ConversionCancellation,
    ConvertOptions, Family, InputFormat, IqlebError, Maturity, NoteKind, OutputFormat,
    PdfPageOptions, SvgPdfRoute,
};

pub(super) const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;

pub(super) fn square() -> String {
    format!(
        r##"<svg {NS} width="8" height="6"><rect x="0" y="0" width="4" height="6" fill="#336699"/></svg>"##
    )
}

fn png_options() -> ConvertOptions {
    options_for(OutputFormat::Png)
}

#[test]
fn svg_is_an_image_input_with_beta_routes_to_png_and_pdf() {
    let input = InputFormat::from_extension("SVG").unwrap();
    assert_eq!(input.family(), Family::Image);
    assert!(input.is_input_only());
    assert_eq!(
        allowed_outputs(input),
        [OutputFormat::Png, OutputFormat::Pdf]
    );
    for output in [OutputFormat::Png, OutputFormat::Pdf] {
        assert_eq!(route_maturity(input, output), Some(Maturity::Beta));
    }
    assert_eq!(
        route_maturity(InputFormat::Png, OutputFormat::Png),
        Some(Maturity::Stable)
    );
}

#[test]
fn svg_converts_to_a_png_with_the_declared_size_and_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let output = dir.path().join("logo.png");
    let report = convert(&input, &output, &png_options(), |_| {}).unwrap();
    assert!(report.notes.is_empty());
    let image = iqleb_image::decode_from_path(&output).unwrap();
    assert_eq!((image.width(), image.height()), (8, 6));
    let resolution = image.resolution().unwrap();
    assert_eq!((resolution.x.round(), resolution.y.round()), (96.0, 96.0));
    let (_, _, pixels) = image.to_rgba8();
    assert_eq!(pixels[..4], [0x33, 0x66, 0x99, 255]);
    assert_eq!(pixels[7 * 4..7 * 4 + 4], [0, 0, 0, 0]);
}

#[test]
fn the_same_svg_converts_to_identical_bytes_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let first = dir.path().join("a.png");
    let second = dir.path().join("b.png");
    convert(&input, &first, &png_options(), |_| {}).unwrap();
    convert(&input, &second, &png_options(), |_| {}).unwrap();
    assert_eq!(
        std::fs::read(first).unwrap(),
        std::fs::read(second).unwrap()
    );
}

#[test]
fn svg_converts_to_a_pdf_page_sized_from_its_pixels_at_ninety_six_dpi() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let output = dir.path().join("logo.pdf");
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        pdf: PdfPageOptions::default().with_svg_route(SvgPdfRoute::Image),
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    assert_eq!(report.document.unwrap().pages, Some(1));
    let pdf = std::fs::read(&output).unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/MediaBox [0 0 6 4.5]"), "{text}");
    assert!(text.contains("/Subtype /Image") || text.contains("/Subtype/Image"));
    assert!(!text.contains(" re\n") && !text.contains(" l\n"));
}

#[test]
fn a_pdf_from_an_svg_reports_what_was_dropped_and_can_refuse_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "live.svg",
        format!(
            r##"<svg {NS} width="4" height="4"><script>x()</script><rect width="4" height="4"/></svg>"##
        ),
    );
    let output = dir.path().join("live.pdf");
    let options = options_for(OutputFormat::Pdf);
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.note_details[0].kind, NoteKind::SvgFeaturesIgnored);
    let strict = ConvertOptions {
        fail_on_loss: true,
        ..options
    };
    let refused = dir.path().join("strict.pdf");
    let error = convert(&input, &refused, &strict, |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::FidelityLoss { .. }), "{error}");
    assert!(!refused.exists());
}

#[test]
fn an_svg_joins_other_pictures_in_a_combined_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let svg = write_file(dir.path(), "a.svg", square());
    let raster = dir.path().join("b.png");
    let mut pixels = image::RgbaImage::new(3, 3);
    pixels.fill(200);
    pixels.save(&raster).unwrap();
    let output = dir.path().join("album.pdf");
    let options = options_for(OutputFormat::Pdf);
    let report = iqleb_core::convert_images_to_pdf(
        &[svg.clone(), raster.clone()],
        &output,
        &options,
        iqleb_core::OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();
    assert_eq!(report.document.unwrap().pages, Some(2));
}

#[test]
fn inspecting_an_svg_reports_its_rendered_size_without_a_page_count() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let info = inspect(&input);
    assert_eq!(info.family, Family::Image);
    let image = info.image.unwrap();
    assert_eq!((image.width, image.height, image.frames), (8, 6, 1));
}

#[test]
fn every_other_target_is_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    for to in OutputFormat::ALL
        .into_iter()
        .filter(|to| !matches!(to, OutputFormat::Png | OutputFormat::Pdf))
    {
        let output = dir.path().join(format!("out.{}", to.extension()));
        let options = options_for(to);
        let error = convert(&input, &output, &options, |_| {}).unwrap_err();
        assert!(
            matches!(error, IqlebError::UnsupportedConversion { .. }),
            "{to:?}: {error}"
        );
        assert!(!output.exists(), "{to:?}");
    }
}

#[test]
fn dropped_scripts_animation_and_foreign_content_are_reported_and_can_be_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "live.svg",
        format!(
            r##"<svg {NS} width="4" height="4"><script>alert(1)</script><rect width="4" height="4"><set attributeName="fill" to="red"/></rect><foreignObject width="4" height="4"/></svg>"##
        ),
    );
    let output = dir.path().join("live.png");
    let report = convert(&input, &output, &png_options(), |_| {}).unwrap();
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(report.notes[0].contains("scripts and event handlers"));
    assert!(report.notes[0].contains("animation"));
    assert!(report.notes[0].contains("foreignObject"));
    assert_eq!(report.note_details[0].kind, NoteKind::SvgFeaturesIgnored);
    assert!(NoteKind::SvgFeaturesIgnored.is_loss());

    let strict = dir.path().join("strict.png");
    let options = ConvertOptions {
        fail_on_loss: true,
        ..png_options()
    };
    let error = convert(&input, &strict, &options, |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::FidelityLoss { .. }), "{error}");
    assert!(!strict.exists());
}

#[test]
fn a_refused_svg_leaves_the_existing_destination_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let output = write_file(dir.path(), "logo.png", b"keep me");
    for (name, body) in [
        (
            "text.svg",
            format!(r#"<svg {NS} width="4" height="4"><text>x</text></svg>"#),
        ),
        ("sizeless.svg", format!(r#"<svg {NS}/>"#)),
        ("broken.svg", format!(r#"<svg {NS} width="4" height="4">"#)),
        (
            "huge.svg",
            format!(r#"<svg {NS} width="1000000" height="4"/>"#),
        ),
    ] {
        let input = write_file(dir.path(), name, body);
        let error = convert(&input, &output, &png_options(), |_| {}).unwrap_err();
        assert!(!error.to_string().is_empty(), "{name}");
        assert_eq!(std::fs::read(&output).unwrap(), b"keep me", "{name}");
    }
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".tmp") || name.starts_with('.'))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn a_cancelled_svg_conversion_never_commits() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let output = write_file(dir.path(), "logo.png", b"keep me");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = convert_with_cancellation(&input, &output, &png_options(), &cancellation, |_| {})
        .unwrap_err();
    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
}

#[test]
fn an_unreadable_svg_name_does_not_create_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("never.png");
    let error = convert(
        &dir.path().join("absent.svg"),
        &output,
        &png_options(),
        |_| {},
    )
    .unwrap_err();
    assert!(!error.to_string().is_empty());
    assert!(!output.exists());
}
