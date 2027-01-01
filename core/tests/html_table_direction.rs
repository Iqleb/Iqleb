use crate::common::rich::table_document;
use std::io::{Cursor, Read};

use iqleb_core::rich_content::{write_epub, write_html, TextDirection};
use zip::ZipArchive;

fn epub_chapters(direction: TextDirection) -> String {
    let report = write_epub(&table_document(direction), "t", &|| false).expect("write epub");
    let mut archive = ZipArchive::new(Cursor::new(report.bytes)).expect("epub is a ZIP");
    let mut all = String::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("entry");
        if entry.name().expect("name").ends_with(".xhtml") {
            entry.read_to_string(&mut all).expect("UTF-8 chapter");
        }
    }
    all
}

#[test]
fn a_right_to_left_table_is_written_with_dir_rtl() {
    let html = write_html(&table_document(TextDirection::RightToLeft), "t")
        .expect("write html")
        .html;
    assert!(html.contains("<table dir=\"rtl\">"), "{html}");
}

#[test]
fn a_left_to_right_table_is_written_without_a_direction() {
    let html = write_html(&table_document(TextDirection::LeftToRight), "t")
        .expect("write html")
        .html;
    assert!(html.contains("<table>"), "{html}");
    assert!(!html.contains("<table dir"), "{html}");
}

#[test]
fn an_epub_right_to_left_table_is_written_with_dir_rtl() {
    assert!(epub_chapters(TextDirection::RightToLeft).contains("<table dir=\"rtl\">"));
}

#[test]
fn an_epub_left_to_right_table_is_written_without_a_direction() {
    assert!(!epub_chapters(TextDirection::LeftToRight).contains("<table dir"));
}
