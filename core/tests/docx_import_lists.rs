use super::docx_import_support::{
    fixture, list_body_parts, list_item, list_outputs, list_parts, list_parts_with_styles,
    numbered, styled, Parts, DOCUMENT, HEADER, LIST_STYLES,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::Diagnostic;
use iqleb_core::rich_content::DiagnosticAction;
use iqleb_core::rich_content::DiagnosticLocation;
use iqleb_core::rich_content::DiagnosticReason;
use iqleb_core::rich_content::FidelityImpact;
use std::path::Path;

fn list_warning(part: &str) -> Diagnostic {
    Diagnostic::unsupported(
        DiagnosticLocation {
            package_part: Some(part.to_owned()),
            ..DiagnosticLocation::default()
        },
        "list",
        DiagnosticAction::Flattened,
        FidelityImpact::PartialContent,
        "List numbers and bullets are not represented; item paragraphs are retained in flow order.",
    )
    .expect("valid list warning")
    .with_reason(DiagnosticReason::new("docx-list-flattened"))
}

fn list_warnings(path: &Path) -> Vec<Diagnostic> {
    let output = tempfile::tempdir().expect("output directory");
    let imported = read_docx(path)
        .expect("list DOCX imports")
        .document
        .diagnostics;
    let markdown =
        to_markdown(path, &output.path().join("list.md")).expect("DOCX Markdown conversion");
    let text =
        to_plain_text(path, &output.path().join("list.txt")).expect("DOCX plain-text conversion");
    imported
        .into_iter()
        .chain(
            [markdown, text]
                .into_iter()
                .flat_map(|report| report.document.expect("document report").diagnostics),
        )
        .filter(|diagnostic| diagnostic.construct == "list")
        .collect()
}

#[test]
fn list_items_keep_their_numbers_and_bullets_in_markdown_and_plain_text() {
    let body = [
        "<w:p><w:r><w:t>Steps:</w:t></w:r></w:p>".to_owned(),
        styled("ListNumber", "Unplug the device"),
        numbered(2, 1, "Loosen the screws"),
        styled("StepNumber", "Remove the cover"),
        "<w:p><w:r><w:t>Then:</w:t></w:r></w:p>".to_owned(),
        numbered(9, 0, "Close the lid"),
        styled("ListBullet", "Keep the screws"),
        list_item(
            r#"<w:pStyle w:val="ListBullet"/><w:numPr><w:ilvl w:val="1"/></w:numPr>"#,
            "Keep the washers",
        ),
        numbered(3, 0, "Start over"),
        numbered(3, 0, "Carry on"),
        numbered(4, 0, "First option"),
        numbered(4, 1, "Detail"),
        numbered(4, 1, "Detail two"),
        numbered(4, 0, "Second option"),
        numbered(7, 0, "Fifth"),
    ]
    .concat();
    let (_temp, path) = fixture(&list_body_parts(&body));
    let (markdown, text) = list_outputs(&path);
    assert_eq!(
        markdown,
        "Steps:\n\n1. Unplug the device\n\n   1. Loosen the screws\n\n2. Remove the cover\n\nThen:\n\n3. Close the lid\n\n- Keep the screws\n\n  - Keep the washers\n\n1. Start over\n\n2. Carry on\n\n1) First option\n\n   1. Detail\n\n   2. Detail two\n\n2) Second option\n\n5. Fifth\n"
    );
    assert_eq!(
        text,
        "Steps:\n\n1. Unplug the device\n\n  1.1. Loosen the screws\n\n2. Remove the cover\n\nThen:\n\n3. Close the lid\n\n• Keep the screws\n\n  • Keep the washers\n\n1. Start over\n\n2. Carry on\n\na) First option\n\n  (i) Detail\n\n  (ii) Detail two\n\nb) Second option\n\nV. Fifth\n"
    );
    assert_eq!(list_warnings(&path), Vec::<Diagnostic>::new());
}

pub(super) const RESTART_NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1.%2."/></w:lvl></w:abstractNum><w:abstractNum w:abstractNumId="2"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperLetter"/><w:lvlText w:val="%1)"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num><w:num w:numId="3"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num><w:num w:numId="4"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="7"/></w:lvlOverride></w:num><w:num w:numId="5"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="1"><w:startOverride w:val="5"/></w:lvlOverride></w:num><w:num w:numId="6"><w:abstractNumId w:val="2"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride></w:num><w:num w:numId="7"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:startOverride w:val="1"/></w:lvlOverride><w:lvlOverride w:ilvl="1"><w:startOverride w:val="5"/></w:lvlOverride></w:num><w:num w:numId="8"><w:abstractNumId w:val="1"/><w:lvlOverride w:ilvl="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1)"/></w:lvl></w:lvlOverride></w:num></w:numbering>"#;

fn restart_numbers(rows: &[(u32, u8)]) -> (String, String) {
    let body: String = rows
        .iter()
        .enumerate()
        .map(|(index, (num_id, level))| numbered(*num_id, *level, &format!("i{index}")))
        .collect();
    let mut parts = list_body_parts(&body);
    parts.extra[1] = ("word/numbering.xml", RESTART_NUMBERING.to_owned());
    let (_temp, path) = fixture(&parts);
    let (markdown, text) = list_outputs(&path);
    let markers = |output: &str| {
        output
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| line.split_whitespace().next().unwrap_or("").to_owned())
            .collect::<Vec<_>>()
            .join(" ")
    };
    (markers(&markdown).replace(')', "."), markers(&text))
}

#[test]
fn a_restart_on_one_item_is_continued_by_the_plain_items_after_it() {
    let cases: &[(&[(u32, u8)], &str)] = &[
        (
            &[(3, 0), (1, 0), (1, 0), (4, 0), (1, 0), (4, 0), (1, 0)],
            "1. 2. 3. 7. 8. 9. 10.",
        ),
        (&[(3, 0), (1, 0), (1, 0), (1, 0)], "1. 2. 3. 4."),
        (&[(1, 0), (3, 0), (3, 0), (1, 0)], "1. 1. 2. 3."),
        (&[(3, 0), (3, 0), (1, 0), (1, 0)], "1. 2. 3. 4."),
        (&[(3, 0), (4, 0), (3, 0), (4, 0)], "1. 7. 8. 9."),
        (&[(4, 0), (1, 0), (4, 0), (4, 0)], "7. 8. 9. 10."),
        (
            &[(1, 0), (1, 0), (3, 0), (3, 0), (1, 0), (4, 0), (1, 0)],
            "1. 2. 1. 2. 3. 7. 8.",
        ),
        (&[(1, 0), (1, 0), (3, 0), (3, 0), (3, 0)], "1. 2. 1. 2. 3."),
        (&[(1, 0), (8, 0), (8, 0), (1, 0), (1, 0)], "1. I) II) 2. 3."),
        (
            &[(1, 0), (2, 0), (1, 0), (6, 0), (2, 0), (6, 0)],
            "1. A) 2. A) B) C)",
        ),
    ];
    for (rows, expected) in cases {
        let (markdown, text) = restart_numbers(rows);
        assert_eq!(text, *expected, "plain text for {rows:?}");
        if !expected.contains(')') {
            assert_eq!(markdown, *expected, "markdown for {rows:?}");
        }
    }
}

#[test]
fn a_restart_resets_deeper_levels_and_a_level_one_restart_keeps_level_zero() {
    let cases: &[(&[(u32, u8)], &str)] = &[
        (
            &[(1, 0), (1, 1), (1, 1), (3, 0), (1, 1), (1, 0), (1, 1)],
            "1. 1.1. 1.2. 1. 1.1. 2. 2.1.",
        ),
        (
            &[(1, 0), (1, 1), (1, 1), (5, 1), (1, 1), (1, 0), (1, 1)],
            "1. 1.1. 1.2. 1.5. 1.6. 2. 2.1.",
        ),
        (&[(1, 0), (1, 1), (5, 0), (1, 1)], "1. 1.1. 2. 2.1."),
        (
            &[(1, 0), (1, 1), (1, 1), (7, 0), (1, 1), (7, 1)],
            "1. 1.1. 1.2. 1. 1.1. 1.5.",
        ),
    ];
    for (rows, expected) in cases {
        let (_, text) = restart_numbers(rows);
        assert_eq!(text, *expected, "plain text for {rows:?}");
    }
}

#[test]
fn list_styles_number_their_items_in_markdown_and_plain_text() {
    let numbered = "1. Unplug the device\n\n2. Remove the cover";
    for (style, markdown, text) in [
        ("ListNumber", numbered, numbered),
        ("StepNumber", numbered, numbered),
        ("NewlyNumbered", numbered, numbered),
        (
            "ListBullet",
            "- Unplug the device\n\n- Remove the cover",
            "• Unplug the device\n\n• Remove the cover",
        ),
    ] {
        let body = format!(
            "<w:p><w:r><w:t>Steps:</w:t></w:r></w:p>{}{}",
            styled(style, "Unplug the device"),
            styled(style, "Remove the cover")
        );
        let (_temp, path) = fixture(&list_body_parts(&body));
        assert_eq!(
            list_outputs(&path),
            (
                format!("Steps:\n\n{markdown}\n"),
                format!("Steps:\n\n{text}\n")
            ),
            "{style}"
        );
        assert_eq!(list_warnings(&path), Vec::<Diagnostic>::new(), "{style}");
    }
}

#[test]
fn directly_numbered_paragraphs_keep_their_markers_in_markdown_and_plain_text() {
    for (properties, markdown, text) in [
        (
            r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="9"/></w:numPr>"#,
            "1. Payment is due in 30 days",
            "1. Payment is due in 30 days",
        ),
        (
            r#"<w:pStyle w:val="ListParagraph"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>"#,
            "- Payment is due in 30 days",
            "• Payment is due in 30 days",
        ),
        (
            r#"<w:pStyle w:val="ListNumber"/><w:numPr><w:ilvl w:val="1"/></w:numPr>"#,
            "1. Payment is due in 30 days",
            "  1.1. Payment is due in 30 days",
        ),
    ] {
        let body = format!(
            "<w:p><w:r><w:t>Clauses:</w:t></w:r></w:p>{}",
            list_item(properties, "Payment is due in 30 days")
        );
        let (_temp, path) = fixture(&list_body_parts(&body));
        assert_eq!(
            list_outputs(&path),
            (
                format!("Clauses:\n\n{markdown}\n"),
                format!("Clauses:\n\n{text}\n")
            ),
            "{properties}"
        );
        assert_eq!(
            list_warnings(&path),
            Vec::<Diagnostic>::new(),
            "{properties}"
        );
    }
}

#[test]
fn numbering_without_a_renderable_marker_keeps_the_list_warning() {
    for (num_id, level) in [(5, 0), (5, 1), (5, 2), (4, 2), (6, 0), (42, 0)] {
        let body = format!(
            "<w:p><w:r><w:t>Clauses:</w:t></w:r></w:p>{}",
            numbered(num_id, level, "Payment is due in 30 days")
        );
        let (_temp, path) = fixture(&list_body_parts(&body));
        assert_eq!(
            list_outputs(&path),
            (
                "Clauses:\n\nPayment is due in 30 days\n".to_owned(),
                "Clauses:\n\nPayment is due in 30 days\n".to_owned()
            ),
            "{num_id} {level}"
        );
        assert_eq!(
            list_warnings(&path),
            vec![list_warning("word/document.xml"); 3],
            "{num_id} {level}"
        );
    }
}

#[test]
fn list_items_in_table_cells_keep_their_markers() {
    let parts = Parts {
        document: DOCUMENT.replace(
            "<w:tc><w:p><w:r><w:t>A1</w:t>",
            r#"<w:tc><w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>A1</w:t>"#,
        ),
        ..list_parts()
    };
    let (_temp, path) = fixture(&parts);
    let (markdown, text) = list_outputs(&path);
    assert!(markdown.contains("| 1. A1 |"), "{markdown}");
    assert!(text.contains("1. A1 | "), "{text}");
}

#[test]
fn a_numbered_heading_is_written_inside_its_item() {
    let body = list_item(
        r#"<w:pStyle w:val="Heading1"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr>"#,
        "Scope",
    );
    let (_temp, path) = fixture(&list_body_parts(&body));
    assert_eq!(
        list_outputs(&path),
        (
            "1. # Scope
"
            .to_owned(),
            "1. Scope
"
            .to_owned()
        )
    );
}

#[test]
fn unrendered_list_items_in_table_cells_and_headers_are_reported_in_their_own_part() {
    let unrendered =
        r#"<w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="42"/></w:numPr></w:pPr>"#;
    let parts = Parts {
        document: DOCUMENT.replace(
            "<w:tc><w:p><w:r><w:t>A1</w:t>",
            &format!("<w:tc><w:p>{unrendered}<w:r><w:t>A1</w:t>"),
        ),
        header: HEADER.replace("<w:p>", &format!("<w:p>{unrendered}")),
        ..list_parts()
    };
    let (_temp, path) = fixture(&parts);
    let expected = [
        list_warning("word/document.xml"),
        list_warning("word/header1.xml"),
    ];
    assert_eq!(list_warnings(&path), vec![expected; 3].concat());
}

#[test]
fn unnumbered_paragraphs_report_no_list_warning() {
    let body = [
        "",
        r#"<w:pStyle w:val="ListParagraph"/>"#,
        r#"<w:pStyle w:val="ListNumber"/><w:numPr><w:ilvl w:val="0"/><w:numId w:val="0"/></w:numPr>"#,
        r#"<w:pStyle w:val="PlainBullet"/>"#,
        r#"<w:pStyle w:val="FormerlyNumbered"/>"#,
        r#"<w:pStyle w:val="LoopA"/>"#,
        r#"<w:pStyle w:val="Missing"/>"#,
        r#"<w:numPr><w:ilvl w:val="1"/></w:numPr>"#,
        r#"<w:pPrChange w:id="1" w:author="Editor"><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr></w:pPrChange>"#,
    ]
    .map(|properties| {
        format!(r#"<w:p><w:pPr>{properties}</w:pPr><w:r><w:t>Not a list item</w:t></w:r></w:p>"#)
    })
    .concat();
    let (_temp, path) = fixture(&list_body_parts(&body));
    assert_eq!(list_warnings(&path), Vec::<Diagnostic>::new());
}

#[test]
fn a_numbered_default_paragraph_style_numbers_its_paragraphs() {
    let styles = LIST_STYLES.replace(
        r#"<w:name w:val="Normal"/>"#,
        r#"<w:name w:val="Normal"/><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr>"#,
    );
    for properties in [
        "",
        r#"<w:pPr><w:jc w:val="left"/></w:pPr>"#,
        r#"<w:pPr><w:pStyle w:val="Missing"/></w:pPr>"#,
    ] {
        let body =
            format!("<w:p>{properties}<w:r><w:t>Payment is due in 30 days</w:t></w:r></w:p>");
        let (_temp, path) = fixture(&list_parts_with_styles(&body, styles.clone()));
        assert_eq!(
            list_outputs(&path),
            (
                "1. Payment is due in 30 days\n".to_owned(),
                "1. Payment is due in 30 days\n".to_owned()
            ),
            "{properties}"
        );
        assert_eq!(
            list_warnings(&path),
            Vec::<Diagnostic>::new(),
            "{properties}"
        );
    }
    let (_temp, path) = fixture(&list_parts_with_styles(
        r#"<w:p><w:pPr><w:numPr><w:numId w:val="0"/></w:numPr></w:pPr><w:r><w:t>Not a list item</w:t></w:r></w:p>"#,
        styles,
    ));
    assert_eq!(list_warnings(&path), Vec::<Diagnostic>::new());
}
