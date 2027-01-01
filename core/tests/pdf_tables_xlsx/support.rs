use crate::common::options::options_for;
use crate::common::packages::zip_part;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::{
    convert, convert_with_cancellation, ConversionCancellation, ConvertOptions, ConvertReport,
    IqlebError, OutputFormat, SheetSelector,
};
use tempfile::TempDir;

pub(super) const COLUMN_X: [i32; 4] = [72, 172, 272, 372];

pub(super) fn grid_content(rows: &[&[&str]]) -> String {
    let mut content = String::from("BT /F1 10 Tf ");
    for (row, cells) in rows.iter().enumerate() {
        for (column, text) in cells.iter().enumerate() {
            content.push_str(&format!(
                "1 0 0 1 {} {} Tm ({text}) Tj ",
                COLUMN_X[column],
                700 - 20 * row as i32
            ));
        }
    }
    content.push_str("ET");
    content
}

pub(super) fn pdf_bytes(page_attributes: &str, contents: &[String]) -> Vec<u8> {
    let kids: String = (0..contents.len())
        .map(|page| format!("{} 0 R", 3 + 2 * page))
        .collect::<Vec<_>>()
        .join(" ");
    let mut pdf = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
         2 0 obj\n<< /Type /Pages /Kids [{kids}] /Count {} >>\nendobj\n",
        contents.len()
    );
    for (page, content) in contents.iter().enumerate() {
        pdf.push_str(&format!(
            "{} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] {page_attributes} \
             /Contents {} 0 R >>\nendobj\n{} 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
            3 + 2 * page,
            4 + 2 * page,
            4 + 2 * page,
            content.len()
        ));
    }
    pdf.push_str("trailer << /Root 1 0 R >>\n%%EOF\n");
    pdf.into_bytes()
}

pub(super) fn write_grid_pdf(directory: &TempDir, name: &str, rows: &[&[&str]]) -> PathBuf {
    write_pages(directory, name, "", &[grid_content(rows)])
}

pub(super) fn write_pages(
    directory: &TempDir,
    name: &str,
    page_attributes: &str,
    contents: &[String],
) -> PathBuf {
    let path = directory.path().join(name);
    fs::write(&path, pdf_bytes(page_attributes, contents)).expect("write PDF");
    path
}

pub(super) fn two_table_pdf(directory: &TempDir) -> PathBuf {
    let first = grid_content(&[&["A", "B"], &["C", "D"], &["E", "F"]]);
    let second = grid_content(&[&["G", "H"], &["I", "J"], &["K", "L"]]);
    write_pages(directory, "two.pdf", "", &[first, second])
}

pub(super) fn to_xlsx(input: &Path) -> (Result<ConvertReport, IqlebError>, PathBuf) {
    to_format(input, OutputFormat::Xlsx, None)
}

pub(super) fn to_format(
    input: &Path,
    to: OutputFormat,
    sheet: Option<SheetSelector>,
) -> (Result<ConvertReport, IqlebError>, PathBuf) {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        sheet,
        ..Default::default()
    };
    (convert(input, &output, &options, |_| {}), output)
}

pub(super) fn to_xlsx_cancelled(input: &Path) -> (Result<ConvertReport, IqlebError>, PathBuf) {
    let output = input.with_extension("xlsx");
    let options = options_for(OutputFormat::Xlsx);
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    (
        convert_with_cancellation(input, &output, &options, &cancellation, |_| {}),
        output,
    )
}

pub(super) struct Sheet {
    pub(super) name: String,
    pub(super) cells: BTreeMap<String, String>,
}

pub(super) fn read_sheets(path: &Path) -> Vec<Sheet> {
    let shared = part_texts(&zip_part(path, "xl/sharedStrings.xml"));
    let workbook = zip_part(path, "xl/workbook.xml");
    let names: Vec<String> = attribute_values(&workbook, "<sheet ", "name");
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let xml = zip_part(path, &format!("xl/worksheets/sheet{}.xml", index + 1));
            let cells = cell_entries(&xml)
                .into_iter()
                .map(|(reference, index)| (reference, shared[index].clone()))
                .collect();
            Sheet { name, cells }
        })
        .collect()
}

fn attribute_values(xml: &str, start: &str, attribute: &str) -> Vec<String> {
    let key = format!("{attribute}=\"");
    xml.split(start)
        .skip(1)
        .map(|chunk| {
            let from = chunk.find(&key).expect("attribute") + key.len();
            let to = chunk[from..].find('"').expect("closing quote");
            unescape(&chunk[from..from + to])
        })
        .collect()
}

fn part_texts(xml: &str) -> Vec<String> {
    xml.split("<si>")
        .skip(1)
        .map(|item| {
            let item = &item[..item.find("</si>").expect("</si>")];
            let from = item.find("<t").expect("<t") + 2;
            let from = from + item[from..].find('>').expect(">") + 1;
            let to = item[from..].find("</t>").expect("</t>");
            unescape(&item[from..from + to])
        })
        .collect()
}

fn cell_entries(xml: &str) -> Vec<(String, usize)> {
    xml.split("<c r=\"")
        .skip(1)
        .map(|chunk| {
            let reference = chunk[..chunk.find('"').expect("reference")].to_owned();
            assert!(chunk.contains("t=\"s\""), "{reference} is a shared string");
            let from = chunk.find("<v>").expect("<v>") + 3;
            let to = chunk[from..].find("</v>").expect("</v>");
            (reference, chunk[from..from + to].parse().expect("index"))
        })
        .collect()
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub(super) fn grid_of(sheet: &Sheet, rows: usize, columns: usize) -> Vec<Vec<String>> {
    (0..rows)
        .map(|row| {
            (0..columns)
                .map(|column| {
                    let reference = format!("{}{}", (b'A' + column as u8) as char, row + 1);
                    sheet.cells.get(&reference).cloned().unwrap_or_default()
                })
                .collect()
        })
        .collect()
}

pub(super) fn expected(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| row.iter().map(|cell| (*cell).to_owned()).collect())
        .collect()
}
