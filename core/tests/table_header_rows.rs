use std::io::Cursor;

use iqleb_core::OutputFormat;

use super::docx_import_support::{cell, document_parts, fixture, table_document};
use crate::common::edge_cases::run;

const MARKDOWN: &str = "| Name | Qty |\n|---|---|\n| a | 007 |\n| b | -5 |\n";
const HTML_HEADED: &str = "<table>\n<thead>\n<tr><th>Name</th><th>Qty</th></tr>\n</thead>\n<tbody>\n<tr><td>a</td><td>007</td></tr>\n<tr><td>b</td><td>-5</td></tr>\n</tbody>\n</table>\n";
const HTML_PLAIN: &str = "<table>\n<tbody>\n<tr><td>Name</td><td>Qty</td></tr>\n<tr><td>a</td><td>007</td></tr>\n</tbody>\n</table>\n";

fn converted(name: &str, bytes: &[u8], to: OutputFormat) -> Vec<u8> {
    let outcome = run(name, bytes, to);
    outcome.converted.expect("the table converts");
    outcome.output
}

fn html(name: &str, bytes: &[u8]) -> String {
    String::from_utf8(converted(name, bytes, OutputFormat::Html)).unwrap()
}

fn part(package: Vec<u8>, name: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(package)).unwrap();
    let part = archive.by_name(name).unwrap();
    std::io::read_to_string(part).unwrap()
}

fn docx(first: &str, second: &str) -> Vec<u8> {
    let rows = [(first, ["Name", "Qty"]), (second, ["a", "007"])]
        .map(|(properties, [left, right])| {
            format!(
                "<w:tr><w:trPr>{properties}</w:trPr>{}{}</w:tr>",
                cell(left),
                cell(right)
            )
        })
        .concat();
    let body = format!("<w:tbl>{rows}</w:tbl><w:p/>");
    let (_temp, path) = fixture(&document_parts(&table_document(&body)));
    std::fs::read(path).unwrap()
}

#[test]
fn the_header_row_of_a_markdown_table_is_marked_in_html() {
    let html = html("t.md", MARKDOWN.as_bytes());
    assert!(html.contains(HTML_HEADED), "{html}");
}

#[test]
fn a_markdown_table_of_only_a_header_row_has_no_body_in_html() {
    let html = html("t.md", b"| Name |\n|---|\n");
    assert!(
        html.contains("<table>\n<thead>\n<tr><th>Name</th></tr>\n</thead>\n</table>\n"),
        "{html}"
    );
}

#[test]
fn the_header_row_of_a_markdown_table_is_marked_in_epub() {
    let book = converted("t.md", MARKDOWN.as_bytes(), OutputFormat::Epub);
    let chapter = part(book, "OEBPS/chapter-0001.xhtml");
    assert!(chapter.contains(HTML_HEADED), "{chapter}");
}

#[test]
fn the_header_row_of_a_markdown_table_stays_an_ordinary_row_in_odt() {
    let content = part(
        converted("t.md", MARKDOWN.as_bytes(), OutputFormat::Odt),
        "content.xml",
    );
    assert!(!content.contains("table-header-rows"), "{content}");
    assert_eq!(content.matches("<table:table-row>").count(), 3);
}

#[test]
fn a_word_table_whose_first_row_repeats_as_a_header_is_marked_in_html() {
    for mark in [
        "<w:tblHeader/>",
        "<w:tblHeader w:val=\"true\"/>",
        "<w:tblHeader></w:tblHeader>",
    ] {
        let html = html("t.docx", &docx(mark, ""));
        assert!(
            html.contains("<thead>\n<tr><th>Name</th><th>Qty</th></tr>\n</thead>\n<tbody>\n"),
            "{html}"
        );
    }
}

#[test]
fn a_word_table_without_a_marked_first_row_gains_no_header_row() {
    for (first, second) in [
        ("", ""),
        ("", "<w:tblHeader/>"),
        ("<w:tblHeader w:val=\"0\"/>", ""),
        ("<w:tblHeader w:val=\"false\"/>", ""),
        ("<w:tblHeader w:val=\"off\"/>", ""),
    ] {
        let html = html("t.docx", &docx(first, second));
        assert!(html.contains(HTML_PLAIN), "{html}");
    }
}

#[test]
fn a_deleted_first_row_leaves_the_question_to_the_next_row() {
    let deleted = "<w:tblHeader/><w:del w:id=\"1\" w:author=\"a\"/>";
    for (second, tag) in [("<w:tblHeader/>", "th"), ("", "td")] {
        let html = html("t.docx", &docx(deleted, second));
        assert!(
            html.contains(&format!("<tr><{tag}>a</{tag}><{tag}>007</{tag}></tr>")),
            "{html}"
        );
    }
}
