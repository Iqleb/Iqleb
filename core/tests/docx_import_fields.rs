use super::docx_import_support::{
    body_document, diagnostic_constructs, document_parts, fixture, note, note_reference,
    notes_part, notes_parts, paragraph_texts, read_notes, Parts, HEADER,
};
use crate::common::{to_markdown, to_plain_text};
use iqleb_core::rich_content::read_docx;
use iqleb_core::rich_content::DocumentBlock;
use std::fs::{self};

#[test]
fn citation_fields_warn_once_however_many_the_document_holds() {
    let body = (0..257)
        .map(|n| {
            format!(
                r#"<w:p><w:r><w:t xml:space="preserve">Claim {n} </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> ADDIN ZOTERO_ITEM CSL_CITATION {{}} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>(Author {n})</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#
            )
        })
        .collect::<String>();
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let report = read_docx(&path).expect("257 citation fields must not refuse the import");
    let texts = paragraph_texts(&report.document);
    assert_eq!(texts.len(), 257);
    assert_eq!(texts[256], "Claim 256 (Author 256)");
    assert_eq!(
        diagnostic_constructs(&report.document),
        ["fldChar", "instrText"]
    );
}

fn field_char(kind: &str) -> String {
    format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#)
}

fn field_instruction(text: &str) -> String {
    format!(r#"<w:r><w:instrText xml:space="preserve">{text}</w:instrText></w:r>"#)
}

fn field_text(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn field(instruction: &str, result: &str) -> String {
    field_char("begin")
        + &field_instruction(instruction)
        + &field_char("separate")
        + result
        + &field_char("end")
}

fn nested_gender_field() -> String {
    field_char("begin")
        + &field_instruction(" IF ")
        + &field(" MERGEFIELD Gender ", &field_text("F"))
        + &field_instruction(r#" = "F" "Ms." "Mr." "#)
        + &field_char("separate")
        + &field_text("Ms.")
        + &field_char("end")
}

fn field_paragraph_texts(body: &str) -> Vec<String> {
    let (_temp, path) = fixture(&document_parts(&body_document(body)));
    paragraph_texts(&read_docx(&path).expect("DOCX imports").document)
}

#[test]
fn a_nested_field_result_inside_an_instruction_is_not_read() {
    let body = format!(
        "<w:p>{}{}{}</w:p>",
        field_text("Dear "),
        nested_gender_field(),
        field_text(" Smith")
    );
    let (temp, path) = fixture(&document_parts(&body_document(&body)));
    assert_eq!(
        paragraph_texts(&read_docx(&path).expect("DOCX imports").document),
        ["Dear Ms. Smith"]
    );
    let text = temp.path().join("nested.txt");
    to_plain_text(&path, &text).expect("plain-text conversion");
    assert_eq!(
        fs::read_to_string(&text).expect("plain-text output").trim(),
        "Dear Ms. Smith"
    );
    let markdown = temp.path().join("nested.md");
    to_markdown(&path, &markdown).expect("Markdown conversion");
    assert_eq!(
        fs::read_to_string(&markdown)
            .expect("Markdown output")
            .trim(),
        "Dear Ms. Smith"
    );
}

#[test]
fn simple_field_results_and_toc_results_with_nested_results_keep_their_text() {
    let toc_entry = field_char("begin")
        + &field_instruction(" HYPERLINK \\l _Toc1 ")
        + &field_char("separate")
        + &field_text("Intro")
        + &field_text("\t")
        + &field(" PAGEREF _Toc1 ", &field_text("3"))
        + &field_char("end");
    let toc = field_char("begin")
        + &field_instruction(" TOC \\o 1-3 ")
        + &field_char("separate")
        + &toc_entry
        + &field_char("end");
    let body = format!(
        "<w:p>{}</w:p><w:p>{}{}{}</w:p><w:p>{}</w:p>",
        field(
            " HYPERLINK \"https://example.com\" ",
            &field_text("example")
        ),
        field_text("Page "),
        field(" PAGE ", &field_text("7")),
        field_text("."),
        toc
    );
    assert_eq!(
        field_paragraph_texts(&body),
        ["example", "Page 7.", "Intro\t3"]
    );
}

#[test]
fn a_field_without_a_separator_has_no_text_and_an_unterminated_field_keeps_the_rest() {
    let date = field_char("begin")
        + &field_instruction(" DATE ")
        + &field_text("junk")
        + &field_char("end");
    let body = format!(
        "<w:p>{}{}{}</w:p><w:p>{}{}</w:p><w:p>{}</w:p>",
        field_text("on "),
        date,
        field_text(" done"),
        field_char("begin"),
        field_instruction(" IF "),
        field_text("after")
    );
    assert_eq!(field_paragraph_texts(&body), ["on  done", "", "after"]);
}

#[test]
fn field_state_survives_runs_paragraphs_and_table_cells() {
    let body = format!(
        "<w:p>{}{}</w:p><w:p>{}</w:p><w:p>{}{}</w:p>\
         <w:tbl><w:tr><w:tc><w:p>{}{}{}</w:p></w:tc><w:tc><w:p>{}{}{}</w:p></w:tc></w:tr></w:tbl>",
        field_text("a"),
        field_char("begin")
            + &field_instruction(" IF ")
            + &field_text("gone")
            + &field_char("separate"),
        field_text("shown"),
        field_text("also") + &field_char("end"),
        field_text("z"),
        field_char("begin"),
        field_instruction(" X "),
        field_char("separate"),
        field_text("cell-shown"),
        field_text("c2"),
        field_char("end")
    );
    assert_eq!(field_paragraph_texts(&body), ["a", "shown", "alsoz"]);
    let (_temp, path) = fixture(&document_parts(&body_document(&body)));
    let document = read_docx(&path).expect("DOCX imports").document;
    let cells: Vec<String> = document
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .filter_map(|block| match block {
            DocumentBlock::Table(table) => Some(table),
            _ => None,
        })
        .flat_map(|table| &table.rows)
        .flat_map(|row| &row.cells)
        .flat_map(|cell| &cell.paragraphs)
        .map(|paragraph| paragraph.runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    assert_eq!(cells, ["", "cell-shownc2"]);
}

#[test]
fn fld_simple_children_and_instruction_text_beside_text_are_unchanged() {
    let body = format!(
        "<w:p><w:fldSimple w:instr=\" PAGE \"><w:r><w:t>5</w:t></w:r></w:fldSimple>{}</w:p>\
         <w:p><w:r><w:instrText>ignored</w:instrText><w:t>kept</w:t></w:r></w:p>",
        field_text("!")
    );
    assert_eq!(field_paragraph_texts(&body), ["5!", "kept"]);
}

#[test]
fn nested_fields_in_headers_and_footnotes_hide_their_instruction_results() {
    let nested = nested_gender_field();
    let parts = notes_parts(
        &format!("<w:p>{}</w:p>", note_reference("footnote", "1")),
        vec![notes_part(
            "footnote",
            &note(
                "footnote",
                "1",
                "",
                &format!("<w:p>{}{}</w:p>", field_text("note "), nested),
            ),
        )],
    );
    assert!(paragraph_texts(&read_notes(&parts)).contains(&"[1] note Ms.".to_owned()));

    let parts = Parts {
        header: HEADER.replace("<w:p>", &format!("<w:p>{nested}")),
        ..Parts::default()
    };
    let (_temp, path) = fixture(&parts);
    let document = read_docx(&path).expect("DOCX imports").document;
    let header = &document.header_footers[document.sections[0]
        .headers
        .default
        .as_ref()
        .expect("header")];
    let text: String = header.paragraphs[0]
        .runs
        .iter()
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(text, "Ms.Representative header");
}

#[test]
fn pathological_field_nesting_finishes_in_linear_time() {
    let begins = field_char("begin").repeat(50_000);
    let body = format!(
        "<w:p>{begins}{}</w:p><w:p>{}</w:p>",
        field_text("deep"),
        field_text("tail")
    );
    let started = std::time::Instant::now();
    let texts = field_paragraph_texts(&body);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(texts, ["", "tail"]);

    let runs = field_text("x").repeat(150_000);
    let body = format!(
        "<w:p>{}{}{}{}</w:p>",
        field_char("begin"),
        runs,
        field_char("separate"),
        field_text("ok") + &field_char("end")
    );
    let started = std::time::Instant::now();
    let texts = field_paragraph_texts(&body);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(texts, ["ok"]);
}
