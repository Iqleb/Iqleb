use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub fn record(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut bytes = if kind < 0x80 {
        vec![kind as u8]
    } else {
        vec![(kind & 0x7F) as u8 | 0x80, (kind >> 7) as u8]
    };
    let mut length = body.len();
    loop {
        let low = (length & 0x7F) as u8;
        length >>= 7;
        if length == 0 {
            bytes.push(low);
            break;
        }
        bytes.push(low | 0x80);
    }
    bytes.extend(body);
    bytes
}

pub fn wide(text: &str) -> Vec<u8> {
    let mut bytes = (text.encode_utf16().count() as u32).to_le_bytes().to_vec();
    bytes.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    bytes
}

fn sheet(rows: u32, columns: u32, cell: impl Fn(u32, u32) -> (u16, Vec<u8>)) -> Vec<u8> {
    let mut bytes = record(0x81, &[]);
    let dimensions = [0, rows - 1, 0, columns - 1].map(u32::to_le_bytes).concat();
    bytes.extend(record(0x94, &dimensions));
    bytes.extend(record(0x91, &[]));
    for row in 0..rows {
        bytes.extend(record(0, &row.to_le_bytes()));
        for column in 0..columns {
            let mut body = [column.to_le_bytes(), [0; 4]].concat();
            if row == 0 {
                body.extend(wide(&format!("h{column}")));
                bytes.extend(record(6, &body));
            } else {
                let (kind, value) = cell(row, column);
                body.extend(value);
                bytes.extend(record(kind, &body));
            }
        }
    }
    bytes.extend(record(0x92, &[]));
    bytes
}

fn shared_table(characters: usize) -> Vec<u8> {
    let mut item = vec![0u8];
    item.extend(wide(&"b".repeat(characters)));
    let mut table = record(0x9F, &[1, 0, 0, 0, 1, 0, 0, 0]);
    table.extend(record(0x13, &item));
    table
}

pub fn write_xlsb_text(
    dir: &Path,
    name: &str,
    rows: u32,
    columns: u32,
    characters: usize,
    shared: bool,
) -> PathBuf {
    let table = shared.then(|| shared_table(characters));
    let inline = wide(&"b".repeat(characters));
    let cells = sheet(rows, columns, |_, _| match shared {
        true => (7, vec![0; 4]),
        false => (6, inline.clone()),
    });
    write_book(dir, name, cells, table)
}

pub fn write_xlsb_numbers(dir: &Path, name: &str, rows: u32, columns: u32) -> PathBuf {
    let cells = sheet(rows, columns, |row, column| {
        let value = f64::from(row * columns + column) + 0.37;
        (5, value.to_le_bytes().to_vec())
    });
    write_book(dir, name, cells, None)
}

fn write_book(dir: &Path, name: &str, sheet: Vec<u8>, table: Option<Vec<u8>>) -> PathBuf {
    let bundle = [0u32.to_le_bytes(), 1u32.to_le_bytes()]
        .concat()
        .into_iter()
        .chain(wide("rId1"))
        .chain(wide("Sheet1"))
        .collect::<Vec<u8>>();
    let workbook = [
        record(0x99, &[0; 4]),
        record(0x9C, &bundle),
        record(0x90, &[]),
        record(0x9D, &[0; 4]),
    ]
    .concat();
    let styles = [record(0x269, &1u32.to_le_bytes()), record(0x2F, &[0; 12])].concat();
    let relationships = br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/></Relationships>"#;
    let path = dir.join(name);
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for (part, bytes) in [
        ("xl/_rels/workbook.bin.rels", relationships.to_vec()),
        ("xl/workbook.bin", workbook),
        ("xl/styles.bin", styles),
        ("xl/worksheets/sheet1.bin", sheet),
    ]
    .into_iter()
    .chain(table.map(|table| ("xl/sharedStrings.bin", table)))
    {
        zip.start_file(part, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap();
    path
}
