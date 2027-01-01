use crate::common::options::options_for;
use std::path::Path;

use iqleb_core::{
    plan_pdf_pages, ConvertOptions, PdfPageOptions, PdfPagePlan, PdfPageSize, SheetSelector,
    MAX_PLANNED_PDF_PAGES,
};

use super::support::images::*;
use super::support::paged_tiff::{page, paged_tiff, TiffPage};
use super::support::pdf_reader::*;
use super::support::*;
use crate::images::animation_fixtures;

const POINTS_PER_MM: f64 = 72.0 / 25.4;

fn four_pages() -> [TiffPage; 4] {
    [
        TiffPage {
            dpi: Some((72, 72)),
            ..page(60, 90)
        },
        TiffPage {
            dpi: Some((72, 72)),
            ..page(900, 600)
        },
        page(8, 8),
        TiffPage {
            dpi: Some((150, 75)),
            orientation: Some(6),
            ..page(60, 90)
        },
    ]
}

fn options(size: PdfPageSize, margin_mm: u32) -> PdfPageOptions {
    PdfPageOptions::new(size, margin_mm).unwrap()
}

fn written_with(input: &Path, pdf: PdfPageOptions, sheet: Option<SheetSelector>) -> Parsed {
    let output = input.with_extension("written.pdf");
    let convert = ConvertOptions {
        pdf,
        sheet,
        ..pdf_options()
    };
    convert_to_pdf(input, &output, &convert);
    Parsed::read(&output)
}

fn assert_plan_is_what_the_writer_wrote(
    input: &Path,
    pdf: PdfPageOptions,
    sheet: Option<SheetSelector>,
) -> PdfPagePlan {
    let plan = plan_pdf_pages(input, pdf, sheet.as_ref()).unwrap();
    let pages = written_with(input, pdf, sheet).pages();
    assert_eq!(plan.total_pages, pages.len());
    assert_eq!(plan.pages.len(), pages.len());
    for (placed, written) in plan.pages.iter().zip(&pages) {
        close(
            &written.media,
            &[0.0, 0.0, placed.page_width_pt, placed.page_height_pt],
        );
        close(
            &written.matrix,
            &[
                placed.image_width_pt,
                0.0,
                0.0,
                placed.image_height_pt,
                placed.image_x_pt,
                placed.image_y_pt,
            ],
        );
    }
    plan
}

#[test]
fn every_page_of_a_tiff_is_planned_where_the_writer_puts_it() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "scan.tif", &paged_tiff(&four_pages()).0);
    for size in [PdfPageSize::A4, PdfPageSize::Letter] {
        for margin in [0, 20] {
            let plan = assert_plan_is_what_the_writer_wrote(&input, options(size, margin), None);
            let frames: Vec<usize> = plan.pages.iter().map(|placed| placed.frame).collect();
            assert_eq!(frames, [0, 1, 2, 3]);
            let sources: Vec<(u32, u32)> = plan
                .pages
                .iter()
                .map(|placed| (placed.source_width_px, placed.source_height_px))
                .collect();
            assert_eq!(sources, [(60, 90), (900, 600), (8, 8), (90, 60)]);
            assert!(plan.pages[0].page_width_pt < plan.pages[0].page_height_pt);
            assert!(plan.pages[1].page_width_pt > plan.pages[1].page_height_pt);
            assert!(plan.pages[1].scale < 1.0, "{size:?} {margin}");
            assert_eq!(plan.pages[2].scale, 1.0);
            for placed in &plan.pages {
                assert!((placed.margin_pt - f64::from(margin) * POINTS_PER_MM).abs() < 1e-9);
                assert!(placed.image_x_pt >= placed.margin_pt - 1e-9);
                assert!(placed.image_y_pt >= placed.margin_pt - 1e-9);
            }
            assert!(!plan.truncated);
        }
    }
}

#[test]
fn an_original_page_is_the_picture_plus_the_margin_at_full_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "scan.tif", &paged_tiff(&four_pages()).0);
    let natural = [(60.0, 90.0), (900.0, 600.0), (6.0, 6.0), (86.4, 28.8)];
    for margin in [0, 20] {
        let plan = assert_plan_is_what_the_writer_wrote(
            &input,
            options(PdfPageSize::Original, margin),
            None,
        );
        let edge = f64::from(margin) * POINTS_PER_MM;
        for (placed, (width, height)) in plan.pages.iter().zip(natural) {
            assert_eq!(placed.scale, 1.0);
            let found = [
                placed.image_width_pt,
                placed.image_height_pt,
                placed.page_width_pt,
                placed.page_height_pt,
                placed.image_x_pt,
                placed.image_y_pt,
            ];
            let expected = [
                width,
                height,
                width + 2.0 * edge,
                height + 2.0 * edge,
                edge,
                edge,
            ];
            close(&found, &expected);
        }
    }
}

#[test]
fn a_long_document_returns_its_first_pages_and_the_real_count() {
    let dir = tempfile::tempdir().unwrap();
    let pages = vec![page(2, 3); 100];
    let input = write(dir.path(), "long.tif", &paged_tiff(&pages).0);
    let plan = plan_pdf_pages(&input, PdfPageOptions::default(), None).unwrap();
    assert_eq!(MAX_PLANNED_PDF_PAGES, 64);
    assert_eq!(plan.pages.len(), 64);
    assert_eq!(plan.total_pages, 100);
    assert!(plan.truncated);
    assert_eq!(plan.pages[63].frame, 63);
    let json = serde_json::to_value(&plan).unwrap();
    assert_eq!(json["truncated"], true);
    assert_eq!(json["totalPages"], 100);
}

#[test]
fn a_plan_that_fits_carries_no_truncation_field_and_names_its_fields_in_camel_case() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "one.tif", &paged_tiff(&[page(4, 2)]).0);
    let plan = plan_pdf_pages(&input, PdfPageOptions::default(), None).unwrap();
    let json = serde_json::to_value(&plan).unwrap();
    assert!(json.get("truncated").is_none());
    let mut keys: Vec<&str> = json["pages"][0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "frame",
            "imageHeightPt",
            "imageWidthPt",
            "imageXPt",
            "imageYPt",
            "marginPt",
            "pageHeightPt",
            "pageWidthPt",
            "scale",
            "sourceHeightPx",
            "sourceWidthPx",
        ]
    );
}

#[test]
fn a_file_cut_after_its_headers_is_still_planned_without_its_pixels() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, pixels) = paged_tiff(&four_pages());
    let whole = write(dir.path(), "whole.tif", &bytes);
    let cut = write(dir.path(), "cut.tif", &bytes[..pixels]);
    let pdf = options(PdfPageSize::A4, 10);
    assert_eq!(
        plan_pdf_pages(&cut, pdf, None).unwrap(),
        plan_pdf_pages(&whole, pdf, None).unwrap()
    );
    let convert = ConvertOptions {
        pdf,
        ..pdf_options()
    };
    assert!(iqleb_core::convert(&cut, &dir.path().join("cut.pdf"), &convert, |_| {}).is_err());
}

#[test]
fn an_input_outside_the_image_family_is_refused_before_it_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "never-written.csv",
        "never-written.docx",
        "never-written.wav",
    ] {
        let error =
            plan_pdf_pages(&dir.path().join(name), PdfPageOptions::default(), None).unwrap_err();
        assert_eq!(error.kind(), "unsupported-conversion", "{name}");
    }
}

#[test]
fn a_page_selection_the_engine_refuses_is_refused_with_its_own_kind() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "scan.tif", &paged_tiff(&four_pages()).0);
    let plan =
        |sheet: SheetSelector| plan_pdf_pages(&input, PdfPageOptions::default(), Some(&sheet));
    assert_eq!(
        plan(SheetSelector::Name("cover".into()))
            .unwrap_err()
            .kind(),
        "invalid-page-selector"
    );
    assert_eq!(
        plan(SheetSelector::Index(4)).unwrap_err().kind(),
        "frame-index-out-of-range"
    );
    let third = plan(SheetSelector::Index(3)).unwrap();
    assert_eq!(third.total_pages, 1);
    assert_eq!(third.pages[0].frame, 3);
    assert_eq!(
        (
            third.pages[0].source_width_px,
            third.pages[0].source_height_px
        ),
        (90, 60)
    );
}

#[test]
fn stills_and_animations_are_planned_where_the_writer_puts_them() {
    let dir = tempfile::tempdir().unwrap();
    let png = encoded(&gradient(300, 200), image::ImageFormat::Png);
    let dense = write(dir.path(), "dense.png", &with_png_density(&png, 11_811));
    let plain = write(dir.path(), "plain.png", &png);
    let jpeg = write(
        dir.path(),
        "photo.jpg",
        &encoded(&gradient(64, 48), image::ImageFormat::Jpeg),
    );
    let gif = write(dir.path(), "anim.gif", &animation_fixtures::disposal_gif());
    let frames = iqleb_image::frame_count(&gif).unwrap();
    for pdf in [
        options(PdfPageSize::Original, 0),
        options(PdfPageSize::A4, 15),
        options(PdfPageSize::Letter, 0),
    ] {
        for input in [&dense, &plain, &jpeg] {
            let plan = assert_plan_is_what_the_writer_wrote(input, pdf, None);
            assert_eq!(plan.total_pages, 1);
        }
        let first = assert_plan_is_what_the_writer_wrote(&gif, pdf, None);
        assert_eq!(first.total_pages, 1);
        let every = assert_plan_is_what_the_writer_wrote(&gif, pdf, Some(SheetSelector::All));
        assert_eq!(every.total_pages, frames);
        let last =
            assert_plan_is_what_the_writer_wrote(&gif, pdf, Some(SheetSelector::Index(frames - 1)));
        assert_eq!(last.pages[0].frame, frames - 1);
    }
}

#[test]
fn a_turned_jpeg_is_planned_the_way_it_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let jpeg = encoded(&gradient(60, 40), image::ImageFormat::Jpeg);
    let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    tiff.extend([6, 0, 0, 0, 0, 0, 0]);
    let segment = [b"Exif\0\0".to_vec(), tiff].concat();
    let mut turned = jpeg[..2].to_vec();
    turned.extend([0xFF, 0xE1]);
    turned.extend(((segment.len() + 2) as u16).to_be_bytes());
    turned.extend(&segment);
    turned.extend(&jpeg[2..]);
    let input = write(dir.path(), "turned.jpg", &turned);
    let pdf = options(PdfPageSize::A4, 10);
    let plan = plan_pdf_pages(&input, pdf, None).unwrap();
    let placed = plan.pages[0];
    assert_eq!((placed.source_width_px, placed.source_height_px), (40, 60));
    assert!(placed.page_width_pt < placed.page_height_pt);
    let pages = written_with(&input, pdf, None).pages();
    close(
        &pages[0].media,
        &[0.0, 0.0, placed.page_width_pt, placed.page_height_pt],
    );
    let [a, b, c, d, e, f] = pages[0].matrix[..] else {
        panic!("{:?}", pages[0].matrix)
    };
    let corners = [
        (e, f),
        (a + e, b + f),
        (c + e, d + f),
        (a + c + e, b + d + f),
    ];
    let (left, right) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |(low, high), (x, _)| {
            (low.min(*x), high.max(*x))
        });
    let (bottom, top) = corners
        .iter()
        .fold((f64::MAX, f64::MIN), |(low, high), (_, y)| {
            (low.min(*y), high.max(*y))
        });
    close(
        &[left, bottom, right - left, top - bottom],
        &[
            placed.image_x_pt,
            placed.image_y_pt,
            placed.image_width_pt,
            placed.image_height_pt,
        ],
    );
}

#[test]
fn a_drawing_is_planned_on_the_page_the_writer_gives_it() {
    let dir = tempfile::tempdir().unwrap();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="120"><rect width="200" height="120" fill="#336699"/></svg>"##;
    let input = write(dir.path(), "drawing.svg", svg.as_bytes());
    for pdf in [
        options(PdfPageSize::Original, 5),
        options(PdfPageSize::A4, 0),
    ] {
        let plan = plan_pdf_pages(&input, pdf, None).unwrap();
        let placed = plan.pages[0];
        assert_eq!(
            (placed.source_width_px, placed.source_height_px),
            (200, 120)
        );
        let output = dir.path().join("drawing.pdf");
        convert_to_pdf(
            &input,
            &output,
            &ConvertOptions {
                pdf,
                ..pdf_options()
            },
        );
        let written = Parsed::read(&output);
        let (_, kids) = written.kids();
        let dictionary = written.dictionary(kids[0]);
        let media_at = dictionary.find("/MediaBox [").unwrap() + 10;
        let media =
            numbers(&dictionary[media_at..dictionary[media_at..].find(']').unwrap() + media_at]);
        close(
            &media,
            &[0.0, 0.0, placed.page_width_pt, placed.page_height_pt],
        );
        let content =
            String::from_utf8(written.stream(reference(&dictionary, "/Contents"))).unwrap();
        let drawn = numbers(&content);
        close(
            &[drawn[0] * 200.0, drawn[3] * 120.0, drawn[4], drawn[5]],
            &[
                placed.image_width_pt,
                placed.image_height_pt,
                placed.image_x_pt,
                placed.image_y_pt,
            ],
        );
    }
}

#[test]
fn every_still_format_is_planned_where_the_writer_puts_it() {
    let dir = tempfile::tempdir().unwrap();
    let picture = gradient(48, 20);
    let mut inputs = vec![
        write(
            dir.path(),
            "a.bmp",
            &encoded(&picture, image::ImageFormat::Bmp),
        ),
        write(
            dir.path(),
            "a.webp",
            &encoded(&picture, image::ImageFormat::WebP),
        ),
        write(
            dir.path(),
            "a.tif",
            &encoded(&picture, image::ImageFormat::Tiff),
        ),
    ];
    let planes: Vec<u8> = (0..48 * 20 * 3).map(|value| (value % 251) as u8).collect();
    let psd = crate::images::psd_builder::Psd::rgb(48, 20, &planes).bytes();
    inputs.push(write(dir.path(), "a.psd", &psd));
    let square = write(
        dir.path(),
        "square.png",
        &encoded(&gradient(32, 32), image::ImageFormat::Png),
    );
    let engine_written = |from: &Path, name: &str, to| {
        let output = dir.path().join(name);
        let options = options_for(to);
        iqleb_core::convert(from, &output, &options, |_| {}).unwrap();
        output
    };
    let icon = engine_written(&square, "a.ico", iqleb_core::OutputFormat::Ico);
    let qoi = engine_written(&inputs[0], "a.qoi", iqleb_core::OutputFormat::Qoi);
    inputs.push(qoi);
    for pdf in [
        options(PdfPageSize::Original, 3),
        options(PdfPageSize::A4, 0),
    ] {
        let plan = assert_plan_is_what_the_writer_wrote(&icon, pdf, None);
        assert_eq!(plan.total_pages, 1);
        for input in &inputs {
            let plan = assert_plan_is_what_the_writer_wrote(input, pdf, None);
            let placed = plan.pages[0];
            assert_eq!(
                (placed.source_width_px, placed.source_height_px),
                (48, 20),
                "{}",
                input.display()
            );
        }
    }
}

#[test]
fn a_document_at_the_page_bound_is_whole_and_one_page_more_is_cut() {
    let dir = tempfile::tempdir().unwrap();
    for (count, truncated) in [
        (MAX_PLANNED_PDF_PAGES, false),
        (MAX_PLANNED_PDF_PAGES + 1, true),
    ] {
        let pages = vec![page(2, 3); count];
        let input = write(dir.path(), "bound.tif", &paged_tiff(&pages).0);
        let plan = plan_pdf_pages(&input, PdfPageOptions::default(), None).unwrap();
        assert_eq!(plan.pages.len(), MAX_PLANNED_PDF_PAGES, "{count}");
        assert_eq!(plan.total_pages, count);
        assert_eq!(plan.truncated, truncated, "{count}");
    }
}

#[test]
fn every_frame_of_a_png_is_counted_from_its_header() {
    let dir = tempfile::tempdir().unwrap();
    let every = Some(SheetSelector::All);
    let still = write(
        dir.path(),
        "still.png",
        &encoded(&gradient(30, 20), image::ImageFormat::Png),
    );
    let plan =
        assert_plan_is_what_the_writer_wrote(&still, PdfPageOptions::default(), every.clone());
    assert_eq!(plan.total_pages, 1);
    let moving = animation_fixtures::apng();
    let whole = write(dir.path(), "moving.png", &moving);
    let frames = iqleb_image::frame_count(&whole).unwrap();
    assert!(frames > 1);
    let plan =
        assert_plan_is_what_the_writer_wrote(&whole, PdfPageOptions::default(), every.clone());
    assert_eq!(plan.total_pages, frames);
    let data = moving.windows(4).position(|w| w == b"IDAT").unwrap();
    let cut = write(dir.path(), "cut.png", &moving[..data + 6]);
    assert_eq!(
        plan_pdf_pages(&cut, PdfPageOptions::default(), every.as_ref()).unwrap(),
        plan
    );
    assert!(iqleb_image::frame_count(&cut).is_err());
}

#[test]
fn an_empty_picture_is_refused_as_an_empty_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "empty.png", &[]);
    let error = plan_pdf_pages(&input, PdfPageOptions::default(), None).unwrap_err();
    assert!(
        matches!(error, iqleb_core::IqlebError::EmptyInput { .. }),
        "{error:?}"
    );
}
