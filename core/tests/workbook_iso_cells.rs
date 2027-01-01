use super::excel_support::{hand_built_sheet, write_hand_built_workbook};
use crate::common::ods_book::{deflated, document};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
pub(super) enum Book {
    Xlsx,
    Ods,
}

pub(super) const BOOKS: [Book; 2] = [Book::Xlsx, Book::Ods];

pub(super) fn iso_workbook(dir: &Path, book: Book, name: &str, values: &[&str]) -> PathBuf {
    match book {
        Book::Xlsx => xlsx(dir, name, values),
        Book::Ods => ods(dir, name, values),
    }
}

fn xlsx(dir: &Path, name: &str, values: &[&str]) -> PathBuf {
    let rows: String = values
        .iter()
        .enumerate()
        .map(|(i, v)| match v.strip_prefix("text:") {
            Some(text) => format!(
                r#"<row r="{0}"><c r="A{0}" t="inlineStr"><is><t>{text}</t></is></c></row>"#,
                i + 2
            ),
            None => format!(
                r#"<row r="{0}"><c r="A{0}" t="d"><v>{v}</v></c></row>"#,
                i + 2
            ),
        })
        .collect();
    let sheet = hand_built_sheet(
        "",
        &format!(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>ts</t></is></c></row>{rows}"#),
    );
    write_hand_built_workbook(dir, name, &sheet)
}

fn ods(dir: &Path, name: &str, values: &[&str]) -> PathBuf {
    let rows: String = values
        .iter()
        .map(|v| match v.strip_prefix("text:") {
            Some(text) => format!(
                r#"<table:table-row><table:table-cell office:value-type="string"><text:p>{text}</text:p></table:table-cell></table:table-row>"#
            ),
            None => format!(
                r#"<table:table-row><table:table-cell office:value-type="date" office:date-value="{v}"><text:p>x</text:p></table:table-cell></table:table-row>"#
            ),
        })
        .collect();
    let table = format!(
        r#"<table:table table:name="S"><table:table-row><table:table-cell office:value-type="string"><text:p>ts</text:p></table:table-cell></table:table-row>{rows}</table:table>"#
    );
    deflated(dir, &format!("{name}.ods"), document(&table))
}
