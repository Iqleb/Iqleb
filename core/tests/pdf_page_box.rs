use std::fs;

use iqleb_core::rich_content::pdf_to_docx;
use iqleb_core::ConversionCancellation;
use tempfile::TempDir;

use super::pdf_to_docx_support::{pdf_from_objects, stream};

fn pdf(page_box: &str, pages_box: &str, extra: &[String]) -> Vec<u8> {
    let content = "BT /F1 12 Tf 72 720 Td (Hello PDF) Tj ET";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [3 0 R] /Count 1 {pages_box} >>"),
        format!("<< /Type /Page /Parent 2 0 R {page_box} /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>"),
        stream(content),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    objects.extend(extra.iter().cloned());
    pdf_from_objects("1.4", &objects)
}

fn convert(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let directory = TempDir::new().expect("directory");
    let source = directory.path().join("box.pdf");
    let destination = directory.path().join("box.docx");
    fs::write(&source, bytes).expect("write PDF");
    pdf_to_docx(&source, &destination, &ConversionCancellation::new())
        .map_err(|error| error.to_string())?;
    Ok(fs::read(&destination).expect("read DOCX"))
}

fn direct() -> Vec<u8> {
    convert(&pdf("/MediaBox [0 0 612 792]", "", &[])).expect("direct box converts")
}

fn assert_converts_like_direct(bytes: &[u8]) {
    assert_eq!(convert(bytes).expect("box converts"), direct());
}

fn assert_refused(bytes: &[u8], wording: &str) {
    let error = convert(bytes).expect_err("box must be refused");
    assert!(error.contains(wording), "{error}");
}

#[test]
fn an_indirect_media_box_converts_like_a_direct_one() {
    assert_converts_like_direct(&pdf("/MediaBox 6 0 R", "", &["[0 0 612 792]".to_owned()]));
}

#[test]
fn indirect_numbers_inside_a_box_convert_like_a_direct_one() {
    assert_converts_like_direct(&pdf(
        "/MediaBox [0 0 6 0 R 7 0 R]",
        "",
        &["612".to_owned(), "792".to_owned()],
    ));
}

#[test]
fn an_indirect_box_inherited_from_pages_converts_like_a_direct_one() {
    assert_converts_like_direct(&pdf("", "/MediaBox 6 0 R", &["[0 0 612 792]".to_owned()]));
}

#[test]
fn an_indirect_box_reached_through_a_reference_chain_converts() {
    assert_converts_like_direct(&pdf(
        "/MediaBox 6 0 R",
        "",
        &["7 0 R".to_owned(), "[0 0 612 792]".to_owned()],
    ));
}

#[test]
fn an_indirect_crop_box_is_not_ignored_in_favour_of_the_media_box() {
    let direct_crop = convert(&pdf(
        "/CropBox [0 0 612 792] /MediaBox [0 0 100 100]",
        "",
        &[],
    ));
    let indirect_crop = convert(&pdf(
        "/CropBox 6 0 R /MediaBox [0 0 100 100]",
        "",
        &["[0 0 612 792]".to_owned()],
    ));
    assert_eq!(direct_crop, indirect_crop);
    assert_ne!(
        indirect_crop,
        convert(&pdf("/MediaBox [0 0 100 100]", "", &[]))
    );
}

#[test]
fn an_inherited_indirect_crop_box_converts_like_a_direct_one() {
    assert_converts_like_direct(&pdf(
        "/MediaBox [0 0 100 100]",
        "/CropBox 6 0 R",
        &["[0 0 612 792]".to_owned()],
    ));
}

#[test]
fn reversed_corners_are_normalised_on_each_axis() {
    for page_box in [
        "[612 792 0 0]",
        "[612 0 0 792]",
        "[0 792 612 0]",
        "[612.0 792.0 0.0 0.0]",
    ] {
        assert_converts_like_direct(&pdf(&format!("/MediaBox {page_box}"), "", &[]));
    }
}

#[test]
fn reversed_corners_are_normalised_in_an_indirect_and_an_inherited_box() {
    assert_converts_like_direct(&pdf("/MediaBox 6 0 R", "", &["[612 792 0 0]".to_owned()]));
    assert_converts_like_direct(&pdf("", "/MediaBox [612 792 0 0]", &[]));
}

#[test]
fn a_negative_origin_box_keeps_its_size_when_reversed() {
    let forward = convert(&pdf("/MediaBox [-100 -100 512 692]", "", &[]));
    let reversed = convert(&pdf("/MediaBox [512 692 -100 -100]", "", &[]));
    assert!(forward.is_ok());
    assert_eq!(forward, reversed);
}

#[test]
fn zero_area_absent_and_non_numeric_boxes_keep_their_refusals() {
    for page_box in ["[0 0 0 792]", "[0 0 612 0]", "[612 792 612 792]"] {
        assert_refused(
            &pdf(&format!("/MediaBox {page_box}"), "", &[]),
            "page box has non-positive dimensions",
        );
    }
    for page_box in [
        "",
        "/MediaBox [0 0 612]",
        "/MediaBox [0 0 a b]",
        "/MediaBox 6 0 R",
        "/MediaBox 99 0 R",
        "/MediaBox [0 0 99 0 R 792]",
    ] {
        assert_refused(
            &pdf(page_box, "", &["(text)".to_owned()]),
            "page has no valid CropBox or MediaBox",
        );
    }
}

#[test]
fn a_cyclic_indirect_box_is_refused_with_the_reference_cycle_wording() {
    for extra in [
        vec!["6 0 R".to_owned()],
        vec!["7 0 R".to_owned(), "6 0 R".to_owned()],
        vec!["[0 0 6 0 R 792]".to_owned()],
    ] {
        assert_refused(
            &pdf("/MediaBox 6 0 R", "", &extra),
            "cyclic PDF object reference",
        );
    }
}

#[test]
fn a_deep_indirect_box_chain_is_refused_with_the_chain_depth_wording() {
    let depth = 200;
    let mut extra = (0..depth)
        .map(|index| format!("{} 0 R", 7 + index))
        .collect::<Vec<_>>();
    extra.push("[0 0 612 792]".to_owned());
    assert_refused(&pdf("/MediaBox 6 0 R", "", &extra), "reference chain depth");
}

#[test]
fn an_unresolvable_crop_box_falls_back_to_the_media_box() {
    for extra in [
        vec!["6 0 R".to_owned()],
        vec!["7 0 R".to_owned(), "6 0 R".to_owned()],
    ] {
        assert_converts_like_direct(&pdf("/MediaBox [0 0 612 792] /CropBox 6 0 R", "", &extra));
        assert_converts_like_direct(&pdf("/MediaBox [0 0 612 792]", "/CropBox 6 0 R", &extra));
    }
}

#[test]
fn a_cyclic_crop_box_without_a_media_box_and_a_cyclic_media_box_stay_refused() {
    assert_refused(
        &pdf("/CropBox 6 0 R", "", &["6 0 R".to_owned()]),
        "cyclic PDF object reference",
    );
    assert_refused(
        &pdf("/MediaBox 6 0 R /CropBox 99 0 R", "", &["6 0 R".to_owned()]),
        "cyclic PDF object reference",
    );
}

#[test]
fn a_box_that_is_not_exactly_four_numbers_is_refused_direct_and_indirect() {
    for array in ["[0 0 612 792 0]", "[0 0 612 792 R]", "[0 0 612]", "[]"] {
        assert_refused(
            &pdf(&format!("/MediaBox {array}"), "", &[]),
            "page has no valid CropBox or MediaBox",
        );
        assert_refused(
            &pdf("/MediaBox 6 0 R", "", &[array.to_owned()]),
            "page has no valid CropBox or MediaBox",
        );
    }
}
