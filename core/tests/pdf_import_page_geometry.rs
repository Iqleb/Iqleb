use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::{read_pdf, DocumentPageContent, PageElementContent};
use tempfile::TempDir;

use super::pdf_import_support::{assert_text_positions, paragraph_texts, spaced_pdf, write_pdf};

#[test]
fn compact_page_rotation_is_read() {
    let directory = tempfile::tempdir().unwrap();
    let source = spaced_pdf(&directory, "BT /F1 12 Tf 72 720 Td (First) Tj ET");
    let path = directory.path().join("rotated.pdf");
    for rotate in ["/Rotate 90 /Parent", "/Rotate 90/Parent"] {
        fs::write(&path, source.replace("/Parent", rotate)).unwrap();
        let document = read_pdf(&path).unwrap().document;
        assert_eq!(document.pages[0].rotation_degrees, 90, "{rotate}");
    }
}

#[test]
fn page_rotation_multiples_of_90_are_normalized_and_other_values_refuse() {
    let directory = tempfile::tempdir().unwrap();
    let source = spaced_pdf(&directory, "BT /F1 12 Tf 72 720 Td (First) Tj ET");
    let path = directory.path().join("rotated.pdf");
    for (rotate, expected) in [("-90", 270), ("360", 0), ("450", 90), ("-360", 0)] {
        fs::write(
            &path,
            source.replace("/Parent", &format!("/Rotate {rotate} /Parent")),
        )
        .unwrap();
        let document = read_pdf(&path).unwrap().document;
        assert_eq!(document.pages[0].rotation_degrees, expected, "{rotate}");
    }
    fs::write(&path, source.replace("/Parent", "/Rotate 45 /Parent")).unwrap();
    assert!(read_pdf(&path).is_err());
}

#[test]
fn indirect_or_non_integer_numbers_refuse_as_unsupported_features() {
    let directory = tempfile::tempdir().unwrap();
    let source = spaced_pdf(&directory, "q 100 0 0 100 72 500 cm /Im1 Do Q");
    let path = directory.path().join("numbers.pdf");
    for (from, to) in [
        ("/Parent", "/Rotate 90.0 /Parent"),
        ("/Parent", "/Rotate 7 0 R /Parent"),
        ("/Width 1", "/Width 7 0 R"),
    ] {
        fs::write(&path, source.replace(from, to)).unwrap();
        let error = read_pdf(&path).expect_err("unsupported numbers must refuse");
        assert_eq!(error.kind(), "unsupported-feature", "{to}: {error}");
        assert!(error.to_string().contains("non-integer"), "{to}: {error}");
    }
}

fn page_tree_pdf(directory: &TempDir, page: &str, root: &str, middle: Option<&str>) -> PathBuf {
    let content = "BT /F1 12 Tf 72 720 Td (First) Tj ET q 100 0 0 100 72 500 cm /Im1 Do Q";
    let (kid, parent, middle) = middle.map_or((3, 2, ""), |middle| (6, 6, middle));
    let path = directory.path().join("page-tree.pdf");
    let bytes = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [{kid} 0 R] /Count 1{root} >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent {parent} 0 R{page} /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n\
5 0 obj\n<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length 4 >>\nstream\nJPEG\nendstream\nendobj\n\
6 0 obj\n<< /Type /Pages /Parent 2 0 R /Kids [3 0 R] /Count 1{middle} >>\nendobj\n\
7 0 obj\n<< /XObject << /Im1 5 0 R >> >>\nendobj\n\
trailer << /Root 1 0 R >>\n%%EOF\n",
        content.len(),
    );
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn pages_inherit_boxes_rotation_and_resources_from_the_nearest_page_tree_node() {
    let directory = tempfile::tempdir().unwrap();
    let geometry = " /MediaBox [0 0 612 792] /Rotate 90";
    let resources = " /Resources 7 0 R";
    let own = " /MediaBox [0 0 612 792] /Rotate 90 /Resources 7 0 R";
    let decoys = " /MediaBox [0 0 100 100] /Rotate 180 /Resources << >>";
    let expected = read_pdf(&page_tree_pdf(&directory, own, "", None))
        .unwrap()
        .document;
    assert_eq!(expected.pages[0].rotation_degrees, 90);
    assert_eq!(expected.media.len(), 1);
    for (page, root, middle) in [
        (resources, geometry, None),
        (geometry, resources, None),
        (
            geometry,
            " /Resources << /XObject << /Im1 5 0 R >> >>",
            None,
        ),
        (own, decoys, None),
        (
            " /MediaBox [0 0 1224 1584] /Rotate 90 /Resources 7 0 R",
            " /CropBox [0 0 612 792]",
            None,
        ),
        ("", decoys, Some(own)),
        ("", own, Some("")),
    ] {
        let path = page_tree_pdf(&directory, page, root, middle);
        let report =
            read_pdf(&path).unwrap_or_else(|error| panic!("{page:?} {root:?} {middle:?}: {error}"));
        assert_eq!(report.document, expected, "{page:?} {root:?} {middle:?}");
    }
}

#[test]
fn page_tree_inheritance_keeps_the_page_box_resource_and_rotation_refusals() {
    let directory = tempfile::tempdir().unwrap();
    for (page, root, middle, kind, reason) in [
        ("", "", None, "malformed", "no valid CropBox or MediaBox"),
        (
            "",
            " /Rotate 90 /Private << /MediaBox [0 0 612 792] >>",
            Some(" /Resources 7 0 R"),
            "malformed",
            "no valid CropBox or MediaBox",
        ),
        (
            " /MediaBox [0 0 612 792] /Resources 7 0 R",
            " /Rotate 7 0 R",
            None,
            "unsupported-feature",
            "non-integer",
        ),
    ] {
        let path = page_tree_pdf(&directory, page, root, middle);
        let error = read_pdf(&path).expect_err("the page must refuse");
        assert_eq!(error.kind(), kind, "{page:?} {root:?}: {error}");
        assert!(
            error.to_string().contains(reason),
            "{page:?} {root:?}: {error}"
        );
    }
    let path = page_tree_pdf(
        &directory,
        " /MediaBox [0 0 612 792] /Resources << >>",
        " /Resources 7 0 R",
        None,
    );
    assert!(read_pdf(&path).unwrap().document.media.is_empty());
}

#[test]
fn a_page_override_does_not_reach_its_sibling_pages() {
    let directory = tempfile::tempdir().unwrap();
    let path = page_tree_pdf(
        &directory,
        " /MediaBox [0 0 1224 1584] /Rotate 90",
        " /MediaBox [0 0 612 792] /Resources 7 0 R",
        None,
    );
    let source = fs::read_to_string(&path)
        .unwrap()
        .replacen("[3 0 R] /Count 1", "[3 0 R 8 0 R] /Count 2", 1)
        .replace(
            "trailer",
            "8 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>\nendobj\ntrailer",
        );
    fs::write(&path, source).unwrap();
    let pages = read_pdf(&path).unwrap().document.pages;
    let geometry = pages
        .iter()
        .map(|page| (page.canvas.width_emu, page.rotation_degrees))
        .collect::<Vec<_>>();
    assert_eq!(geometry, [(15_544_800, 90), (7_772_400, 0)]);
}

#[test]
fn flipped_coordinate_systems_keep_reading_order() {
    let directory = tempfile::tempdir().unwrap();
    let expected = [
        ("First line", 914_400, 762_000),
        ("Second line", 914_400, 1_117_600),
        ("Third line", 914_400, 1_473_200),
    ];
    for content in [
        "1 0 0 -1 0 792 cm BT /F1 12 Tf 1 0 0 -1 72 72 Tm (First line) Tj ET \
         BT /F1 12 Tf 1 0 0 -1 72 100 Tm (Second line) Tj ET \
         BT /F1 12 Tf 1 0 0 -1 72 128 Tm (Third line) Tj ET",
        "1 0 0 -1 0 792 cm BT /F1 12 Tf 1 0 0 -1 72 72 Tm (First line) Tj \
         0 -28 Td (Second line) Tj 0 -28 Td (Third line) Tj ET",
        "1 0 0 -1 0 792 cm BT /F1 12 Tf 72 72 Td (First line) Tj \
         0 28 Td (Second line) Tj 0 28 Td (Third line) Tj ET",
        "q 1 0 0 -1 0 792 cm BT /F1 12 Tf 72 72 Td (First line) Tj 0 28 Td (Second line) Tj ET Q \
         BT /F1 12 Tf 1 0 0 1 72 664 Tm (Third line) Tj ET",
    ] {
        let path = write_pdf(&directory, "flipped.pdf", content);
        assert_text_positions(&path, &expected);
    }
}

#[test]
fn horizontally_mirrored_text_refuses_as_an_unsupported_feature() {
    let directory = tempfile::tempdir().unwrap();
    for content in [
        "-1 0 0 1 612 0 cm BT /F1 12 Tf 72 720 Td (Mirrored) Tj ET",
        "BT /F1 12 Tf -1 0 0 1 72 720 Tm (Mirrored) Tj ET",
    ] {
        let path = write_pdf(&directory, "mirrored.pdf", content);
        let error = read_pdf(&path).expect_err("mirrored text must refuse");
        assert_eq!(error.kind(), "unsupported-feature", "{error}");
        assert!(error.to_string().contains("mirrored"), "{error}");
    }
}

fn image_bounds_of(path: &Path) -> (i64, i64, i64, i64) {
    let report = read_pdf(path).expect("PDF imports");
    let elements = match &report.document.pages[0].content {
        DocumentPageContent::Semantic(elements) => elements,
        other => panic!("expected semantic page, found {other:?}"),
    };
    let image = elements
        .iter()
        .find(|element| matches!(element.content, PageElementContent::Image(_)))
        .expect("image element");
    let bounds = &image.bounds;
    (
        bounds.x_emu,
        bounds.y_emu,
        bounds.width_emu,
        bounds.height_emu,
    )
}

#[test]
fn image_bounds_follow_the_composed_cm_matrix() {
    let directory = tempfile::tempdir().unwrap();
    for (content, expected) in [
        (
            "1 0 0 -1 0 792 cm q 100 0 0 -100 72 292 cm /Im1 Do Q",
            (914_400, 2_438_400, 1_270_000, 1_270_000),
        ),
        (
            "q 2 0 0 2 0 0 cm 50 0 0 50 10 20 cm /Im1 Do Q",
            (254_000, 8_280_400, 1_270_000, 1_270_000),
        ),
        (
            "q 100 0 0 -100 72 600 cm /Im1 Do Q",
            (914_400, 2_438_400, 1_270_000, 1_270_000),
        ),
    ] {
        let path = write_pdf(&directory, "composed.pdf", content);
        assert_eq!(image_bounds_of(&path), expected, "{content}");
    }
}

const ROTATED: &str = "0.866 0.5 -0.5 0.866 300 300 cm";

const TEXT: &str = "BT /F1 12 Tf 72 700 Td (Quarterly report) Tj ET";

fn page_texts(path: &Path) -> Vec<String> {
    let report = read_pdf(path).expect("PDF imports");
    assert!(
        report.document.diagnostics.is_empty(),
        "{:?}",
        report.document.diagnostics
    );
    paragraph_texts(&report, 0)
}

fn write_form_pdf(directory: &TempDir, content: &str, form_matrix: &str, form: &str) -> PathBuf {
    let path = directory.path().join("form.pdf");
    let bytes = format!(
        "%PDF-1.7\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> /XObject << /Fm0 6 0 R >> >> /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n\
6 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 612 792] {} /Length {} >>\nstream\n{}\nendstream\nendobj\n\
trailer << /Root 1 0 R >>\n%%EOF\n",
        content.len(),
        content,
        form_matrix,
        form.len(),
        form,
    );
    fs::write(&path, bytes).expect("write form PDF fixture");
    path
}

#[test]
fn rotated_or_degenerate_matrices_do_not_refuse_vector_drawings() {
    let directory = tempfile::tempdir().expect("fixture directory");
    for drawing in [
        format!("q {ROTATED} 0 0 100 50 re S Q"),
        "q 0 1 1 0 0 0 cm 0 0 m 100 100 l S Q".to_owned(),
        "q 1 0 0.5 1 0 0 cm 0 0 m 100 0 l 50 50 l h f Q".to_owned(),
        "q 0 0 0 0 0 0 cm 0 0 10 10 re B Q".to_owned(),
        "q 0 1 -1 0 300 300 cm 0 0 m 10 10 20 20 30 0 c S 0 0 100 100 re W n Q".to_owned(),
        format!("q {ROTATED} q 2 0 0 2 0 0 cm 0 0 5 5 re f Q /Sh0 sh Q"),
    ] {
        let path = write_pdf(&directory, "vector.pdf", &format!("{TEXT}\n{drawing}\n"));
        assert_eq!(page_texts(&path), ["Quarterly report"], "{drawing}");
    }
}

#[test]
fn text_after_the_restore_of_a_rotated_matrix_is_unaffected() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = write_pdf(
        &directory,
        "restored.pdf",
        &format!("q {ROTATED} 0 0 100 50 re S Q\n{TEXT}\n"),
    );
    assert_eq!(page_texts(&path), ["Quarterly report"]);
}

#[test]
fn text_images_and_inline_images_under_a_rotated_matrix_name_what_was_drawn() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let cases = [
        (format!("q {ROTATED} {TEXT} Q"), "text drawn"),
        (
            format!("q {ROTATED} BT /F1 12 Tf [(A) -50 (B)] TJ ET Q"),
            "text drawn",
        ),
        (format!("q {ROTATED} /Im1 Do Q"), "an image drawn"),
        (
            format!("q {ROTATED} BI /W 1 /H 1 /CS /G /BPC 8 ID \u{1}\nEI Q"),
            "an image drawn",
        ),
        (
            format!("q 0 1 -1 0 0 0 cm 0 -1 1 0 0 0 cm {TEXT} Q"),
            "text drawn",
        ),
        (
            format!("q {ROTATED} q 1 0 0 1 5 5 cm {TEXT} Q Q"),
            "text drawn",
        ),
        ("q 0 0 0 0 0 0 cm /Im1 Do Q".to_owned(), "an image drawn"),
    ];
    for (content, expected) in cases {
        let path = write_pdf(&directory, "drawn.pdf", &content);
        let error = read_pdf(&path).expect_err("must refuse");
        let message = error.to_string();
        assert_eq!(error.kind(), "unsupported-feature", "{content}: {message}");
        assert!(message.contains(expected), "{content}: {message}");
        assert!(
            message.contains("rotated, skewed, or degenerate"),
            "{message}"
        );
        assert!(!message.contains("PDF-1"), "{message}");
    }
}

#[test]
fn a_form_under_a_rotated_matrix_or_with_a_rotated_form_matrix_names_the_form() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let cases = [
        (
            format!("{TEXT} q {ROTATED} /Fm0 Do Q"),
            "",
            "0 0 10 10 re S",
        ),
        (
            format!("{TEXT} /Fm0 Do"),
            "/Matrix [0 1 -1 0 0 0]",
            "0 0 10 10 re S",
        ),
    ];
    for (content, matrix, form) in cases {
        let path = write_form_pdf(&directory, &content, matrix, form);
        let message = read_pdf(&path).expect_err("must refuse").to_string();
        assert!(message.contains("a form"), "{message}");
        assert!(message.contains("Fm0"), "{message}");
        assert!(!message.contains("PDF-1"), "{message}");
    }
}

#[test]
fn text_matrix_and_mirrored_text_messages_do_not_name_the_milestone() {
    let directory = tempfile::tempdir().expect("fixture directory");
    for content in [
        "BT /F1 12 Tf 0 1 -1 0 72 720 Tm (Up) Tj ET",
        "-1 0 0 1 612 0 cm BT /F1 12 Tf 72 720 Td (Mirrored) Tj ET",
    ] {
        let path = write_pdf(&directory, "text.pdf", content);
        let message = read_pdf(&path).expect_err("must refuse").to_string();
        assert!(!message.contains("PDF-1"), "{message}");
    }
}

#[test]
fn a_hostile_run_of_rotated_matrices_stays_inside_the_existing_budgets() {
    let directory = tempfile::tempdir().expect("fixture directory");
    let path = write_pdf(
        &directory,
        "hostile.pdf",
        &format!("{ROTATED} ").repeat(40_000),
    );
    assert_eq!(
        read_pdf(&path).expect_err("token limit").kind(),
        "limit-exceeded"
    );
    let path = write_pdf(&directory, "deep.pdf", &format!("q {ROTATED} ").repeat(40));
    let message = read_pdf(&path).expect_err("depth limit").to_string();
    assert!(message.contains("graphics-state depth"), "{message}");
}
