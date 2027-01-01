use super::test_support::*;
use super::*;

#[test]
fn widget_value_joins_the_label_line() {
    let field = widget("/V (Alice Example)");
    let text = annotated_text("/Annots [6 0 R]", &[&field]);
    assert!(text.contains("Name: Alice Example"), "{text}");
}

#[test]
fn free_text_contents_below_the_label_is_its_own_line() {
    let note = "<< /Type /Annot /Subtype /FreeText /Rect [72 650 330 670] /Contents (Reviewer note: check this) >>";
    let text = annotated_text("/Annots [6 0 R]", &[note]);
    assert!(text.contains("Reviewer note: check this"), "{text}");
    assert!(!text.contains("Name: Reviewer"), "{text}");
}

#[test]
fn indirect_annots_array_and_inherited_parent_value_are_read() {
    let kid = widget("/Parent 7 0 R");
    let text = annotated_text(
        "/Annots 8 0 R",
        &[
            &kid,
            "<< /FT /Tx /V (Inherited answer) /Kids [6 0 R] >>",
            "[6 0 R]",
        ],
    );
    assert!(text.contains("Inherited answer"), "{text}");
}

#[test]
fn utf16_values_decode_as_text_strings() {
    let field = widget("/V <FEFF004100E9>");
    let text = annotated_text("/Annots [6 0 R]", &[&field]);
    assert!(text.contains("Name: Aé"), "{text}");
}

#[test]
fn hidden_empty_password_button_and_other_annotations_add_nothing() {
    let objects = [
        widget("/V (hiddenvalue) /F 2"),
        widget("/V (noviewvalue) /F 32"),
        widget("/V (emptyrect) /Rect [130 690 130 690]"),
        widget("/V (secretvalue) /Ff 8192"),
        widget("/FT /Btn /V (buttonvalue)"),
        "<< /Type /Annot /Subtype /Text /Rect [72 600 90 618] /Contents (stickynote) >>".to_owned(),
        "<< /Type /Annot /Subtype /Link /Rect [72 500 200 520] /Contents (linkcontents) /A << /S /URI /URI (https://example.com) >> >>".to_owned(),
    ];
    let objects = objects.iter().map(String::as_str).collect::<Vec<_>>();
    let annots = "/Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R]";
    let with = annotated_text(annots, &objects);
    let without = annotated_text("", &[]);
    assert_eq!(with, without);
}

#[test]
fn annotation_walk_consumes_the_traversal_budget() {
    let field = widget("/V (Alice)");
    let objects = vec![field.as_str(); 100];
    let references = (6..106).map(|id| format!("{id} 0 R")).collect::<Vec<_>>();
    let data = annotated_pdf(&format!("/Annots [{}]", references.join(" ")), &objects);
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_reference_traversals = 50;
    let error = parse_pdf(&data, &limits, &WorkControl::default()).unwrap_err();
    assert_eq!(error.code(), SafetyCode::LimitExceeded);
    assert_eq!(error.resource(), Some("reference traversals"));
}

#[test]
fn a_repeated_annotation_reference_is_read_once() {
    let field = widget("/V (Alice)");
    let references = "6 0 R ".repeat(100);
    let text = annotated_text(&format!("/Annots [{references}]"), &[&field]);
    assert_eq!(text.matches("Alice").count(), 1, "{text}");
}

#[test]
fn a_page_without_contents_still_reads_its_annotations() {
    let field = widget("/V (Alice)");
    let data = annotated_pdf("/Annots [6 0 R]", &[&field]);
    let data = String::from_utf8(data)
        .unwrap()
        .replace("/Contents 4 0 R", "")
        .into_bytes();
    assert!(converts(&data).contains("Alice"));
}

#[test]
fn undecodable_annotation_text_keeps_its_text_and_warns_once_per_page() {
    for (value, expected) in [
        ("(co\\255operate)", "co\u{FFFD}operate"),
        ("(a\\177b)", "a\u{FFFD}b"),
        ("(a\\237b)", "a\u{FFFD}b"),
        ("<FEFF0061D8000062>", "a\u{FFFD}b"),
        ("<FEFF006100>", "a\u{FFFD}"),
        ("<EFBBBF61FF62>", "a\u{FFFD}b"),
    ] {
        let data = annotated_pdf("/Annots [6 0 R]", &[&widget(&format!("/V {value}"))]);
        let text = converts(&data);
        assert!(
            text.contains(&format!("Name: {expected}")),
            "{value}: {text}"
        );
        let warnings = annotation_diagnostics(&data, "annotation text");
        assert_eq!(warnings.len(), 1, "{value}: {warnings:?}");
        assert_eq!(warnings[0].location.page, Some(1));
        assert_eq!(warnings[0].code, DiagnosticCode::UnsupportedContent);
        assert!(
            warnings[0].message.contains("1 "),
            "{}",
            warnings[0].message
        );
    }
    let clean = annotated_pdf("/Annots [6 0 R]", &[&widget("/V (John \\351)")]);
    assert!(converts(&clean).contains("Name: John \u{e9}"));
    assert!(annotation_diagnostics(&clean, "annotation text").is_empty());
}

#[test]
fn control_characters_in_annotation_text_warn_like_page_text() {
    for (value, code) in [("(a\\000b)", "U+0000"), ("(a\\001b)", "U+0001")] {
        let data = annotated_pdf("/Annots [6 0 R]", &[&widget(&format!("/V {value}"))]);
        assert!(converts(&data).contains("Name: ab"));
        let warnings = annotation_diagnostics(&data, &format!("control character {code}"));
        assert_eq!(warnings.len(), 1, "{value}: {warnings:?}");
        assert_eq!(warnings[0].location.page, Some(1));
        assert!(warnings[0].message.contains("1 occurrence"));
    }
}

#[test]
fn control_characters_in_annotation_text_on_a_page_without_contents_warn() {
    let data = annotated_pdf("/Annots [6 0 R]", &[&widget("/V (a\\001b)")]);
    let data = String::from_utf8(data)
        .unwrap()
        .replace("/Contents 4 0 R", "")
        .into_bytes();
    assert!(converts(&data).contains("ab"));
    assert_eq!(
        annotation_diagnostics(&data, "control character U+0001").len(),
        1
    );
}

#[test]
fn control_characters_in_annotations_on_many_pages_are_summarised() {
    let warnings = many_page_warnings(1_100, "A\\001B note", "control character U+0001");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].location.page, Some(1));
    assert_eq!(
        warnings[0].message,
        "1100 occurrences of U+0001 were removed because XML 1.0 cannot carry it from the text of 1100 pages, the first on page 1."
    );
}

#[test]
fn repaired_annotation_text_on_many_pages_is_summarised() {
    let warnings = many_page_warnings(5_000, "co\\255operate", "annotation text");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].location.page, Some(1));
    assert_eq!(
        warnings[0].message,
        "5000 PDF annotation text values on 5000 pages, the first on page 1, contained bytes or UTF-16 that PDF text strings cannot decode; U+FFFD stands in for each."
    );
}

fn offset_page_text(page_box: &str, shift: [i32; 2], rect: [i32; 4], note: bool) -> String {
    let [dx, dy] = shift;
    let field = format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /V (Alice) /Rect [{} {} {} {}] >>",
        rect[0] + dx,
        rect[1] + dy,
        rect[2] + dx,
        rect[3] + dy
    );
    let free_text = format!(
        "<< /Type /Annot /Subtype /FreeText /Contents (Memo) /Rect [{} {} {} {}] >>",
        rect[0] + dx + 300,
        rect[1] + dy,
        rect[2] + dx + 300,
        rect[3] + dy
    );
    let objects = [field.as_str(), free_text.as_str()];
    let annots = if note {
        "/Annots [6 0 R 7 0 R]"
    } else {
        "/Annots [6 0 R]"
    };
    let data = String::from_utf8(annotated_pdf(annots, &objects))
        .unwrap()
        .replace("/MediaBox [0 0 612 792]", page_box)
        .replace("72 720 Td", &format!("{} {} Td", 72 + dx, 720 + dy));
    converts(data.as_bytes())
}

const LABEL_RECT: [i32; 4] = [130, 710, 200, 730];

#[test]
fn annotations_inside_the_page_box_are_kept_whatever_its_origin() {
    for (page_box, shift) in [
        ("/MediaBox [100 200 712 992]", [100, 200]),
        ("/MediaBox [0 0 612 792] /CropBox [50 30 562 792]", [50, 30]),
        ("/MediaBox [-100 -200 512 592]", [-100, -200]),
        ("/MediaBox [0 0 612 792]", [0, 0]),
    ] {
        let text = offset_page_text(page_box, shift, LABEL_RECT, true);
        assert!(text.contains("Name: Alice"), "{page_box}: {text}");
        assert!(text.contains("Memo"), "{page_box}: {text}");
    }
}

#[test]
fn annotations_outside_the_crop_box_are_not_shown() {
    let boxes = "/MediaBox [0 0 612 792] /CropBox [0 300 612 792]";
    let below = offset_page_text(boxes, [0, 0], [130, 95, 330, 115], true);
    assert!(
        !below.contains("Alice") && !below.contains("Memo"),
        "{below}"
    );
    for rect in [
        [-60, 100, 0, 120],
        [100, 792, 200, 812],
        [612, 100, 700, 120],
    ] {
        let text = offset_page_text("/MediaBox [100 200 712 992]", [100, 200], rect, false);
        assert!(!text.contains("Alice"), "{rect:?}: {text}");
    }
}

#[test]
fn an_annotation_touching_the_box_edge_from_inside_is_kept() {
    let text = offset_page_text(
        "/MediaBox [100 200 712 992]",
        [100, 200],
        [-10, 100, 1, 120],
        false,
    );
    assert!(text.contains("Alice"), "{text}");
}

#[test]
fn annotations_on_a_rotated_offset_page_follow_the_page_text() {
    let text = offset_page_text(
        "/MediaBox [100 200 712 992] /Rotate 90",
        [100, 200],
        LABEL_RECT,
        true,
    );
    assert!(text.contains("Name: Alice"), "{text}");
}

fn widget_pdf(annot: &str, extra: &[(u32, &str)]) -> Vec<u8> {
    let mut objects = vec![(6, annot)];
    objects.extend_from_slice(extra);
    let mut owned = vec![(5, stream_object("BT /F1 12 Tf 72 700 Td (Name:) Tj ET"))];
    owned.extend(objects.iter().map(|(n, b)| (*n, (*b).to_owned())));
    let borrowed = owned
        .iter()
        .map(|(n, b)| (*n, b.as_str()))
        .collect::<Vec<_>>();
    object_pdf("/Contents 5 0 R /Annots [6 0 R]", &borrowed)
}

fn form_value_text(annot: &str, extra: &[(u32, &str)]) -> String {
    page_text(&widget_pdf(annot, extra))
}

const RECT: &str = "/Rect [120 695 300 715]";

#[test]
fn an_indirect_form_value_is_resolved() {
    let widget = format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) {RECT} /V 7 0 R >>");
    assert_eq!(form_value_text(&widget, &[(7, "(Alice)")]), "Name: Alice");
}

#[test]
fn an_indirect_free_text_contents_is_resolved() {
    let note = format!("<< /Type /Annot /Subtype /FreeText /Contents 7 0 R {RECT} >>");
    assert_eq!(form_value_text(&note, &[(7, "(Alice)")]), "Name: Alice");
}

#[test]
fn a_multi_select_value_is_joined_with_a_comma_and_a_space() {
    let widget = format!(
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (f) /Ff 2097152 /Opt [(Red) (Green) (Blue)] /V [(Red) (Blue)] {RECT} >>"
    );
    assert_eq!(form_value_text(&widget, &[]), "Name: Red, Blue");
}

#[test]
fn an_array_value_resolves_indirect_elements_and_ignores_other_elements() {
    let widget = format!(
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (f) /V [(Red) 7 0 R /Name 42 <426c7565>] {RECT} >>"
    );
    assert_eq!(
        form_value_text(&widget, &[(7, "(Green)")]),
        "Name: Red, Green, Blue"
    );
}

#[test]
fn an_indirect_value_that_is_no_string_is_dropped() {
    for target in ["<< /A 1 >>", "7 0 R", "/Name", "[(x)]"] {
        let widget = format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) {RECT} /V 7 0 R >>");
        assert_eq!(
            form_value_text(&widget, &[(7, target)]),
            "Name:",
            "{target}"
        );
    }
    let name = format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) {RECT} /V /Yes >>");
    assert_eq!(form_value_text(&name, &[]), "Name:");
}

#[test]
fn an_indirect_form_value_spends_the_traversal_budget() {
    let widget = format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (f) {RECT} /V 7 0 R >>");
    let stream = stream_object("BT /F1 12 Tf 72 700 Td (Name:) Tj ET");
    let data = object_pdf(
        "/Contents 5 0 R /Annots [6 0 R]",
        &[(5, stream.as_str()), (6, widget.as_str()), (7, "(Alice)")],
    );
    let mut limits = ProcessingLimits::default();
    limits.pdf.max_reference_traversals = 6;
    let error = parse_pdf(&data, &limits, &WorkControl::default()).unwrap_err();
    assert_eq!(error.resource(), Some("reference traversals"));
    limits.pdf.max_reference_traversals = 7;
    parse_pdf(&data, &limits, &WorkControl::default()).expect("one more traversal fits");
}

#[test]
fn a_repaired_first_array_element_is_still_reported_after_a_clean_last_one() {
    let widget = format!(
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (f) /V [<FEFF006100> (Bob)] {RECT} >>"
    );
    let data = widget_pdf(&widget, &[]);
    assert_eq!(page_text(&data), "Name: a\u{FFFD}, Bob");
    assert_eq!(annotation_diagnostics(&data, "annotation text").len(), 1);
}

#[test]
fn any_whitespace_shown_at_size_zero_is_skipped() {
    for text in ["(\\t)", "(\\n)", "(\\r \\f)", "(\\240)", "(\\240 \\240)"] {
        let content = format!("BT /F1 0 Tf 72 700 Td {text} Tj /F1 12 Tf (Visible text) Tj ET");
        assert_eq!(
            page_text(&size_zero_pdf(&content)),
            "Visible text",
            "{text}"
        );
    }
}

#[test]
fn a_font_size_of_exactly_1000_is_accepted() {
    let content = "BT /F1 1000 Tf ET BT /F1 12 Tf 72 700 Td (Visible text) Tj ET";
    assert_eq!(page_text(&size_zero_pdf(content)), "Visible text");
}
