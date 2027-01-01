use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use crate::common::ods_book::deflated;
use crate::common::xls_book::{write_xls_sheets, xls_record};
use crate::common::xlsb_book::{record, wide};

#[derive(Clone, Copy)]
pub(crate) enum Mark {
    Absent,
    Off,
    On,
}

pub(crate) type Grid = Vec<Vec<String>>;

pub(crate) fn grid(columns: usize, rows: usize) -> Grid {
    (0..rows)
        .map(|row| {
            (0..columns)
                .map(|column| match row {
                    0 => format!("head{}", column + 1),
                    _ => format!("cell{}x{}", row, column + 1),
                })
                .collect()
        })
        .collect()
}

fn parts(path: &Path, parts: Vec<(String, Vec<u8>)>) -> PathBuf {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, bytes) in parts {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap();
    path.to_path_buf()
}

fn column_letter(column: usize) -> char {
    char::from(b'A' + column as u8)
}

pub(crate) fn sheet_xml(grid: &Grid, views: &str) -> String {
    let rows: String = grid
        .iter()
        .enumerate()
        .map(|(row, cells)| {
            let cells: String = cells
                .iter()
                .enumerate()
                .map(|(column, text)| {
                    format!(
                        r#"<c r="{}{}" t="inlineStr"><is><t>{text}</t></is></c>"#,
                        column_letter(column),
                        row + 1
                    )
                })
                .collect();
            format!(r#"<row r="{}">{cells}</row>"#, row + 1)
        })
        .collect();
    format!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">{views}<sheetData>{rows}</sheetData></worksheet>"#
    )
}

pub(crate) fn xlsx_views(mark: Mark) -> &'static str {
    match mark {
        Mark::Absent => "",
        Mark::Off => r#"<sheetViews><sheetView workbookViewId="0" rightToLeft="0"/></sheetViews>"#,
        Mark::On => r#"<sheetViews><sheetView workbookViewId="0" rightToLeft="1"/></sheetViews>"#,
    }
}

pub(crate) fn xlsx_from(dir: &Path, name: &str, sheets: &[(&str, String)]) -> PathBuf {
    let listed: String = sheets
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            format!(
                r#"<sheet name="{name}" sheetId="{}" r:id="rId{}"/>"#,
                index + 1,
                index + 1
            )
        })
        .collect();
    let related: String = (1..=sheets.len())
        .map(|id| {
            format!(
                r#"<Relationship Id="rId{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{id}.xml"/>"#
            )
        })
        .collect();
    let mut entries = vec![
        (
            "_rels/.rels".to_string(),
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_vec(),
        ),
        (
            "xl/workbook.xml".to_string(),
            format!(
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{listed}</sheets></workbook>"#
            )
            .into_bytes(),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{related}</Relationships>"#
            )
            .into_bytes(),
        ),
    ];
    for (index, (_, xml)) in sheets.iter().enumerate() {
        entries.push((
            format!("xl/worksheets/sheet{}.xml", index + 1),
            xml.clone().into_bytes(),
        ));
    }
    parts(&dir.join(name), entries)
}

pub(crate) fn xlsx(dir: &Path, name: &str, sheets: &[(&str, Mark, &Grid)]) -> PathBuf {
    let sheets: Vec<(&str, String)> = sheets
        .iter()
        .map(|(name, mark, grid)| (*name, sheet_xml(grid, xlsx_views(*mark))))
        .collect();
    xlsx_from(dir, name, &sheets)
}

pub(crate) fn ods_styles(mark: Mark) -> &'static str {
    match mark {
        Mark::Absent => "",
        Mark::Off => {
            r#"<style:style style:name="ta1" style:family="table"><style:table-properties table:display="true" style:writing-mode="lr-tb"/></style:style>"#
        }
        Mark::On => {
            r#"<style:style style:name="ta1" style:family="table"><style:table-properties table:display="true" style:writing-mode="rl-tb"/></style:style>"#
        }
    }
}

pub(crate) fn ods_table(name: &str, style: Option<&str>, grid: &Grid) -> String {
    let rows: String = grid
        .iter()
        .map(|cells| {
            let cells: String = cells
                .iter()
                .map(|text| {
                    format!(
                        r#"<table:table-cell office:value-type="string"><text:p>{text}</text:p></table:table-cell>"#
                    )
                })
                .collect();
            format!("<table:table-row>{cells}</table:table-row>")
        })
        .collect();
    let style = style
        .map(|style| format!(r#" table:style-name="{style}""#))
        .unwrap_or_default();
    format!(r#"<table:table table:name="{name}"{style}>{rows}</table:table>"#)
}

pub(crate) fn ods_from(dir: &Path, name: &str, styles: &str, tables: &str) -> PathBuf {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:version="1.2"><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:spreadsheet>{tables}</office:spreadsheet></office:body></office:document-content>"#
    );
    deflated(dir, name, content)
}

pub(crate) fn ods(dir: &Path, name: &str, sheets: &[(&str, Mark, &Grid)]) -> PathBuf {
    let styles = r#"<style:style style:name="off" style:family="table"><style:table-properties style:writing-mode="lr-tb"/></style:style><style:style style:name="on" style:family="table"><style:table-properties style:writing-mode="rl-tb"/></style:style>"#;
    let tables: String = sheets
        .iter()
        .map(|(name, mark, grid)| {
            let style = match mark {
                Mark::Absent => None,
                Mark::Off => Some("off"),
                Mark::On => Some("on"),
            };
            ods_table(name, style, grid)
        })
        .collect();
    ods_from(dir, name, styles, &tables)
}

pub(crate) fn xls_sheet(grid: &Grid, window: Option<&[u8]>) -> Vec<u8> {
    let columns = grid.iter().map(Vec::len).max().unwrap_or(1) as u16;
    let dimensions = [
        0u32.to_le_bytes().to_vec(),
        (grid.len() as u32).to_le_bytes().to_vec(),
        0u16.to_le_bytes().to_vec(),
        columns.to_le_bytes().to_vec(),
        vec![0, 0],
    ]
    .concat();
    let mut records = xls_record(0x0200, &dimensions);
    if let Some(body) = window {
        records.extend(xls_record(0x023E, body));
    }
    for (row, cells) in grid.iter().enumerate() {
        for (column, text) in cells.iter().enumerate() {
            let mut body = (row as u16).to_le_bytes().to_vec();
            body.extend((column as u16).to_le_bytes());
            body.extend([0, 0]);
            body.extend((text.len() as u16).to_le_bytes());
            body.push(0);
            body.extend(text.as_bytes());
            records.extend(xls_record(0x0204, &body));
        }
    }
    records
}

pub(crate) fn xls_window(flags: u16) -> Vec<u8> {
    let mut body = flags.to_le_bytes().to_vec();
    body.resize(18, 0);
    body
}

fn xls_mark(mark: Mark) -> Option<Vec<u8>> {
    match mark {
        Mark::Absent => None,
        Mark::Off => Some(xls_window(0x06B6)),
        Mark::On => Some(xls_window(0x06F6)),
    }
}

pub(crate) fn xls(dir: &Path, name: &str, sheets: &[(&str, Mark, &Grid)]) -> PathBuf {
    let sheets: Vec<(&str, Vec<u8>)> = sheets
        .iter()
        .map(|(name, mark, grid)| (*name, xls_sheet(grid, xls_mark(*mark).as_deref())))
        .collect();
    write_xls_sheets(dir, name, &sheets)
}

pub(crate) fn xlsb_sheet(grid: &Grid, view: Option<&[u8]>, after_data: bool) -> Vec<u8> {
    let columns = grid.iter().map(Vec::len).max().unwrap_or(1) as u32;
    let mut bytes = record(0x81, &[]);
    let dimensions = [0, grid.len() as u32 - 1, 0, columns - 1]
        .map(u32::to_le_bytes)
        .concat();
    bytes.extend(record(0x94, &dimensions));
    let views = view
        .map(|view| {
            [
                record(0x85, &[]),
                record(0x89, view),
                record(0x8A, &[]),
                record(0x86, &[]),
            ]
            .concat()
        })
        .unwrap_or_default();
    if !after_data {
        bytes.extend(&views);
    }
    bytes.extend(record(0x91, &[]));
    if after_data {
        bytes.extend(&views);
    }
    for (row, cells) in grid.iter().enumerate() {
        bytes.extend(record(0, &(row as u32).to_le_bytes()));
        for (column, text) in cells.iter().enumerate() {
            let mut body = [(column as u32).to_le_bytes(), [0; 4]].concat();
            body.extend(wide(text));
            bytes.extend(record(6, &body));
        }
    }
    bytes.extend(record(0x92, &[]));
    bytes
}

pub(crate) fn xlsb_flags(flags: u16) -> Vec<u8> {
    let mut body = flags.to_le_bytes().to_vec();
    body.resize(30, 0);
    body
}

fn xlsb_view(mark: Mark) -> Option<Vec<u8>> {
    match mark {
        Mark::Absent => None,
        Mark::Off => Some(xlsb_flags(0x0DDC)),
        Mark::On => Some(xlsb_flags(0x0DFC)),
    }
}

pub(crate) fn xlsb_from(dir: &Path, name: &str, sheets: &[(&str, Vec<u8>)]) -> PathBuf {
    let mut workbook = record(0x99, &[0; 4]);
    for (index, (name, _)) in sheets.iter().enumerate() {
        let bundle = [0u32.to_le_bytes(), (index as u32 + 1).to_le_bytes()]
            .concat()
            .into_iter()
            .chain(wide(&format!("rId{}", index + 1)))
            .chain(wide(name))
            .collect::<Vec<u8>>();
        workbook.extend(record(0x9C, &bundle));
    }
    workbook.extend(record(0x90, &[]));
    workbook.extend(record(0x9D, &[0; 4]));
    let styles = [record(0x269, &1u32.to_le_bytes()), record(0x2F, &[0; 12])].concat();
    let related: String = (1..=sheets.len())
        .map(|id| {
            format!(
                r#"<Relationship Id="rId{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{id}.bin"/>"#
            )
        })
        .collect();
    let mut entries = vec![
        (
            "xl/_rels/workbook.bin.rels".to_string(),
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{related}</Relationships>"#
            )
            .into_bytes(),
        ),
        ("xl/workbook.bin".to_string(), workbook),
        ("xl/styles.bin".to_string(), styles),
    ];
    for (index, (_, bytes)) in sheets.iter().enumerate() {
        entries.push((
            format!("xl/worksheets/sheet{}.bin", index + 1),
            bytes.clone(),
        ));
    }
    parts(&dir.join(name), entries)
}

pub(crate) fn xlsb(dir: &Path, name: &str, sheets: &[(&str, Mark, &Grid)]) -> PathBuf {
    let sheets: Vec<(&str, Vec<u8>)> = sheets
        .iter()
        .map(|(name, mark, grid)| (*name, xlsb_sheet(grid, xlsb_view(*mark).as_deref(), false)))
        .collect();
    xlsb_from(dir, name, &sheets)
}

pub(crate) type Builder = fn(&Path, &str, &[(&str, Mark, &Grid)]) -> PathBuf;

pub(crate) fn builders() -> [(&'static str, Builder); 4] {
    [("xlsx", xlsx), ("ods", ods), ("xls", xls), ("xlsb", xlsb)]
}
