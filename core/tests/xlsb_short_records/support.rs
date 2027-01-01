use crate::common;
use crate::common::csv_text::csv_text;
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

pub(super) const ROW_HEADER: u16 = 0x00;
pub(super) const CELL_RK: u16 = 0x02;
pub(super) const CELL_REAL: u16 = 0x05;
pub(super) const CELL_ST: u16 = 0x06;
pub(super) const SHORT_RK: u16 = 0x0D;
pub(super) const SHORT_REAL: u16 = 0x10;
pub(super) const SHORT_ST: u16 = 0x11;

pub(super) const DATE_STYLE: u32 = 1;
pub(super) const DURATION_STYLE: u32 = 2;

pub(crate) fn record(typ: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if typ < 0x80 {
        out.push(typ as u8);
    } else {
        out.push((typ & 0x7F) as u8 | 0x80);
        out.push((typ >> 7) as u8);
    }
    let mut len = body.len();
    loop {
        let byte = (len & 0x7F) as u8;
        len >>= 7;
        if len == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(body);
    out
}

pub(crate) fn wide(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = (units.len() as u32).to_le_bytes().to_vec();
    out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    out
}

pub(crate) fn full(column: u32, style: u32, value: &[u8]) -> Vec<u8> {
    [&column.to_le_bytes()[..], &style.to_le_bytes(), value].concat()
}

pub(crate) fn short(style: u32, value: &[u8]) -> Vec<u8> {
    [&style.to_le_bytes()[..], value].concat()
}

pub(crate) fn row(index: u32) -> Vec<u8> {
    record(ROW_HEADER, &index.to_le_bytes())
}

pub(super) fn rk_integer(value: u32) -> [u8; 4] {
    ((value << 2) | 2).to_le_bytes()
}

pub(crate) fn workbook_part(sheet_name: &str) -> Vec<u8> {
    let mut bundle = 0u32.to_le_bytes().to_vec();
    bundle.extend(1u32.to_le_bytes());
    bundle.extend(wide("rId1"));
    bundle.extend(wide(sheet_name));
    let mut workbook = record(0x99, &[0, 0, 0, 0]);
    workbook.extend(record(0x9C, &bundle));
    workbook.extend(record(0x90, &[]));
    workbook.extend(record(0x9D, &[0; 4]));
    workbook
}

pub(crate) fn workbook_parts(sheet_data: &[Vec<u8>]) -> Vec<(&'static str, Vec<u8>)> {
    let mut sheet = record(0x81, &[]);
    let mut dimension = Vec::new();
    for value in [0u32, 10, 0, 9] {
        dimension.extend(value.to_le_bytes());
    }
    sheet.extend(record(0x94, &dimension));
    sheet.extend(record(0x91, &[]));
    sheet.extend(sheet_data.concat());
    sheet.extend(record(0x92, &[]));

    let mut styles = record(0x269, &3u32.to_le_bytes());
    for format in [0u16, 14, 46] {
        let mut xf = 0u16.to_le_bytes().to_vec();
        xf.extend(format.to_le_bytes());
        xf.extend([0u8; 8]);
        styles.extend(record(0x2F, &xf));
    }

    let mut strings = record(0x9F, &[2, 0, 0, 0, 2, 0, 0, 0]);
    for text in ["alpha", "beta"] {
        let mut item = vec![0u8];
        item.extend(wide(text));
        strings.extend(record(0x13, &item));
    }

    vec![
        (
            "xl/_rels/workbook.bin.rels",
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/></Relationships>"#.to_vec(),
        ),
        ("xl/workbook.bin", workbook_part("Sheet1")),
        ("xl/styles.bin", styles),
        ("xl/sharedStrings.bin", strings),
        ("xl/worksheets/sheet1.bin", sheet),
    ]
}

pub(crate) fn write_sheet(dir: &Path, name: &str, sheet: Vec<u8>) -> PathBuf {
    let mut parts = workbook_parts(&[]);
    parts.retain(|(entry, _)| *entry != "xl/worksheets/sheet1.bin");
    parts.push(("xl/worksheets/sheet1.bin", sheet));
    write_parts(dir, name, parts)
}

pub(super) fn write_xlsb(dir: &Path, name: &str, sheet_data: &[Vec<u8>]) -> PathBuf {
    write_parts(dir, name, workbook_parts(sheet_data))
}

pub(crate) fn write_parts(dir: &Path, name: &str, parts: Vec<(&'static str, Vec<u8>)>) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (entry, body) in parts {
        zip.start_file(entry, options).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip.finish().unwrap();
    path
}

pub(crate) fn to_csv(input: &Path) -> String {
    let output = common::convert_to(input, OutputFormat::Csv);
    std::fs::read_to_string(output).unwrap()
}

pub(super) fn header_row() -> Vec<Vec<u8>> {
    let mut cells = vec![row(0), record(CELL_ST, &full(0, 0, &wide("id")))];
    for name in ["name", "flag", "when", "amount", "rk", "err", "sst"] {
        cells.push(record(SHORT_ST, &short(0, &wide(name))));
    }
    cells
}

pub(super) fn conversion_error(input: &Path) -> String {
    csv_text(input).unwrap_err().to_string()
}
