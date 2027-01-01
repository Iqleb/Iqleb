use super::super::test_support::*;
use super::super::*;
use super::fixtures::*;

fn outside_pdf(page: &str, contents: &[&str]) -> Vec<u8> {
    let kids = (0..contents.len())
        .map(|index| format!("{} 0 R", 6 + 2 * index))
        .collect::<Vec<_>>()
        .join(" ");
    let jpeg = tiny_jpeg();
    let form = line(0, 0, "Form text");
    let mut bytes = format!(
        "%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {} >>\nendobj\n3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n5 0 obj\n<< /Type /XObject /Subtype /Form /BBox [0 0 1000 1000] /Resources << /Font << /F1 3 0 R >> >> /Length {} >>\nstream\n{form}\nendstream\nendobj\n100 0 obj\n<< /Type /Annot /Subtype /FreeText /Rect [5000 5000 5100 5020] /Contents (Annotation outside) >>\nendobj\n101 0 obj\n<< /Type /Annot /Subtype /FreeText /Rect [72 650 330 670] /Contents (Annotation inside) >>\nendobj\n",
        contents.len(),
        form.len()
    )
    .into_bytes();
    bytes.extend_from_slice(
        format!("4 0 obj\n<< /Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpeg.len()).as_bytes(),
    );
    bytes.extend_from_slice(&jpeg);
    bytes.extend_from_slice(b"\nendstream\nendobj\n");
    for (index, content) in contents.iter().enumerate() {
        bytes.extend_from_slice(
            format!(
                "{} 0 obj\n<< /Type /Page /Parent 2 0 R {page} /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 4 0 R /Fm1 5 0 R >> >> /Contents {} 0 R >>\nendobj\n{} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
                6 + 2 * index,
                7 + 2 * index,
                7 + 2 * index,
                content.len()
            )
            .as_bytes(),
        );
    }
    bytes.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    bytes
}

const LETTER: &str = "/MediaBox [0 0 612 792]";

fn outside_report(page: &str, contents: &[&str]) -> PdfImportReport {
    parse_pdf(
        &outside_pdf(page, contents),
        &ProcessingLimits::default(),
        &WorkControl::default(),
    )
    .expect("page with content outside it converts")
}

fn outside_messages(report: &PdfImportReport) -> Vec<String> {
    report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "content outside the page")
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

#[test]
fn text_entirely_beyond_any_edge_of_the_page_is_dropped_and_counted_once() {
    for (x, y) in [(72, -5000), (72, 5000), (-5000, 700), (100_000, 700)] {
        let content = line(72, 700, "Visible text") + &line(x, y, "Hidden");
        let report = outside_report(LETTER, &[&content]);
        assert_eq!(page_order(&report, 0), ["Visible text"], "{x},{y}");
        assert_eq!(
            outside_messages(&report),
            ["1 text piece of this PDF lies entirely outside the page's visible box (its CropBox, else its MediaBox) on page 1 and was omitted."],
            "{x},{y}"
        );
    }
}

#[test]
fn a_page_of_only_outside_text_converts_to_an_empty_page() {
    let report = outside_report(LETTER, &[&line(72, -5000, "Hidden")]);
    assert!(page_order(&report, 0).is_empty());
    assert_eq!(outside_messages(&report).len(), 1);
}

#[test]
fn text_that_starts_inside_and_runs_off_the_page_is_kept_whole() {
    let content = line(72, 700, "Visible text") + &line(600, 650, "Runs off the right edge");
    let report = outside_report(LETTER, &[&content]);
    assert_eq!(
        page_order(&report, 0),
        ["Visible text", "Runs off the right edge"]
    );
    assert!(outside_messages(&report).is_empty());
}

#[test]
fn text_that_ends_inside_after_starting_off_the_left_edge_is_kept_whole() {
    let content = line(-60, 700, "Starts off the left edge and ends inside");
    let report = outside_report(LETTER, &[&content]);
    assert_eq!(
        page_order(&report, 0),
        ["Starts off the left edge and ends inside"]
    );
    assert!(outside_messages(&report).is_empty());
}

#[test]
fn text_within_one_font_size_beyond_an_edge_is_kept() {
    for (x, y) in [(72, -20), (72, 800), (620, 700)] {
        let content = line(x, y, "Edge text");
        let report = outside_report(LETTER, &[&content]);
        assert_eq!(page_order(&report, 0), ["Edge text"], "{x},{y}");
        assert!(outside_messages(&report).is_empty(), "{x},{y}");
    }
    for (x, y) in [(72, -30), (72, 830), (630, 700)] {
        let report = outside_report(LETTER, &[&line(x, y, "Edge text")]);
        assert!(page_order(&report, 0).is_empty(), "{x},{y}");
        assert_eq!(outside_messages(&report).len(), 1, "{x},{y}");
    }
}

#[test]
fn text_outside_a_smaller_crop_box_but_inside_the_media_box_is_dropped() {
    let content = line(72, 700, "Inside") + &line(72, 100, "Below the crop box");
    let page = "/MediaBox [0 0 612 792] /CropBox [0 200 612 792]";
    let report = outside_report(page, &[&content]);
    assert_eq!(page_order(&report, 0), ["Inside"]);
    assert_eq!(outside_messages(&report).len(), 1);
}

#[test]
fn a_crop_box_with_a_media_box_that_does_not_start_at_zero_bounds_the_page() {
    let page = "/MediaBox [100 50 700 850] /CropBox [120 300 500 800]";
    let content = line(150, 700, "Inside") + &line(0, 700, "Left") + &line(150, 100, "Low");
    let report = outside_report(page, &[&content]);
    assert_eq!(page_order(&report, 0), ["Inside"]);
    assert_eq!(
        outside_messages(&report),
        ["2 text pieces of this PDF lie entirely outside the page's visible box (its CropBox, else its MediaBox) on page 1 and were omitted."]
    );
}

#[test]
fn form_text_placed_outside_the_page_is_dropped_and_placed_inside_is_kept() {
    let outside = line(72, 700, "Visible text") + "q 1 0 0 1 100000 700 cm /Fm1 Do Q ";
    let report = outside_report(LETTER, &[&outside]);
    assert_eq!(page_order(&report, 0), ["Visible text"]);
    assert_eq!(outside_messages(&report).len(), 1);
    let inside = line(72, 700, "Visible text") + "q 1 0 0 1 72 650 cm /Fm1 Do Q ";
    let report = outside_report(LETTER, &[&inside]);
    assert_eq!(page_order(&report, 0), ["Visible text", "Form text"]);
    assert!(outside_messages(&report).is_empty());
}

#[test]
fn pictures_entirely_outside_the_page_are_dropped_and_counted_with_the_text() {
    let content = line(72, 700, "Visible text")
        + &picture("Im1", 5000, 5000, 100, 100)
        + &picture("Im1", -300, 100, 100, 100)
        + &picture("Im1", 72, 500, 100, 100)
        + &line(72, -5000, "Hidden");
    let report = outside_report(LETTER, &[&content]);
    assert_eq!(page_order(&report, 0), ["Visible text", "image@72,192"]);
    assert_eq!(
        outside_messages(&report),
        ["1 text piece and 2 pictures of this PDF lie entirely outside the page's visible box (its CropBox, else its MediaBox) on page 1 and were omitted."]
    );
}

#[test]
fn a_picture_only_partly_outside_the_page_is_kept() {
    let content = picture("Im1", 560, 500, 100, 100) + &picture("Im1", -50, 300, 100, 100);
    let report = outside_report(LETTER, &[&content]);
    assert_eq!(page_order(&report, 0).len(), 2);
    assert!(outside_messages(&report).is_empty());
}

#[test]
fn a_lone_picture_outside_the_page_is_worded_in_the_singular() {
    let report = outside_report(
        LETTER,
        &[&(line(72, 700, "Text") + &picture("Im1", 5000, 5000, 100, 100))],
    );
    assert_eq!(
        outside_messages(&report),
        ["1 picture of this PDF lies entirely outside the page's visible box (its CropBox, else its MediaBox) on page 1 and was omitted."]
    );
}

#[test]
fn outside_content_on_several_pages_is_reported_once_for_the_document() {
    let first = line(72, 700, "One") + &line(72, -5000, "Hidden");
    let second = line(72, 700, "Two");
    let third =
        line(72, 5000, "Hidden") + &line(100_000, 5, "Hidden") + &picture("Im1", 5000, 0, 9, 9);
    let report = outside_report(LETTER, &[&first, &second, &third]);
    assert_eq!(
        outside_messages(&report),
        ["3 text pieces and 1 picture of this PDF lie entirely outside the page's visible box (its CropBox, else its MediaBox) on 2 pages, the first on page 1, and were omitted."]
    );
}

#[test]
fn an_annotation_outside_the_page_adds_no_outside_content_warning() {
    let content = line(72, 700, "Visible text");
    let report = outside_report(
        "/MediaBox [0 0 612 792] /Annots [100 0 R 101 0 R]",
        &[&content],
    );
    let text = format!("{:?}", report.document);
    assert!(text.contains("Annotation inside"));
    assert!(!text.contains("Annotation outside"));
    assert!(outside_messages(&report).is_empty());
}

#[test]
fn outside_text_does_not_count_toward_the_page_element_limit() {
    let mut content = line(72, 700, "Visible text");
    content.push_str("BT /F1 12 Tf 72 -100 Td ");
    for _ in 0..=MAX_PAGE_ELEMENTS {
        content.push_str("(x) ' ");
    }
    content.push_str("ET");
    let report = outside_report(LETTER, &[&content]);
    assert_eq!(page_order(&report, 0), ["Visible text"]);
    assert_eq!(
        outside_messages(&report),
        [format!(
            "{} text pieces of this PDF lie entirely outside the page's visible box (its CropBox, else its MediaBox) on page 1 and were omitted.",
            MAX_PAGE_ELEMENTS + 1
        )]
    );
}

#[test]
fn a_run_cut_by_the_page_edge_does_not_glue_outside_pieces_to_the_next_line() {
    let content =
        "BT /F1 12 Tf 72 700 Td (Visible) Tj 100000 0 Td (Hidden) Tj -100000 -20 Td (Next) Tj ET";
    let report = outside_report(LETTER, &[content]);
    assert_eq!(page_order(&report, 0), ["Visible", "Next"]);
}

#[test]
fn a_picture_that_only_touches_the_page_edge_is_dropped_and_one_overlapping_it_is_kept() {
    for (x, y) in [(-100, 300), (612, 300), (300, -100), (300, 792)] {
        let content = line(72, 700, "Visible text") + &picture("Im1", x, y, 100, 100);
        let report = outside_report(LETTER, &[&content]);
        assert_eq!(page_order(&report, 0), ["Visible text"], "{x},{y}");
        assert_eq!(
            outside_messages(&report),
            ["1 picture of this PDF lies entirely outside the page's visible box (its CropBox, else its MediaBox) on page 1 and was omitted."],
            "{x},{y}"
        );
    }
    for (x, y) in [(-99, 300), (611, 300), (300, -99), (300, 791)] {
        let content = line(72, 700, "Visible text") + &picture("Im1", x, y, 100, 100);
        let report = outside_report(LETTER, &[&content]);
        assert_eq!(page_order(&report, 0).len(), 2, "{x},{y}");
        assert!(outside_messages(&report).is_empty(), "{x},{y}");
    }
}

#[test]
fn a_continuation_past_the_right_margin_stays_with_the_run_that_starts_on_the_page() {
    let content = "BT /F1 12 Tf 590 700 Td (Start of run) Tj (continues past the edge) Tj ET";
    let report = outside_report(LETTER, &[content]);
    assert_eq!(
        page_order(&report, 0),
        ["Start of runcontinues past the edge"]
    );
    assert!(outside_messages(&report).is_empty());
}
