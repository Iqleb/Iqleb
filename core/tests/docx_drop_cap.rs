use crate::common::{to_markdown, to_plain_text};
use crate::docx_import_support::{fixture, Parts, DOCUMENT_RELS};
use std::fs;
use std::path::PathBuf;

use iqleb_core::rich_content::{read_docx, Document, DocumentBlock, Paragraph};
use tempfile::TempDir;

fn docx(body: &str) -> (TempDir, PathBuf) {
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    let document_rels = DOCUMENT_RELS
        .lines()
        .filter(|line| !line.contains("rImage"))
        .collect::<Vec<_>>()
        .join("\n");
    fixture(&Parts {
        document,
        document_rels,
        with_image: false,
        ..Parts::default()
    })
}

fn cap(text: &str, attributes: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:framePr {attributes} w:lines="3" w:wrap="around" w:vAnchor="text" w:hAnchor="text"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
    )
}

fn drop_cap(text: &str) -> String {
    cap(text, r#"w:dropCap="drop""#)
}

fn paragraph(text: &str) -> String {
    format!(r#"<w:p><w:r><w:t xml:space="preserve">{text}</w:t></w:r></w:p>"#)
}

fn styled(style: &str, text: &str) -> String {
    format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

fn table(inner: &str) -> String {
    format!(
        r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc>{inner}</w:tc></w:tr></w:tbl>"#
    )
}

fn document(body: &str) -> Document {
    let (_temp, path) = docx(body);
    read_docx(&path).expect("DOCX imports").document
}

fn texts(body: &str) -> Vec<String> {
    document(body)
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .flat_map(|block| match block {
            DocumentBlock::Paragraph(paragraph) => vec![paragraph],
            DocumentBlock::Table(table) => table
                .rows
                .iter()
                .flat_map(|row| &row.cells)
                .flat_map(|cell| &cell.paragraphs)
                .collect(),
            _ => Vec::new(),
        })
        .map(|paragraph: &Paragraph| paragraph.runs.iter().map(|run| run.text.as_str()).collect())
        .collect()
}

fn markdown(body: &str) -> String {
    let (temp, path) = docx(body);
    let output = temp.path().join("cap.md");
    to_markdown(&path, &output).expect("DOCX markdown conversion");
    fs::read_to_string(output).expect("read Markdown")
}

fn plain_text(body: &str) -> String {
    let (temp, path) = docx(body);
    let output = temp.path().join("cap.txt");
    to_plain_text(&path, &output).expect("DOCX plain-text conversion");
    fs::read_to_string(output).expect("read plain text")
}

#[test]
fn a_drop_cap_joins_the_paragraph_that_follows_it_in_markdown_and_plain_text() {
    let body = format!(
        "{}{}",
        drop_cap("D"),
        paragraph("rop cap starts this paragraph.")
    );
    assert_eq!(markdown(&body).trim(), "Drop cap starts this paragraph.");
    assert_eq!(plain_text(&body).trim(), "Drop cap starts this paragraph.");
}

#[test]
fn a_margin_drop_cap_joins_the_paragraph_that_follows_it() {
    let body = format!(
        "{}{}",
        cap("D", r#"w:dropCap="margin""#),
        paragraph("rop cap in margin.")
    );
    assert_eq!(texts(&body), ["Drop cap in margin."]);
}

#[test]
fn a_quote_mark_and_a_letter_join_the_paragraph_that_follows() {
    let body = format!("{}{}", drop_cap("“T"), paragraph("he quick."));
    assert_eq!(texts(&body), ["“The quick."]);
}

#[test]
fn the_line_count_does_not_change_the_join() {
    for lines in ["2", "3", "4"] {
        let body = format!(
            r#"<w:p><w:pPr><w:framePr w:dropCap="drop" w:lines="{lines}"/></w:pPr><w:r><w:t>D</w:t></w:r></w:p>{}"#,
            paragraph("rop.")
        );
        assert_eq!(texts(&body), ["Drop."], "lines {lines}");
    }
}

#[test]
fn a_drop_cap_joins_the_next_paragraph_in_the_same_table_cell() {
    let body = table(&format!(
        "{}{}",
        drop_cap("D"),
        paragraph("rop cap in a cell.")
    ));
    assert_eq!(texts(&body), ["Drop cap in a cell."]);
}

#[test]
fn a_drop_cap_does_not_join_across_a_cell_boundary() {
    let body = format!(
        "{}{}{}",
        table(&format!("{}{}", paragraph("a"), drop_cap("D"))),
        paragraph("rest"),
        paragraph("end")
    );
    assert_eq!(texts(&body), ["a", "D", "rest", "end"]);
}

#[test]
fn a_drop_cap_that_ends_the_document_stays_its_own_paragraph() {
    let body = format!("{}{}", paragraph("before"), drop_cap("D"));
    assert_eq!(texts(&body), ["before", "D"]);
}

#[test]
fn a_drop_cap_followed_by_an_empty_paragraph_joins_the_next_paragraph_with_text() {
    let body = format!("{}<w:p></w:p>{}", drop_cap("D"), paragraph("after"));
    assert_eq!(texts(&body), ["Dafter"]);
}

#[test]
fn a_drop_cap_keeps_the_style_of_the_heading_that_follows() {
    let body = format!("{}{}", drop_cap("D"), styled("Heading1", "rop heading"));
    assert_eq!(texts(&body), ["Drop heading"]);
    assert_eq!(markdown(&body).trim(), "# Drop heading");
}

#[test]
fn a_drop_cap_joins_a_list_item_that_follows() {
    let item = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>ist item</w:t></w:r></w:p>"#;
    let body = format!("{}{}", drop_cap("L"), item);
    assert_eq!(texts(&body), ["List item"]);
}

#[test]
fn a_drop_cap_followed_by_a_table_keeps_the_order_and_does_not_join() {
    let body = format!(
        "{}{}{}",
        drop_cap("D"),
        table(&paragraph("x")),
        paragraph("rest")
    );
    assert_eq!(texts(&body), ["D", "x", "rest"]);
}

#[test]
fn tracked_insertions_in_the_following_paragraph_join_the_drop_cap() {
    let tracked =
        r#"<w:p><w:ins w:id="1" w:author="a"><w:r><w:t>rop tracked.</w:t></w:r></w:ins></w:p>"#;
    let body = format!("{}{}", drop_cap("D"), tracked);
    assert_eq!(texts(&body), ["Drop tracked."]);
}

#[test]
fn a_tracked_insertion_inside_the_drop_cap_still_joins() {
    let cap = r#"<w:p><w:pPr><w:framePr w:dropCap="drop" w:lines="3"/></w:pPr><w:ins w:id="1" w:author="a"><w:r><w:t>D</w:t></w:r></w:ins></w:p>"#;
    let body = format!("{}{}", cap, paragraph("rop."));
    assert_eq!(texts(&body), ["Drop."]);
}

#[test]
fn a_text_frame_without_drop_cap_is_not_joined() {
    let body = format!(
        "{}{}",
        cap("D", ""),
        paragraph("rop cap starts this paragraph.")
    );
    assert_eq!(texts(&body), ["D", "rop cap starts this paragraph."]);
}

#[test]
fn a_frame_with_another_drop_cap_value_is_not_joined() {
    let body = format!("{}{}", cap("D", r#"w:dropCap="none""#), paragraph("rop."));
    assert_eq!(texts(&body), ["D", "rop."]);
}

#[test]
fn a_frame_paragraph_longer_than_three_characters_is_not_joined() {
    let body = format!("{}{}", drop_cap("Drop"), paragraph("rop."));
    assert_eq!(texts(&body), ["Drop", "rop."]);
}

#[test]
fn a_frame_paragraph_of_exactly_three_characters_is_joined() {
    let body = format!("{}{}", drop_cap("“‘T"), paragraph("he."));
    assert_eq!(texts(&body), ["“‘The."]);
}

#[test]
fn a_frame_paragraph_with_a_tab_is_not_joined() {
    let tabbed =
        r#"<w:p><w:pPr><w:framePr w:dropCap="drop"/></w:pPr><w:r><w:t>D</w:t><w:tab/></w:r></w:p>"#;
    let body = format!("{}{}", tabbed, paragraph("rop."));
    assert_eq!(texts(&body).len(), 2);
}

#[test]
fn an_empty_drop_cap_paragraph_is_kept() {
    let body = format!("{}{}", drop_cap(""), paragraph("rop."));
    assert_eq!(texts(&body), ["", "rop."]);
}

#[test]
fn two_drop_caps_in_a_row_join_only_the_second_to_the_text() {
    let body = format!("{}{}{}", drop_cap("A"), drop_cap("B"), paragraph("rop."));
    assert_eq!(texts(&body), ["A", "Brop."]);
}

#[test]
fn a_drop_cap_joins_the_paragraph_that_ends_a_section() {
    let end = r#"<w:p><w:pPr><w:sectPr/></w:pPr><w:r><w:t>last</w:t></w:r></w:p>"#;
    let body = format!("{}{}{}", drop_cap("D"), end, paragraph("next"));
    assert_eq!(texts(&body), ["Dlast", "next"]);
}

#[test]
fn a_drop_cap_that_ends_a_section_stays_its_own_paragraph_and_keeps_the_section() {
    let ending = r#"<w:p><w:pPr><w:framePr w:dropCap="drop" w:lines="3"/><w:sectPr><w:pgSz w:w="100" w:h="100"/></w:sectPr></w:pPr><w:r><w:t>D</w:t></w:r></w:p>"#;
    let body = format!("{}{}", ending, paragraph("next"));
    assert_eq!(texts(&body), ["D", "next"]);
    assert_eq!(document(&body).sections.len(), 2);
}

#[test]
fn a_drop_cap_with_a_page_break_stays_its_own_paragraph_and_keeps_the_break() {
    let broken = r#"<w:p><w:pPr><w:framePr w:dropCap="drop" w:lines="3"/></w:pPr><w:r><w:t>D</w:t></w:r><w:r><w:br w:type="page"/></w:r></w:p>"#;
    let body = format!("{}{}", broken, paragraph("next"));
    let document = document(&body);
    let breaks = document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter(|block| matches!(block, DocumentBlock::PageBreak))
        .count();
    assert_eq!(breaks, 1);
    assert_eq!(texts(&body), ["D", "next"]);
}

#[test]
fn a_drop_cap_after_a_tracked_deleted_paragraph_mark_joins_the_deleted_paragraph_not_the_next() {
    let deleted = r#"<w:p><w:pPr><w:rPr><w:del w:id="1" w:author="a"/></w:rPr></w:pPr><w:r><w:t>X</w:t></w:r></w:p>"#;
    let body = format!("{}{}{}", deleted, drop_cap("D"), paragraph("rest"));
    assert_eq!(texts(&body), ["XD", "rest"]);
}

#[test]
fn a_drop_cap_after_a_tracked_deleted_paragraph_mark_in_a_cell_joins_the_deleted_paragraph() {
    let deleted = r#"<w:p><w:pPr><w:rPr><w:del w:id="1" w:author="a"/></w:rPr></w:pPr><w:r><w:t>X</w:t></w:r></w:p>"#;
    let body = table(&format!(
        "{}{}{}",
        deleted,
        drop_cap("D"),
        paragraph("rest")
    ));
    assert_eq!(texts(&body), ["XD", "rest"]);
}

#[test]
fn two_drop_caps_in_a_row_in_a_cell_keep_the_first_and_join_the_second() {
    let body = table(&format!(
        "{}{}{}",
        drop_cap("A"),
        drop_cap("B"),
        paragraph("rop.")
    ));
    assert_eq!(texts(&body), ["A", "Brop."]);
}

#[test]
fn a_cell_paragraph_with_a_display_equation_after_a_drop_cap_splits_after_the_joined_text() {
    let display = r#"<w:p><w:r><w:t>ab</w:t></w:r><m:oMathPara><m:oMath><m:r><m:t>x</m:t></m:r></m:oMath></m:oMathPara></w:p>"#;
    let body = table(&format!("{}{}", drop_cap("D"), display));
    assert_eq!(texts(&body), ["Dab", "x"]);
}
