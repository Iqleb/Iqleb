use super::docx_import_support::{
    diagnostic_constructs, fixture, note, note_reference, notes_part, notes_parts, paragraph_texts,
    read_notes, Parts, NOTE_MARK,
};
use iqleb_core::rich_content::read_docx;

fn note_paragraph(kind: &str, text: &str) -> String {
    let mark = NOTE_MARK.replace("footnote", kind);
    format!(r#"<w:p>{mark}<w:r><w:t xml:space="preserve"> {text}</w:t></w:r></w:p>"#)
}

fn separator_notes(kind: &str) -> String {
    note(
        kind,
        "-1",
        r#"w:type="separator""#,
        "<w:p><w:r><w:separator/></w:r></w:p>",
    ) + &note(
        kind,
        "0",
        r#"w:type="continuationSeparator""#,
        "<w:p><w:r><w:continuationSeparator/></w:r></w:p>",
    )
}

fn pandoc_note_parts() -> Parts {
    let body = format!(
        r#"<w:p><w:r><w:t>Text with a note.</w:t></w:r>{}<w:r><w:t xml:space="preserve"> And another.</w:t></w:r>{}</w:p>"#,
        note_reference("footnote", "2"),
        note_reference("footnote", "3")
    );
    let notes = separator_notes("footnote")
        + &note(
            "footnote",
            "2",
            "",
            &note_paragraph("footnote", "The footnote body."),
        )
        + &note(
            "footnote",
            "3",
            "",
            &note_paragraph("footnote", "Second note."),
        );
    notes_parts(&body, vec![notes_part("footnote", &notes)])
}

#[test]
fn footnote_bodies_follow_the_body_next_to_numbered_marks() {
    let document = read_notes(&pandoc_note_parts());
    assert_eq!(
        paragraph_texts(&document),
        [
            "Text with a note.[1] And another.[2]",
            "[1] The footnote body.",
            "[2] Second note."
        ]
    );
    assert!(
        diagnostic_constructs(&document).is_empty(),
        "{:?}",
        document.diagnostics
    );
}

#[test]
fn footnotes_and_endnotes_share_one_numbering_in_first_reference_order() {
    let body = format!(
        "<w:p><w:r><w:t>a</w:t></w:r>{}<w:r><w:t>b</w:t></w:r>{}</w:p>",
        note_reference("endnote", "1"),
        note_reference("footnote", "1")
    );
    let parts = notes_parts(
        &body,
        vec![
            notes_part(
                "footnote",
                &(separator_notes("footnote")
                    + &note("footnote", "1", "", &note_paragraph("footnote", "foot"))),
            ),
            notes_part(
                "endnote",
                &(separator_notes("endnote")
                    + &note("endnote", "1", "", &note_paragraph("endnote", "end"))),
            ),
        ],
    );
    assert_eq!(
        paragraph_texts(&read_notes(&parts)),
        ["a[1]b[2]", "[1] end", "[2] foot"]
    );
}

#[test]
fn multi_paragraph_tabbed_linked_notes_keep_every_paragraph_and_unreferenced_notes_add_nothing() {
    let body = format!("<w:p>{}</w:p>", note_reference("footnote", "1"));
    let first = note_paragraph("footnote", "First");
    let second =
        r#"<w:p><w:r><w:t>Second</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>tabbed</w:t></w:r></w:p>"#;
    let notes = note("footnote", "1", "", &(first + second))
        + &note(
            "footnote",
            "7",
            "",
            &note_paragraph("footnote", "Never referenced"),
        );
    let parts = notes_parts(&body, vec![notes_part("footnote", &notes)]);
    assert_eq!(
        paragraph_texts(&read_notes(&parts)),
        ["[1]", "[1] First", "Second\ttabbed"]
    );
}

#[test]
fn a_note_referenced_twice_is_listed_once_and_nested_references_terminate() {
    let body = format!(
        "<w:p>{}{}</w:p>",
        note_reference("footnote", "1"),
        note_reference("footnote", "1")
    );
    let inner = format!(
        r#"<w:p>{NOTE_MARK}<w:r><w:t xml:space="preserve"> self </w:t></w:r>{}</w:p>"#,
        note_reference("footnote", "1")
    );
    let parts = notes_parts(
        &body,
        vec![notes_part("footnote", &note("footnote", "1", "", &inner))],
    );
    assert_eq!(
        paragraph_texts(&read_notes(&parts)),
        ["[1][1]", "[1] self [1]"]
    );
}

#[test]
fn a_reference_to_a_missing_note_is_named_in_a_warning() {
    let body = format!("<w:p>{}</w:p>", note_reference("footnote", "9"));
    let parts = notes_parts(
        &body,
        vec![notes_part("footnote", &separator_notes("footnote"))],
    );
    let document = read_notes(&parts);
    assert_eq!(paragraph_texts(&document), ["[1]"]);
    assert_eq!(diagnostic_constructs(&document), ["footnoteReference"]);
    assert!(document.diagnostics[0].message.contains("footnotes"));
}

#[test]
fn notes_referenced_inside_table_cells_are_listed_after_the_body() {
    let cell = format!(
        "<w:tbl><w:tr><w:tc><w:p>{}</w:p></w:tc></w:tr></w:tbl>",
        note_reference("footnote", "1")
    );
    let parts = notes_parts(
        &cell,
        vec![notes_part(
            "footnote",
            &note("footnote", "1", "", &note_paragraph("footnote", "in cell")),
        )],
    );
    let document = read_notes(&parts);
    assert_eq!(paragraph_texts(&document), ["[1] in cell"]);
}

#[test]
fn more_distinct_referenced_notes_than_the_limit_are_refused() {
    let count = 10_001;
    let body = format!(
        "<w:p>{}</w:p>",
        (1..=count)
            .map(|id| note_reference("footnote", &id.to_string()))
            .collect::<String>()
    );
    let notes: String = (1..=count)
        .map(|id| {
            note(
                "footnote",
                &id.to_string(),
                "",
                &note_paragraph("footnote", "n"),
            )
        })
        .collect();
    let (_temp, path) = fixture(&notes_parts(&body, vec![notes_part("footnote", &notes)]));
    let error = read_docx(&path).expect_err("note limit refuses");
    assert_eq!(error.kind(), "limit-exceeded");
    assert!(error.to_string().contains("notes"), "{error}");
}

#[test]
fn a_hundred_thousand_references_to_one_note_finish_quickly() {
    let body = format!(
        "<w:p>{}</w:p>",
        note_reference("footnote", "1").repeat(100_000)
    );
    let parts = notes_parts(
        &body,
        vec![notes_part(
            "footnote",
            &note("footnote", "1", "", &note_paragraph("footnote", "once")),
        )],
    );
    let started = std::time::Instant::now();
    let texts = paragraph_texts(&read_notes(&parts));
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(texts.len(), 2);
    assert_eq!(texts[1], "[1] once");
}
