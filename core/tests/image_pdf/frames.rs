use iqleb_core::{ConvertOptions, NoteKind, SheetSelector};

use super::support::images::*;
use super::support::pdf_reader::*;
use super::support::*;
use crate::images::{animation_fixtures, tiff_fixtures};

#[test]
fn a_multipage_tiff_keeps_every_page_in_order_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "scan.tif", &tiff_fixtures::multipage_tiff());
    let output = dir.path().join("scan.pdf");
    let report = convert_to_pdf(&input, &output, &pdf_options());
    assert_eq!(report.document.unwrap().pages, Some(3));
    assert!(report.notes.is_empty());
    let pdf = Parsed::read(&output);
    for (index, page) in pdf.pages().iter().enumerate() {
        let (width, height, rgba) = tiff_fixtures::expected_page(index);
        let rgb: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| pixel[..3].to_vec())
            .collect();
        let xobject = pdf.dictionary(page.image);
        assert_eq!(token(&xobject, "/Width"), width.to_string());
        assert_eq!(token(&xobject, "/Height"), height.to_string());
        assert_eq!(pdf.stream(page.image), rgb, "page {index}");
    }
}

#[test]
fn an_animation_gives_its_first_frame_unless_a_page_selection_says_otherwise() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "anim.gif", &animation_fixtures::disposal_gif());
    let output = dir.path().join("anim.pdf");
    let frames = iqleb_image::frame_count(&input).unwrap();
    assert!(frames > 1);

    let report = convert_to_pdf(&input, &output, &pdf_options());
    assert_eq!(report.document.unwrap().pages, Some(1));
    assert_eq!(report.note_details[0].kind, NoteKind::FrameChosen);
    assert_eq!(report.note_details[0].count, Some(frames as u64));
    assert!(report.notes[0].contains("put the first in the PDF"));

    let every = ConvertOptions {
        sheet: Some(SheetSelector::All),
        ..pdf_options()
    };
    let report = convert_to_pdf(&input, &output, &every);
    assert_eq!(report.document.unwrap().pages, Some(frames));
    assert!(report.notes.is_empty());
    let pdf = Parsed::read(&output);
    let pages = pdf.pages();
    assert_eq!(pages.len(), frames);
    for (index, page) in pages.iter().enumerate() {
        let frame = iqleb_image::decode_frame(&input, index).unwrap();
        let (_, _, rgba) = frame.to_rgba8();
        let rgb: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| pixel[..3].to_vec())
            .collect();
        assert_eq!(pdf.stream(page.image), rgb, "frame {index}");
    }

    let third = ConvertOptions {
        sheet: Some(SheetSelector::Index(2)),
        ..pdf_options()
    };
    convert_to_pdf(&input, &output, &third);
    let pdf = Parsed::read(&output);
    let (_, _, rgba) = iqleb_image::decode_frame(&input, 2).unwrap().to_rgba8();
    let rgb: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| pixel[..3].to_vec())
        .collect();
    assert_eq!(pdf.stream(pdf.pages()[0].image), rgb);
}

#[test]
fn a_page_selection_outside_the_input_or_by_name_is_refused_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "anim.gif", &animation_fixtures::disposal_gif());
    let output = dir.path().join("anim.pdf");
    for (selector, kind) in [
        (SheetSelector::Index(99), "frame-index-out-of-range"),
        (SheetSelector::Name("cover".into()), "invalid-page-selector"),
    ] {
        let options = ConvertOptions {
            sheet: Some(selector),
            ..pdf_options()
        };
        let error = iqleb_core::convert(&input, &output, &options, |_| {}).unwrap_err();
        assert_eq!(error.kind(), kind);
        assert!(!output.exists());
    }
}
