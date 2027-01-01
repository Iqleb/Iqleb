use super::archives::{zip, Entry};

const ODS_MIMETYPE: &str = "application/vnd.oasis.opendocument.spreadsheet";
const ODS_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;
const ODS_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="S">"#;
const ODS_TAIL: &str =
    "</table:table></office:spreadsheet></office:body></office:document-content>";

fn ods_with(content: Entry) -> Vec<u8> {
    zip(&[
        Entry::stored("mimetype", ODS_MIMETYPE.into()),
        Entry::stored("META-INF/manifest.xml", ODS_MANIFEST.into()),
        content,
    ])
}

fn ods_content(rows: &str) -> Vec<u8> {
    format!("{ODS_HEAD}{rows}{ODS_TAIL}").into_bytes()
}

pub(super) fn ods(rows: &str) -> Vec<u8> {
    ods_with(Entry::stored("content.xml", ods_content(rows)))
}

pub(super) fn ods_repeated_cells(rows: u64, columns: u64) -> Vec<u8> {
    ods(&format!(
        r#"<table:table-row table:number-rows-repeated="{rows}"><table:table-cell office:value-type="float" office:value="1" table:number-columns-repeated="{columns}"/></table:table-row>"#
    ))
}

pub(super) fn ods_repeated_text(rows: u64, bytes: usize) -> Vec<u8> {
    ods(&format!(
        r#"<table:table-row table:number-rows-repeated="{rows}"><table:table-cell office:value-type="string"><text:p>{}</text:p></table:table-cell></table:table-row>"#,
        "a".repeat(bytes)
    ))
}

pub(super) fn ods_content_past(bytes: usize) -> Vec<u8> {
    let mut data = ODS_HEAD.as_bytes().to_vec();
    data.resize(bytes - ODS_TAIL.len(), b' ');
    data.extend_from_slice(ODS_TAIL.as_bytes());
    ods_with(Entry::stored("content.xml", data))
}

fn xlsb_record(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if kind < 0x80 {
        out.push(kind as u8);
    } else {
        out.push((kind & 0x7f) as u8 | 0x80);
        out.push((kind >> 7) as u8);
    }
    let mut length = body.len();
    loop {
        let byte = (length & 0x7f) as u8;
        length >>= 7;
        if length == 0 {
            out.push(byte);
            break;
        }
        out.push(byte | 0x80);
    }
    out.extend_from_slice(body);
    out
}

fn xlsb_wide(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = (units.len() as u32).to_le_bytes().to_vec();
    out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
    out
}

const XLSB_SHEET_RELS: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/></Relationships>"#;

pub(super) fn xlsb(cells: &[Vec<u8>]) -> Vec<u8> {
    let mut sheet = xlsb_record(0x81, &[]);
    let dimension: Vec<u8> = [0u32, 10, 0, 9]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    sheet.extend(xlsb_record(0x94, &dimension));
    sheet.extend(xlsb_record(0x91, &[]));
    sheet.extend(cells.concat());
    sheet.extend(xlsb_record(0x92, &[]));
    let mut bundle = 0u32.to_le_bytes().to_vec();
    bundle.extend(1u32.to_le_bytes());
    bundle.extend(xlsb_wide("rId1"));
    bundle.extend(xlsb_wide("Sheet1"));
    let mut workbook = xlsb_record(0x99, &[0, 0, 0, 0]);
    workbook.extend(xlsb_record(0x9c, &bundle));
    workbook.extend(xlsb_record(0x90, &[]));
    workbook.extend(xlsb_record(0x9d, &[0; 4]));
    zip(&[
        Entry::stored("xl/_rels/workbook.bin.rels", XLSB_SHEET_RELS.into()),
        Entry::stored("xl/workbook.bin", workbook),
        Entry::stored("xl/worksheets/sheet1.bin", sheet),
    ])
}

pub(super) fn xlsb_row(index: u32) -> Vec<u8> {
    xlsb_record(0x00, &index.to_le_bytes())
}

pub(super) fn xlsb_number(column: u32, value: f64) -> Vec<u8> {
    let mut body = column.to_le_bytes().to_vec();
    body.extend(0u32.to_le_bytes());
    body.extend(value.to_le_bytes());
    xlsb_record(0x05, &body)
}

pub(super) fn xlsb_text_cell(column: u32, bytes: usize) -> Vec<u8> {
    let mut body = column.to_le_bytes().to_vec();
    body.extend(0u32.to_le_bytes());
    body.extend(xlsb_wide(&"a".repeat(bytes / 2)));
    xlsb_record(0x06, &body)
}

fn biff(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut out = kind.to_le_bytes().to_vec();
    out.extend((body.len() as u16).to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn biff_bof(kind: u16) -> Vec<u8> {
    let mut body = vec![0x00, 0x06];
    body.extend(kind.to_le_bytes());
    body.extend([0xd3, 0x20, 0xcc, 0x07, 0, 0, 0, 0, 6, 0, 0, 0]);
    biff(0x0809, &body)
}

fn biff_workbook(
    globals_tail: &[u8],
    first_row: u32,
    last_row: u32,
    last_column: u16,
    cells: &[u8],
) -> Vec<u8> {
    let mut sheet = biff_bof(0x0010);
    let mut dimensions = first_row.to_le_bytes().to_vec();
    dimensions.extend((last_row + 1).to_le_bytes());
    dimensions.extend(0u16.to_le_bytes());
    dimensions.extend((last_column + 1).to_le_bytes());
    dimensions.extend(0u16.to_le_bytes());
    sheet.extend(biff(0x0200, &dimensions));
    sheet.extend_from_slice(cells);
    sheet.extend(biff(0x000a, &[]));
    let mut globals = biff_bof(0x0005);
    let sheet_at = globals.len() + 4 + 6 + 2 + 1 + globals_tail.len() + 4;
    let mut bound = (sheet_at as u32).to_le_bytes().to_vec();
    bound.extend([0, 0, 1, 0, b'S']);
    globals.extend(biff(0x0085, &bound));
    globals.extend_from_slice(globals_tail);
    globals.extend(biff(0x000a, &[]));
    globals.extend(sheet);
    globals.resize(globals.len().max(4096), 0);
    globals
}

fn compound(stream: &[u8]) -> Vec<u8> {
    let sectors = stream.len().div_ceil(512);
    let end = 0xffff_fffeu32;
    let mut header = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    header.extend([0; 16]);
    header.extend([
        0x3e, 0, 3, 0, 0xfe, 0xff, 9, 0, 6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    for value in [1u32, 1, 0, 4096, end, 0, end, 0, 0] {
        header.extend(value.to_le_bytes());
    }
    header.resize(512, 0xff);
    let mut fat = vec![0xffu8; 512];
    let mut put = |index: usize, value: u32| {
        fat[index * 4..index * 4 + 4].copy_from_slice(&value.to_le_bytes())
    };
    put(0, 0xffff_fffd);
    put(1, end);
    for index in 0..sectors {
        put(
            2 + index,
            if index + 1 == sectors {
                end
            } else {
                3 + index as u32
            },
        );
    }
    let entry = |name: &str, kind: u8, links: [u32; 3], start: u32, size: u32| {
        let mut out = vec![0u8; 128];
        for (index, unit) in name.encode_utf16().enumerate() {
            out[index * 2..index * 2 + 2].copy_from_slice(&unit.to_le_bytes());
        }
        out[64..66].copy_from_slice(&((name.len() as u16 + 1) * 2).to_le_bytes());
        out[66] = kind;
        out[67] = 1;
        for (index, link) in links.iter().enumerate() {
            out[68 + index * 4..72 + index * 4].copy_from_slice(&link.to_le_bytes());
        }
        out[116..120].copy_from_slice(&start.to_le_bytes());
        out[120..124].copy_from_slice(&size.to_le_bytes());
        out
    };
    let mut directory = entry("Root Entry", 5, [u32::MAX, u32::MAX, 1], end, 0);
    directory.extend(entry("Workbook", 2, [u32::MAX; 3], 2, stream.len() as u32));
    directory.resize(512, 0);
    let mut out = header;
    out.extend(fat);
    out.extend(directory);
    out.extend_from_slice(stream);
    out.resize(512 * (3 + sectors), 0);
    out
}

pub(super) fn xls(
    first_row: u32,
    last_row: u32,
    last_column: u16,
    cells: &[(u16, u16)],
) -> Vec<u8> {
    let numbers: Vec<u8> = cells
        .iter()
        .flat_map(|(row, column)| biff_cell(0x0203, *row, *column, &1f64.to_le_bytes()))
        .collect();
    compound(&biff_workbook(
        &[],
        first_row,
        last_row,
        last_column,
        &numbers,
    ))
}

fn biff_cell(kind: u16, row: u16, column: u16, value: &[u8]) -> Vec<u8> {
    let mut body = row.to_le_bytes().to_vec();
    body.extend(column.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body.extend_from_slice(value);
    biff(kind, &body)
}

pub(super) fn xls_shared_text(characters: u16, references: u16) -> Vec<u8> {
    let mut table = u32::from(references).to_le_bytes().to_vec();
    table.extend(1u32.to_le_bytes());
    table.extend(characters.to_le_bytes());
    table.push(0);
    let piece = 8_000;
    let first = usize::from(characters).min(piece);
    table.resize(table.len() + first, b'a');
    let mut globals = biff(0x00fc, &table);
    let mut left = usize::from(characters) - first;
    while left > 0 {
        let taken = left.min(piece);
        let mut body = vec![b'a'; taken + 1];
        body[0] = 0;
        globals.extend(biff(0x003c, &body));
        left -= taken;
    }
    let cells: Vec<u8> = (0..references)
        .flat_map(|row| biff_cell(0x00fd, row, 0, &0u32.to_le_bytes()))
        .collect();
    compound(&biff_workbook(
        &globals,
        0,
        u32::from(references) - 1,
        0,
        &cells,
    ))
}
