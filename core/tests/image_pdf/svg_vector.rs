use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, convert_images_to_pdf, ConversionCancellation, ConvertOptions,
    DocumentConversionFidelity, IqlebError, NoteKind, OnExisting, PdfPageOptions, PdfPageSize,
    SvgPdfRoute,
};

use super::support::images::*;
use super::support::pdf_reader::*;
use super::support::*;

const NS: &str = r#"xmlns="http://www.w3.org/2000/svg""#;
const BLUR: &str = r##"<filter id="f"><feGaussianBlur stdDeviation="1"/></filter>"##;

fn svg(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(
        &path,
        format!(r##"<svg {NS} width="8" height="6">{body}</svg>"##),
    )
    .unwrap();
    path
}

fn options(route: SvgPdfRoute) -> ConvertOptions {
    ConvertOptions {
        pdf: PdfPageOptions::default().with_svg_route(route),
        ..pdf_options()
    }
}

fn page_text(pdf: &Parsed) -> Vec<(String, String)> {
    let (_, kids) = pdf.kids();
    kids.into_iter()
        .map(|kid| {
            let page = pdf.dictionary(kid);
            let content = String::from_utf8(pdf.stream(reference(&page, "/Contents"))).unwrap();
            (page, content)
        })
        .collect()
}

fn objects(pdf: &Parsed) -> String {
    String::from_utf8_lossy(&pdf.bytes).into_owned()
}

#[test]
fn an_svg_becomes_a_vector_page_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(
        dir.path(),
        "logo.svg",
        r##"<rect width="4" height="6" fill="#336699"/>"##,
    );
    let output = dir.path().join("logo.pdf");
    let report = convert_to_pdf(&input, &output, &pdf_options());
    let document = report.document.unwrap();
    assert_eq!(document.pages, Some(1));
    assert_eq!(document.fidelity, DocumentConversionFidelity::VectorPages);
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let pdf = Parsed::read(&output);
    let pages = page_text(&pdf);
    close(
        &numbers(&pages[0].0[pages[0].0.find("/MediaBox [").unwrap() + 10..][..20]),
        &[0.0, 0.0, 6.0, 4.5],
    );
    assert_eq!(pages[0].1, "q 0.75 0 0 0.75 0 0 cm /Pic Do Q");
    let form = reference(&pages[0].0, "/Pic");
    let dictionary = pdf.dictionary(form);
    assert!(dictionary.contains("/Subtype /Form") && dictionary.contains("/BBox [0 0 8 6]"));
    let drawing = String::from_utf8(pdf.stream(form)).unwrap();
    assert!(
        drawing.contains("0.2 0.4 0.6 rg") && drawing.contains("h\nf\n"),
        "{drawing}"
    );
    assert!(!objects(&pdf).contains("/Subtype /Image"));
}

#[test]
fn the_image_route_stays_selectable_and_is_never_called_vector() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(dir.path(), "logo.svg", r#"<rect width="4" height="6"/>"#);
    let output = dir.path().join("logo.pdf");
    let report = convert_to_pdf(&input, &output, &options(SvgPdfRoute::Image));
    assert_eq!(
        report.document.unwrap().fidelity,
        DocumentConversionFidelity::ImagePages
    );
    let pdf = Parsed::read(&output);
    assert_eq!(pdf.pages().len(), 1);
    assert!(objects(&pdf).contains("/Subtype /Image"));
    assert!(!objects(&pdf).contains("/Subtype /Form"));
}

#[test]
fn both_routes_give_the_same_page_for_every_size_and_margin() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(dir.path(), "logo.svg", r#"<rect width="4" height="6"/>"#);
    for size in PdfPageSize::ALL {
        for margin in [0, 12] {
            let pages: Vec<String> = [SvgPdfRoute::Vector, SvgPdfRoute::Image]
                .into_iter()
                .map(|route| {
                    let output = dir.path().join(format!("{size:?}{margin}{route:?}.pdf"));
                    let options = ConvertOptions {
                        pdf: PdfPageOptions::new(size, margin)
                            .unwrap()
                            .with_svg_route(route),
                        ..pdf_options()
                    };
                    convert_to_pdf(&input, &output, &options);
                    let pdf = Parsed::read(&output);
                    let page = page_text(&pdf).remove(0);
                    let media = page.0[page.0.find("/MediaBox").unwrap()..].to_string();
                    media[..media.find(']').unwrap()].to_string()
                })
                .collect();
            assert_eq!(pages[0], pages[1], "{size:?} {margin}");
        }
    }
}

#[test]
fn the_vector_form_lands_on_the_rectangle_the_image_would_cover() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(dir.path(), "logo.svg", r#"<rect width="4" height="6"/>"#);
    let place = |route| {
        let output = dir.path().join(format!("{route:?}.pdf"));
        let options = ConvertOptions {
            pdf: PdfPageOptions::new(PdfPageSize::A4, 10)
                .unwrap()
                .with_svg_route(route),
            ..pdf_options()
        };
        convert_to_pdf(&input, &output, &options);
        let pdf = Parsed::read(&output);
        numbers(&page_text(&pdf).remove(0).1)
    };
    let vector = place(SvgPdfRoute::Vector);
    let image = place(SvgPdfRoute::Image);
    let (scale, x, y) = (vector[0], vector[4], vector[5]);
    close(&[image[4], image[5]], &[x, y]);
    assert!(
        (image[0] - 8.0 * scale).abs() < 0.01,
        "{image:?} {vector:?}"
    );
    assert!(
        (image[3] - 6.0 * scale).abs() < 0.01,
        "{image:?} {vector:?}"
    );
}

#[test]
fn a_part_pdf_cannot_draw_is_a_picture_in_place_with_a_note_that_is_not_a_loss() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(
        dir.path(),
        "soft.svg",
        &format!(
            r##"{BLUR}<rect x="1" y="1" width="3" height="3" filter="url(#f)"/><rect x="5" y="2" width="2" height="2"/>"##
        ),
    );
    let output = dir.path().join("soft.pdf");
    let strict = ConvertOptions {
        fail_on_loss: true,
        ..pdf_options()
    };
    let report = convert_to_pdf(&input, &output, &strict);
    assert_eq!(
        report.document.unwrap().fidelity,
        DocumentConversionFidelity::VectorPages
    );
    assert_eq!(report.note_details.len(), 1);
    let note = &report.note_details[0];
    assert_eq!(note.kind, NoteKind::SvgRasterisedInPlace);
    assert!(!note.kind.is_loss());
    assert_eq!((note.count, note.key.as_deref()), (Some(1), Some("filter")));
    assert!(report.notes[0].contains("filters"), "{:?}", report.notes);
    let pdf = Parsed::read(&output);
    assert!(objects(&pdf).contains("/Subtype /Image"));
}

#[test]
fn a_page_that_is_only_pictures_in_place_is_reported_as_image_pages() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(
        dir.path(),
        "soft.svg",
        &format!(r##"{BLUR}<rect width="8" height="6" filter="url(#f)"/>"##),
    );
    let output = dir.path().join("soft.pdf");
    let report = convert_to_pdf(&input, &output, &pdf_options());
    assert_eq!(
        report.document.unwrap().fidelity,
        DocumentConversionFidelity::ImagePages
    );
    assert_eq!(report.note_details[0].kind, NoteKind::SvgRasterisedInPlace);
}

#[test]
fn a_blend_mode_pdf_has_no_name_for_draws_the_file_as_one_picture_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(
        dir.path(),
        "blend.svg",
        r##"<rect width="8" height="6"/><rect width="8" height="6" fill="#fff" style="mix-blend-mode:plus-lighter"/>"##,
    );
    let output = dir.path().join("blend.pdf");
    let report = convert_to_pdf(&input, &output, &pdf_options());
    assert_eq!(
        report.document.unwrap().fidelity,
        DocumentConversionFidelity::ImagePages
    );
    let note = &report.note_details[0];
    assert_eq!(note.kind, NoteKind::SvgRasterisedInPlace);
    assert_eq!(note.key.as_deref(), Some("picture"));
    assert!(
        report.notes[0].contains("one picture"),
        "{:?}",
        report.notes
    );
    let pdf = Parsed::read(&output);
    assert_eq!(pdf.pages().len(), 1);
}

#[test]
fn dropped_features_are_still_a_loss_the_vector_route_reports_and_can_refuse() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(
        dir.path(),
        "live.svg",
        r#"<script>x()</script><rect width="8" height="6"/>"#,
    );
    let output = dir.path().join("live.pdf");
    let report = convert_to_pdf(&input, &output, &pdf_options());
    assert_eq!(report.note_details[0].kind, NoteKind::SvgFeaturesIgnored);
    let strict = ConvertOptions {
        fail_on_loss: true,
        ..pdf_options()
    };
    let refused = dir.path().join("strict.pdf");
    let error = convert(&input, &refused, &strict, |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::FidelityLoss { .. }), "{error}");
    assert!(!refused.exists());
}

#[test]
fn svgs_and_pictures_share_one_pdf_and_the_report_names_the_mix() {
    let dir = tempfile::tempdir().unwrap();
    let drawing = svg(dir.path(), "a.svg", r#"<rect width="8" height="6"/>"#);
    let photo = write(
        dir.path(),
        "b.png",
        &encoded(&gradient(4, 4), image::ImageFormat::Png),
    );
    let other = svg(dir.path(), "c.svg", r#"<circle cx="3" cy="3" r="2"/>"#);
    let combine = |inputs: &[PathBuf], name: &str| {
        let output = dir.path().join(name);
        let report = convert_images_to_pdf(
            inputs,
            &output,
            &pdf_options(),
            OnExisting::Replace,
            &ConversionCancellation::new(),
            |_| {},
        )
        .unwrap();
        (report.document.unwrap(), Parsed::read(&output))
    };
    let (mixed, pdf) = combine(
        &[drawing.clone(), photo.clone(), other.clone()],
        "mixed.pdf",
    );
    assert_eq!(
        mixed.fidelity,
        DocumentConversionFidelity::VectorAndImagePages
    );
    assert_eq!(mixed.pages, Some(3));
    let pages = page_text(&pdf);
    assert!(pages[0].1.ends_with("/Pic Do Q"));
    assert!(pages[1].1.ends_with("/Im0 Do Q"));
    assert!(pages[2].1.ends_with("/Pic Do Q"));
    let (vectors, _) = combine(&[drawing, other], "vectors.pdf");
    assert_eq!(vectors.fidelity, DocumentConversionFidelity::VectorPages);
    let (images, _) = combine(&[photo], "images.pdf");
    assert_eq!(images.fidelity, DocumentConversionFidelity::ImagePages);
}

#[test]
fn the_same_svg_gives_identical_pdf_bytes_every_time() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(
        dir.path(),
        "rich.svg",
        &format!(
            r##"{BLUR}<linearGradient id="l"><stop offset="0" stop-color="#f00"/><stop offset="1" stop-color="#00f"/></linearGradient><g opacity=".5"><rect width="4" height="6" fill="url(#l)"/></g><rect x="4" width="3" height="3" filter="url(#f)"/>"##
        ),
    );
    let bytes: Vec<Vec<u8>> = (0..2)
        .map(|run| {
            let output = dir.path().join(format!("rich{run}.pdf"));
            convert_to_pdf(&input, &output, &pdf_options());
            std::fs::read(output).unwrap()
        })
        .collect();
    assert_eq!(bytes[0], bytes[1]);
}

#[test]
fn what_the_png_route_refuses_the_vector_route_refuses_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    for (index, body) in [
        r#"<text x="1" y="5">hi</text>"#,
        r#"<image width="4" height="4" href="data:image/png;base64,iVBORw0KGgo="/>"#,
        r#"<rect width="4" height="4" fill="url(https://example.com/x)"/>"#,
    ]
    .into_iter()
    .enumerate()
    {
        let input = svg(dir.path(), &format!("bad{index}.svg"), body);
        let output = dir.path().join(format!("bad{index}.pdf"));
        let error = convert(&input, &output, &pdf_options(), |_| {}).unwrap_err();
        assert!(
            matches!(error, IqlebError::ReadFailed { .. }),
            "{body}: {error}"
        );
        assert!(!output.exists(), "{body}");
    }
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn a_cancelled_conversion_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(dir.path(), "a.svg", r#"<rect width="8" height="6"/>"#);
    let output = dir.path().join("a.pdf");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let error = convert_images_to_pdf(
        &[input],
        &output,
        &pdf_options(),
        OnExisting::Replace,
        &cancellation,
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(error, IqlebError::Cancelled { .. }), "{error}");
    assert!(!output.exists());
    assert!(leftovers(dir.path()).is_empty());
}

#[test]
fn huge_coordinates_never_reach_the_content_stream_as_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let input = svg(
        dir.path(),
        "huge.svg",
        r##"<path d="M0 0 L1020000 0 L0 4 Z" fill="#000"/><g transform="translate(1020000 0)"><rect width="4" height="4"/></g>"##,
    );
    let output = dir.path().join("huge.pdf");
    let report = convert_to_pdf(&input, &output, &pdf_options());
    assert_eq!(report.note_details[0].key.as_deref(), Some("range"));
    let pdf = Parsed::read(&output);
    let (_, kids) = pdf.kids();
    assert_eq!(kids.len(), 1);
    let text = objects(&pdf);
    assert!(!text.contains("e+") && !text.contains("1020000"));
}

#[test]
fn the_route_option_parses_by_token_and_rejects_anything_else() {
    for route in SvgPdfRoute::ALL {
        assert_eq!(
            route.token().to_uppercase().parse::<SvgPdfRoute>(),
            Ok(route)
        );
    }
    assert_eq!(SvgPdfRoute::default(), SvgPdfRoute::Vector);
    assert_eq!(PdfPageOptions::default().svg_route(), SvgPdfRoute::Vector);
    let error = "paths".parse::<SvgPdfRoute>().unwrap_err();
    assert_eq!(
        error.to_string(),
        "SVG to PDF route must be one of: vector, image (got 'paths')."
    );
}
