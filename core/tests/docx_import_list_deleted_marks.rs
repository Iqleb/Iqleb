use super::docx_import_lists::RESTART_NUMBERING;
use super::docx_import_support::{
    body_document, document_parts, fixture, list_body_parts, list_item, list_outputs, note,
    note_reference, notes_part, notes_parts, numbered, Parts, DOCUMENT, FOOTER, HEADER,
};

const MARK_DELETED: &str =
    r#"<w:rPr><w:del w:id="1" w:author="A" w:date="2024-01-01T00:00:00Z"/></w:rPr>"#;

fn deleted(num_id: u32, level: u8, text: &str) -> String {
    list_item(
        &format!(
            r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{num_id}"/></w:numPr>{MARK_DELETED}"#
        ),
        text,
    )
}

fn plain(text: &str) -> String {
    list_item("", text)
}

fn outputs(body: &[String]) -> (String, String) {
    let mut parts = list_body_parts(&body.concat());
    parts.extra[1] = ("word/numbering.xml", RESTART_NUMBERING.to_owned());
    let (_temp, path) = fixture(&parts);
    list_outputs(&path)
}

fn assert_numbered(body: &[String], markdown: &str, text: &str) {
    let (actual_markdown, actual_text) = outputs(body);
    assert_eq!(actual_markdown, markdown);
    assert_eq!(actual_text, text);
}

#[test]
fn a_joined_middle_item_does_not_advance_the_list_counter() {
    assert_numbered(
        &[
            numbered(1, 0, "a"),
            deleted(1, 0, "b"),
            numbered(1, 0, "c"),
            numbered(1, 0, "d"),
        ],
        "1. a\n\n2. bc\n\n3. d\n",
        "1. a\n\n2. bc\n\n3. d\n",
    );
}

#[test]
fn a_joined_first_item_leaves_the_list_starting_at_one() {
    assert_numbered(
        &[deleted(1, 0, "a"), numbered(1, 0, "b"), numbered(1, 0, "c")],
        "1. ab\n\n2. c\n",
        "1. ab\n\n2. c\n",
    );
}

#[test]
fn a_joined_only_item_is_one_item() {
    assert_numbered(
        &[deleted(1, 0, "a"), numbered(1, 0, "b")],
        "1. ab\n",
        "1. ab\n",
    );
}

#[test]
fn a_chain_of_joined_items_is_one_item() {
    assert_numbered(
        &[
            numbered(1, 0, "a"),
            deleted(1, 0, "b"),
            deleted(1, 0, "c"),
            numbered(1, 0, "d"),
            numbered(1, 0, "e"),
        ],
        "1. a\n\n2. bcd\n\n3. e\n",
        "1. a\n\n2. bcd\n\n3. e\n",
    );
}

#[test]
fn a_list_item_joined_with_a_plain_paragraph_takes_the_surviving_paragraph_properties() {
    assert_numbered(
        &[deleted(1, 0, "a"), plain("plain"), numbered(1, 0, "c")],
        "aplain\n\n1. c\n",
        "aplain\n\n1. c\n",
    );
}

#[test]
fn a_plain_paragraph_joined_with_a_list_item_makes_one_list_item() {
    assert_numbered(
        &[
            numbered(1, 0, "a"),
            list_item(MARK_DELETED, "x"),
            numbered(1, 0, "b"),
            numbered(1, 0, "c"),
        ],
        "1. a\n\n2. xb\n\n3. c\n",
        "1. a\n\n2. xb\n\n3. c\n",
    );
}

#[test]
fn joined_items_at_nested_levels_do_not_advance_any_level() {
    assert_numbered(
        &[
            numbered(1, 0, "a"),
            numbered(1, 1, "a1"),
            deleted(1, 1, "a2"),
            numbered(1, 1, "a3"),
            deleted(1, 0, "b"),
            numbered(1, 0, "c"),
            numbered(1, 1, "c1"),
        ],
        "1. a\n\n   1. a1\n\n   2. a2a3\n\n2. bc\n\n   1. c1\n",
        "1. a\n\n  1.1. a1\n\n  1.2. a2a3\n\n2. bc\n\n  2.1. c1\n",
    );
}

#[test]
fn a_joined_item_before_a_deeper_item_keeps_the_surviving_level() {
    assert_numbered(
        &[
            numbered(1, 0, "a"),
            deleted(1, 0, "b"),
            numbered(1, 1, "c"),
            numbered(1, 0, "d"),
        ],
        "1. a\n\n   1. bc\n\n2. d\n",
        "1. a\n\n  1.1. bc\n\n2. d\n",
    );
}

#[test]
fn a_joined_item_does_not_consume_a_restart_override() {
    assert_numbered(
        &[
            numbered(1, 0, "a"),
            numbered(1, 0, "b"),
            deleted(3, 0, "c"),
            numbered(3, 0, "d"),
            numbered(3, 0, "e"),
        ],
        "1. a\n\n2. b\n\n1) cd\n\n2) e\n",
        "1. a\n\n2. b\n\n1. cd\n\n2. e\n",
    );
}

#[test]
fn a_joined_item_with_an_inserted_mark_is_still_one_item() {
    let inserted = list_item(
        r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:rPr><w:ins w:id="2" w:author="A"/><w:del w:id="1" w:author="A"/></w:rPr>"#,
        "b",
    );
    assert_numbered(
        &[numbered(1, 0, "a"), inserted, numbered(1, 0, "c")],
        "1. a\n\n2. bc\n",
        "1. a\n\n2. bc\n",
    );
}

#[test]
fn a_deleted_mark_on_an_item_with_a_page_break_keeps_its_number() {
    let broken = list_item(
        &format!(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>{MARK_DELETED}"#),
        r#"b</w:t><w:br w:type="page"/><w:t>"#,
    );
    let (markdown, _) = outputs(&[numbered(1, 0, "a"), broken, numbered(1, 0, "c")]);
    assert!(markdown.contains("1. a"), "{markdown}");
    assert!(markdown.contains("2. b"), "{markdown}");
    assert!(markdown.contains("3. c"), "{markdown}");
}

#[test]
fn a_deleted_mark_on_an_item_that_ends_a_section_keeps_its_number() {
    let ending = list_item(
        &format!(
            r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>{MARK_DELETED}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr>"#
        ),
        "b",
    );
    let (markdown, text) = outputs(&[numbered(1, 0, "a"), ending, numbered(1, 0, "c")]);
    assert!(
        markdown.contains("2. b") && markdown.contains("3. c"),
        "{markdown}"
    );
    assert!(text.contains("2. b") && text.contains("3. c"), "{text}");
}

#[test]
fn a_joined_item_does_not_make_a_used_restart_override_apply_again() {
    assert_numbered(
        &[
            numbered(3, 0, "a"),
            numbered(3, 0, "b"),
            deleted(3, 0, "c"),
            numbered(3, 0, "d"),
        ],
        "1. a\n\n2. b\n\n3. cd\n",
        "1. a\n\n2. b\n\n3. cd\n",
    );
}

fn marked(num_id: u32, text: &str, mark: bool) -> String {
    list_item(
        &format!(
            r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{num_id}"/></w:numPr>{}"#,
            if mark { MARK_DELETED } else { "" }
        ),
        text,
    )
}

fn with_numbering(mut parts: Parts) -> Parts {
    let base = list_body_parts("");
    let plain = Parts::default();
    let added = |full: &str, bare: &str, close: &str| {
        let start = bare.rfind(close).expect("closing tag");
        full[start..full.rfind(close).expect("closing tag")].to_owned()
    };
    parts.content_types = parts.content_types.replace(
        "</Types>",
        &(added(&base.content_types, &plain.content_types, "</Types>") + "</Types>"),
    );
    parts.document_rels = parts.document_rels.replace(
        "</Relationships>",
        &(added(
            &base.document_rels,
            &plain.document_rels,
            "</Relationships>",
        ) + "</Relationships>"),
    );
    parts.extra.splice(0..0, base.extra);
    parts.extra[1] = ("word/numbering.xml", RESTART_NUMBERING.to_owned());
    parts
}

fn list_text(parts: &Parts) -> (String, String) {
    let (_temp, path) = fixture(&with_numbering(parts.clone()));
    list_outputs(&path)
}

fn unjoined_matches_unmarked(build: impl Fn(bool) -> Parts) {
    let marked = list_text(&build(true));
    let unmarked = list_text(&build(false));
    assert_eq!(marked, unmarked);
}

fn body_parts(body: &str) -> Parts {
    document_parts(&body_document(body))
}

#[test]
fn an_item_whose_deleted_mark_precedes_a_table_keeps_the_numbers_of_the_unmarked_list() {
    let table = DOCUMENT
        .split("<w:tbl>")
        .nth(1)
        .map(|rest| format!("<w:tbl>{}", rest.split("</w:tbl>").next().expect("table")))
        .map(|table| format!("{table}</w:tbl>"))
        .expect("fixture table");
    unjoined_matches_unmarked(|mark| {
        body_parts(&format!(
            "{}{}{table}{}{}",
            marked(1, "a", false),
            marked(1, "b", mark),
            marked(1, "c", false),
            marked(1, "d", false)
        ))
    });
}

#[test]
fn an_item_whose_deleted_mark_ends_the_body_keeps_the_numbers_of_the_unmarked_list() {
    unjoined_matches_unmarked(|mark| {
        body_parts(&format!(
            "{}{}",
            marked(1, "a", false),
            marked(1, "b", mark)
        ))
    });
}

#[test]
fn an_item_whose_deleted_mark_ends_a_table_cell_keeps_the_numbers_of_the_unmarked_list() {
    unjoined_matches_unmarked(|mark| {
        let cell = |content: String| {
            format!(
                r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1"/></w:tblGrid><w:tr><w:tc>{content}</w:tc></w:tr><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>"#,
                marked(1, "x", false)
            )
        };
        body_parts(&format!(
            "{}{}{}",
            cell(marked(1, "a", false) + &marked(1, "b", mark)),
            marked(1, "c", false),
            marked(1, "d", false)
        ))
    });
}

fn with_trailing_note(parts: Parts) -> Parts {
    let reference = format!(
        r#"<w:p><w:r><w:t>Text</w:t></w:r>{}</w:p>"#,
        note_reference("footnote", "2")
    );
    let notes = note("footnote", "2", "", &marked(1, "m", false));
    let mut with_note = notes_parts("", vec![notes_part("footnote", &notes)]);
    with_note.document = parts
        .document
        .replacen("<w:body>", &format!("<w:body>{reference}"), 1);
    with_note.header = parts.header;
    with_note.footer = parts.footer;
    with_note
}

fn header_footer_parts() -> Parts {
    let items = marked(1, "c", false) + &marked(1, "d", false);
    Parts {
        document: DOCUMENT.replacen("<w:body>", &format!("<w:body>{items}"), 1),
        ..Parts::default()
    }
}

#[test]
fn an_item_whose_deleted_mark_ends_a_header_keeps_the_numbers_of_the_unmarked_list() {
    unjoined_matches_unmarked(|mark| {
        let mut parts = header_footer_parts();
        parts.header = HEADER.replace(
            "</w:hdr>",
            &format!("{}{}</w:hdr>", marked(1, "a", false), marked(1, "h", mark)),
        );
        parts.footer = FOOTER.replace("</w:ftr>", &format!("{}</w:ftr>", marked(1, "f", false)));
        with_trailing_note(parts)
    });
}

#[test]
fn an_item_whose_deleted_mark_ends_a_footer_keeps_the_numbers_of_the_unmarked_list() {
    unjoined_matches_unmarked(|mark| {
        let mut parts = header_footer_parts();
        parts.footer = FOOTER.replace(
            "</w:ftr>",
            &format!("{}{}</w:ftr>", marked(1, "a", false), marked(1, "h", mark)),
        );
        parts.header = HEADER.replace("</w:hdr>", &format!("{}</w:hdr>", marked(1, "f", false)));
        with_trailing_note(parts)
    });
}

#[test]
fn a_header_table_after_a_marked_item_leaves_the_numbers_of_the_unmarked_list() {
    unjoined_matches_unmarked(|mark| {
        let mut parts = header_footer_parts();
        parts.header = HEADER.replace(
            "</w:hdr>",
            &format!(
                r#"{}{}<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="1"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl>{}</w:hdr>"#,
                marked(1, "a", false),
                marked(1, "h", mark),
                marked(1, "t", false)
            ),
        );
        with_trailing_note(parts)
    });
}

#[test]
fn an_item_whose_deleted_mark_ends_a_note_keeps_the_numbers_of_the_unmarked_list() {
    unjoined_matches_unmarked(|mark| {
        let body = format!(
            r#"<w:p><w:r><w:t>Text</w:t></w:r>{}{}</w:p>{}{}"#,
            note_reference("footnote", "2"),
            note_reference("footnote", "3"),
            marked(1, "c", false),
            marked(1, "d", false)
        );
        let first = marked(1, "a", false) + &marked(1, "n", mark);
        let notes =
            note("footnote", "2", "", &first) + &note("footnote", "3", "", &marked(1, "m", false));
        notes_parts(&body, vec![notes_part("footnote", &notes)])
    });
}

#[test]
fn a_deleted_mark_on_an_item_without_a_renderable_marker_does_not_undo_the_previous_item() {
    assert_numbered(
        &[
            numbered(1, 0, "a"),
            deleted(42, 0, "b"),
            numbered(1, 0, "c"),
        ],
        "1. a\n\n2. bc\n",
        "1. a\n\n2. bc\n",
    );
}

const MIXED_NUMBERING: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="-"/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%2."/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#;

#[test]
fn a_joined_bullet_over_a_numbered_level_does_not_reset_the_level_counter() {
    let body = [
        numbered(1, 0, "x"),
        numbered(1, 1, "a"),
        numbered(1, 1, "b"),
        deleted(1, 0, "y"),
        numbered(1, 1, "c"),
    ]
    .concat();
    let mut parts = list_body_parts(&body);
    parts.extra[1] = ("word/numbering.xml", MIXED_NUMBERING.to_owned());
    let (_temp, path) = fixture(&parts);
    let (markdown, text) = list_outputs(&path);
    assert!(markdown.contains("3. yc"), "{markdown}");
    assert!(text.contains("3. yc"), "{text}");
}
