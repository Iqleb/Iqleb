use std::path::{Path, PathBuf};

use rust_xlsxwriter::Workbook;

use crate::cancel::ConversionCancellation;
use crate::read::{BatchSource, DISCOVERY_TICK};
use crate::{InputFormat, IqlebError};

fn workbook_with_rows(dir: &Path, rows: u32) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.write_string(0, 0, "id").unwrap();
    for row in 1..=rows {
        sheet.write_number(row, 0, f64::from(row)).unwrap();
    }
    workbook.save(&path).unwrap();
    path
}

fn cancelled() -> ConversionCancellation {
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    cancellation
}

fn assert_stopped_in_planning(error: IqlebError) {
    assert_eq!(error.kind(), "cancelled");
    assert!(
        error.fields().contains(&("stage", "planning".to_string())),
        "{error}"
    );
}

fn read(
    path: &Path,
    format: InputFormat,
    cancellation: &ConversionCancellation,
) -> Result<BatchSource, IqlebError> {
    crate::read::open(
        path,
        format,
        None,
        &Default::default(),
        &[],
        crate::read::SchemaScope::Sample,
        cancellation,
    )
}

fn assert_token_honoured(path: &Path, format: InputFormat) {
    read(path, format, &ConversionCancellation::new())
        .map(drop)
        .unwrap();
    let stopped = read(path, format, &cancelled()).err().expect("cancelled");
    assert_stopped_in_planning(stopped);
}

#[test]
fn the_streaming_scan_stops_at_its_first_tick_once_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_with_rows(dir.path(), 3 * DISCOVERY_TICK as u32);
    let Some(Err(error)) = super::open(&path, None, &cancelled()) else {
        panic!("a cancelled scan must not return a source");
    };
    assert_stopped_in_planning(error);
}

#[test]
fn the_calamine_scan_stops_at_its_first_tick_once_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_with_rows(dir.path(), 3 * DISCOVERY_TICK as u32);
    let error = super::super::open(&path, None, &cancelled())
        .err()
        .expect("a cancelled scan must not return a source");
    assert_stopped_in_planning(error);
}

#[test]
fn a_sheet_shorter_than_one_tick_finishes_its_scan() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_with_rows(dir.path(), DISCOVERY_TICK as u32 - 2);
    assert!(super::open(&path, None, &cancelled()).unwrap().is_ok());
    assert!(super::super::open(&path, None, &cancelled()).is_ok());
}

#[test]
fn an_uncancelled_scan_of_a_long_sheet_returns_every_row() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 3 * DISCOVERY_TICK as u32;
    let path = workbook_with_rows(dir.path(), rows);
    let source = super::open(&path, None, &ConversionCancellation::new())
        .unwrap()
        .unwrap();
    assert_eq!(source.total_rows, Some(u64::from(rows)));
}

#[test]
fn the_reader_entry_point_hands_its_token_to_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_with_rows(dir.path(), 3 * DISCOVERY_TICK as u32);
    let error = read(&path, InputFormat::Xlsx, &cancelled())
        .err()
        .expect("a cancelled scan must not return a source");
    assert_stopped_in_planning(error);
}

fn ods_with_rows(dir: &Path, rows: usize) -> PathBuf {
    use std::io::Write;
    let path = dir.join("book.ods");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let mut body = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row><table:table-cell office:value-type="string"><text:p>id</text:p></table:table-cell></table:table-row>"#,
    );
    for row in 1..=rows {
        body.push_str(&format!(
            r#"<table:table-row><table:table-cell office:value-type="float" office:value="{row}"><text:p>{row}</text:p></table:table-cell></table:table-row>"#
        ));
    }
    body.push_str("</table:table></office:spreadsheet></office:body></office:document-content>");
    zip.start_file("mimetype", options).unwrap();
    zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")
        .unwrap();
    zip.start_file("META-INF/manifest.xml", options).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#,
    )
    .unwrap();
    zip.start_file("content.xml", options).unwrap();
    zip.write_all(body.as_bytes()).unwrap();
    zip.finish().unwrap();
    path
}

#[test]
fn a_calamine_workbook_opened_through_the_reader_entry_point_honours_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let path = ods_with_rows(dir.path(), 3 * DISCOVERY_TICK);
    assert_token_honoured(&path, InputFormat::Ods);
}

fn utf16_xlsx_with_rows(dir: &Path, rows: usize) -> PathBuf {
    use std::io::Write;
    let path = dir.join("wide-chars.xlsx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rels = "http://schemas.openxmlformats.org/package/2006/relationships";
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut sheet = format!(
        r#"<worksheet xmlns="{main}"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>"#
    );
    for row in 2..=rows + 1 {
        sheet.push_str(&format!(
            r#"<row r="{row}"><c r="A{row}"><v>{row}</v></c></row>"#
        ));
    }
    sheet.push_str("</sheetData></worksheet>");
    let parts = [
        (
            "xl/workbook.xml",
            format!(
                r#"<workbook xmlns="{main}" xmlns:r="{office}"><sheets><sheet name="S" sheetId="1" r:id="rId1"/></sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels",
            format!(
                r#"<Relationships xmlns="{rels}"><Relationship Id="rId1" Type="{office}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#
            ),
        ),
        ("xl/worksheets/sheet1.xml", sheet),
    ];
    for (name, text) in parts {
        let bytes: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        zip.start_file(name, options).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap();
    path
}

#[test]
fn a_utf16_workbook_staged_as_utf8_honours_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let path = utf16_xlsx_with_rows(dir.path(), 3 * DISCOVERY_TICK);
    assert_token_honoured(&path, InputFormat::Xlsx);
}

fn with_a_duplicated_sheet_relationship(source: &Path, target: &Path) {
    use std::io::{Read, Write};
    let mut archive = zip::ZipArchive::new(std::fs::File::open(source).unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(target).unwrap());
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).unwrap();
        if entry.name().unwrap() != "xl/_rels/workbook.xml.rels" {
            zip.raw_copy_file(entry).unwrap();
        }
    }
    let mut rels = String::new();
    archive
        .by_name("xl/_rels/workbook.xml.rels")
        .unwrap()
        .read_to_string(&mut rels)
        .unwrap();
    let duplicate = r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
    zip.start_file(
        "xl/_rels/workbook.xml.rels",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(rels.replace("</Relationships>", duplicate).as_bytes())
        .unwrap();
    zip.finish().unwrap();
}

#[test]
fn the_calamine_fallback_of_the_streaming_reader_honours_the_token() {
    let dir = tempfile::tempdir().unwrap();
    let complete = workbook_with_rows(dir.path(), 3 * DISCOVERY_TICK as u32);
    let path = dir.path().join("duplicate-relationship.xlsx");
    with_a_duplicated_sheet_relationship(&complete, &path);
    assert!(super::open(&path, None, &ConversionCancellation::new()).is_none());
    assert_token_honoured(&path, InputFormat::Xlsx);
}
