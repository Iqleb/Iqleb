use super::svg::{square, NS};
use crate::common::write_file;
use iqleb_core::{
    convert, convert_images_to_pdf, ConversionCancellation, ConvertOptions, ImageOptions,
    IqlebError, OnExisting, OutputFormat, PdfPageOptions, SvgPdfRoute, SvgSize,
};

fn sized(to: OutputFormat, size: &str) -> ConvertOptions {
    ConvertOptions {
        to,
        pdf: PdfPageOptions::default().with_svg_route(SvgPdfRoute::Image),
        image: ImageOptions::default().with_svg_size(Some(SvgSize::parse(size).unwrap())),
        ..Default::default()
    }
}

fn pdf_text(path: &std::path::Path) -> String {
    String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned()
}

#[test]
fn a_png_is_drawn_at_the_scale_with_the_dpi_following_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let output = dir.path().join("logo.png");
    convert(&input, &output, &sized(OutputFormat::Png, "2x"), |_| {}).unwrap();
    let image = iqleb_image::decode_from_path(&output).unwrap();
    assert_eq!((image.width(), image.height()), (16, 12));
    let resolution = image.resolution().unwrap();
    assert_eq!((resolution.x.round(), resolution.y.round()), (192.0, 192.0));
    let (_, _, pixels) = image.to_rgba8();
    assert_eq!(pixels[7 * 4..7 * 4 + 4], [0x33, 0x66, 0x99, 255]);
    assert_eq!(pixels[8 * 4..8 * 4 + 4], [0, 0, 0, 0]);
}

#[test]
fn a_target_width_is_drawn_at_that_width() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let output = dir.path().join("logo.png");
    convert(&input, &output, &sized(OutputFormat::Png, "40w"), |_| {}).unwrap();
    let image = iqleb_image::decode_from_path(&output).unwrap();
    assert_eq!((image.width(), image.height()), (40, 30));
    assert_eq!(image.resolution().unwrap().x.round(), 480.0);
}

#[test]
fn the_same_file_and_size_write_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let (first, second) = (dir.path().join("a.png"), dir.path().join("b.png"));
    for output in [&first, &second] {
        convert(&input, output, &sized(OutputFormat::Png, "3x"), |_| {}).unwrap();
    }
    assert_eq!(
        std::fs::read(first).unwrap(),
        std::fs::read(second).unwrap()
    );
}

#[test]
fn a_pdf_page_keeps_the_svg_size_while_the_picture_has_more_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let output = dir.path().join("logo.pdf");
    convert(&input, &output, &sized(OutputFormat::Pdf, "2x"), |_| {}).unwrap();
    let text = pdf_text(&output);
    assert!(text.contains("/MediaBox [0 0 6 4.5]"), "{text}");
    assert!(
        text.contains("/Width 16") && text.contains("/Height 12"),
        "{text}"
    );
}

#[test]
fn a4_and_letter_pages_place_the_scaled_picture_exactly_as_the_unscaled_one() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    for page in [iqleb_core::PdfPageSize::A4, iqleb_core::PdfPageSize::Letter] {
        let mut texts = Vec::new();
        for size in ["1x", "4x"] {
            let output = dir.path().join(format!("{page:?}-{size}.pdf"));
            let options = ConvertOptions {
                pdf: iqleb_core::PdfPageOptions::new(page, 0)
                    .unwrap()
                    .with_svg_route(SvgPdfRoute::Image),
                ..sized(OutputFormat::Pdf, size)
            };
            convert(&input, &output, &options, |_| {}).unwrap();
            texts.push(pdf_text(&output));
        }
        let boxes: Vec<_> = texts
            .iter()
            .map(|text| {
                text.lines()
                    .find(|l| l.contains("/MediaBox"))
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(boxes[0], boxes[1]);
        assert!(texts[0].contains("/Width 8 ") && texts[1].contains("/Width 32 "));
    }
}

#[test]
fn an_input_that_is_not_an_svg_is_refused_and_the_destination_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("pixel.png");
    image::RgbaImage::new(2, 2).save(&input).unwrap();
    let output = write_file(dir.path(), "out.jpg", b"keep me");
    let error = convert(&input, &output, &sized(OutputFormat::Jpeg, "2x"), |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::ReadFailed { .. }), "{error:?}");
    assert!(
        error.to_string().contains("applies only to SVG input"),
        "{error}"
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
}

#[test]
fn a_table_is_refused_too() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a,b\n1,2\n");
    let output = dir.path().join("t.parquet");
    let error = convert(&input, &output, &sized(OutputFormat::Parquet, "2x"), |_| {}).unwrap_err();
    assert!(
        error.to_string().contains("applies only to SVG input"),
        "{error}"
    );
    assert!(!output.exists());
}

#[test]
fn a_combined_pdf_refuses_a_raster_among_the_inputs_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let svg = write_file(dir.path(), "a.svg", square());
    let raster = dir.path().join("b.png");
    image::RgbaImage::new(3, 3).save(&raster).unwrap();
    let output = dir.path().join("album.pdf");
    let error = convert_images_to_pdf(
        &[svg, raster],
        &output,
        &sized(OutputFormat::Pdf, "2x"),
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("applies only to SVG input"),
        "{error}"
    );
    assert!(!output.exists());
}

#[test]
fn a_combined_pdf_of_svgs_draws_each_at_the_scale() {
    let dir = tempfile::tempdir().unwrap();
    let first = write_file(dir.path(), "a.svg", square());
    let second = write_file(dir.path(), "b.svg", square());
    let output = dir.path().join("album.pdf");
    convert_images_to_pdf(
        &[first, second],
        &output,
        &sized(OutputFormat::Pdf, "2x"),
        OnExisting::Replace,
        &ConversionCancellation::new(),
        |_| {},
    )
    .unwrap();
    let text = pdf_text(&output);
    assert!(
        text.matches("/Width 16").count() >= 2 && !text.contains("/Width 8 "),
        "{text}"
    );
}

#[test]
fn a_scaled_size_over_the_limit_needs_more_memory_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "big.svg",
        format!(r#"<svg {NS} width="8192" height="8192"/>"#),
    );
    let output = write_file(dir.path(), "big.png", b"keep me");
    let error = convert(&input, &output, &sized(OutputFormat::Png, "4x"), |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::NeedsMemory { .. }), "{error:?}");
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
}

#[test]
fn the_default_vector_pdf_keeps_its_page_and_stays_vector_with_a_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "logo.svg", square());
    let output = dir.path().join("logo.pdf");
    let options = ConvertOptions {
        to: OutputFormat::Pdf,
        image: ImageOptions::default().with_svg_size(Some(SvgSize::parse("4x").unwrap())),
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    let text = pdf_text(&output);
    assert!(text.contains("/MediaBox [0 0 6 4.5]"), "{text}");
    assert!(!text.contains("/Subtype /Image"), "{text}");
    assert_eq!(
        report.document.unwrap().fidelity,
        iqleb_core::DocumentConversionFidelity::VectorPages
    );
}
