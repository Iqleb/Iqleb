use super::pdf_to_docx_support::{font_pdf_to_docx, stream};

const HELVETICA: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>";
const CMAP: &str = "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n1 begincodespacerange\n<00> <FF>\nendcodespacerange\n2 beginbfchar\n<0B> <00660066>\n<0C> <00660069>\nendbfchar\n2 beginbfrange\n<23> <26> <0023>\n<61> <7A> <0061>\nendbfrange\nendcmap\nend\nend";

#[test]
fn a_tex_font_with_a_to_unicode_map_converts_with_the_mapped_text() {
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /KNEUFH+CMR10 /FirstChar 0 /LastChar 255 /ToUnicode 6 0 R >>".to_owned();
    let map = stream(CMAP);
    let xml = font_pdf_to_docx("/MediaBox [0 0 595 842]",
        "BT /F1 10.9 Tf 100 746 Td [(o)-447(\\013)-28(ice)-446(\\014sh)] TJ 0 -13.5 Td [(a)27(t)] TJ ET",
        &[font, map],
    ).expect("a font with a /ToUnicode map converts");
    assert!(xml.contains("o ffice"), "{xml}");
    assert!(xml.contains("fish"), "{xml}");
}

#[test]
fn a_map_with_two_byte_codes_refuses_naming_that_part() {
    let cmap = "begincmap\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n1 beginbfchar\n<0041> <0042>\nendbfchar\nendcmap";
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /CMR10 /ToUnicode 6 0 R >>".to_owned();
    let map = stream(cmap);
    let error = font_pdf_to_docx(
        "/MediaBox [0 0 595 842]",
        "BT /F1 12 Tf 72 720 Td (a) Tj ET",
        &[font, map],
    )
    .expect_err("two-byte codes refuse");
    assert!(
        error.contains("/ToUnicode map with codes longer than one byte"),
        "{error}"
    );
}

#[test]
fn labels_at_both_margins_refuse_on_every_rotation_and_crop() {
    let content = "BT /F1 11 Tf 1 0 0 1 25 585 Tm (x top left) Tj ET BT /F1 11 Tf 1 0 0 1 435 585 Tm (x top right) Tj ET BT /F1 11 Tf 1 0 0 1 125 485 Tm (top left) Tj ET BT /F1 11 Tf 1 0 0 1 335 485 Tm (top right) Tj ET";
    for rotate in [0, 90, 180, 270] {
        let page = format!("/MediaBox [12 12 612 732] /CropBox [20 20 600 700] /Rotate {rotate}");
        let error = font_pdf_to_docx(&page, content, &[HELVETICA.to_owned()])
            .expect_err("margin labels have no reading order");
        assert!(
            error.contains("text sits side by side"),
            "{rotate}: {error}"
        );
    }
}

#[test]
fn labels_stacked_in_one_column_convert_on_a_rotated_cropped_page() {
    let content = "BT /F1 11 Tf 1 0 0 1 25 585 Tm (x top left) Tj ET BT /F1 11 Tf 1 0 0 1 25 485 Tm (top left) Tj ET";
    let xml = font_pdf_to_docx(
        "/MediaBox [12 12 612 732] /CropBox [20 20 600 700] /Rotate 90",
        content,
        &[HELVETICA.to_owned()],
    )
    .expect("one column converts");
    assert!(
        xml.contains("x top left") && xml.contains("top left"),
        "{xml}"
    );
}

#[test]
fn a_crop_box_that_excludes_the_right_labels_drops_them_and_converts_the_rest() {
    let content = "BT /F1 11 Tf 1 0 0 1 25 585 Tm (x top left) Tj ET BT /F1 11 Tf 1 0 0 1 435 585 Tm (x top right) Tj ET";
    let xml = font_pdf_to_docx(
        "/MediaBox [0 0 612 792] /CropBox [0 0 300 792]",
        content,
        &[HELVETICA.to_owned()],
    )
    .expect("the excluded label leaves one column");
    assert!(
        xml.contains("x top left") && !xml.contains("x top right"),
        "{xml}"
    );
}
