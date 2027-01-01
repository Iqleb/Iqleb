use std::io::Write;
use std::path::{Path, PathBuf};

use crate::common::ods_book::deflated;
use crate::excel_support::{
    hand_built_sheet as sheet, write_hand_built_workbook as write_workbook,
};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

const WORKBOOK_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Sales" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;

const WORKBOOK_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
</Relationships>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;

fn add(zip: &mut zip::ZipWriter<std::fs::File>, entry: &str, body: &str, opts: SimpleFileOptions) {
    zip.start_file(entry, opts).unwrap();
    zip.write_all(body.as_bytes()).unwrap();
}

fn write_workbook_with_metadata(
    dir: &Path,
    name: &str,
    workbook_xml: &[u8],
    sheet_xml: &str,
) -> PathBuf {
    let path = dir.join(format!("{name}.xlsx"));
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    add(&mut zip, "_rels/.rels", ROOT_RELS, opts);
    zip.start_file("xl/workbook.xml", opts).unwrap();
    zip.write_all(workbook_xml).unwrap();
    add(&mut zip, "xl/_rels/workbook.xml.rels", WORKBOOK_RELS, opts);
    add(&mut zip, "xl/worksheets/sheet1.xml", sheet_xml, opts);

    zip.finish().unwrap();
    path
}

#[test]
fn malformed_workbook_metadata_fails_without_partial_sheet_names() {
    let dir = tempfile::tempdir().unwrap();
    let sheet_xml = sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>"#,
    );
    for (name, xml) in [
        ("truncated", b"<workbook><sheets><sheet name='Good' r:id='rId1'/></sheets>".as_slice()),
        ("unknown_ref", b"<workbook><sheets><sheet name='Good' r:id='rId1'/><sheet name='Bad&unknown;' r:id='rId2'/></sheets></workbook>".as_slice()),
        ("bad_utf8", b"<workbook><sheets><sheet name='Good' r:id='rId1'/><sheet name='Bad\xff' r:id='rId2'/></sheets></workbook>".as_slice()),
    ] {
        let path = write_workbook_with_metadata(dir.path(), name, xml, &sheet_xml);
        let error = iqleb_core::sheet_names(&path).unwrap_err();
        let kind = if name == "bad_utf8" {
            "invalid-data"
        } else {
            "read-failed"
        };
        assert_eq!(error.kind(), kind, "{name}");
        assert!(name == "bad_utf8" || error.to_string().contains("xl/workbook.xml"));
        assert!(inspect(&path, None).is_err());
    }
}

#[test]
fn a_declared_dimension_no_longer_gates_an_xlsx_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let xml = sheet(
        r#"<dimension ref="A1:XFD1048576"/>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>"#,
    );
    let book = write_workbook(dir.path(), "huge", &xml);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.sheet_names, vec!["Sales"]);
    assert_eq!(info.columns.len(), 1);
    assert_eq!(info.columns[0].name, "id");
    assert_eq!(info.row_count, Some(0));

    let output = dir.path().join("huge.parquet");
    let report = convert(&book, &output, &ConvertOptions::default(), |_| {}).unwrap();
    assert_eq!(report.rows, 0);
    assert!(output.exists());
}

fn write_relocated_workbook(dir: &Path, name: &str, sheet_xml: &str) -> PathBuf {
    let path = dir.join(format!("{name}.xlsx"));
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    add(
        &mut zip,
        "_rels/.rels",
        &ROOT_RELS.replace("xl/workbook.xml", "wb/workbook.xml"),
        opts,
    );
    add(&mut zip, "wb/workbook.xml", WORKBOOK_XML, opts);
    add(&mut zip, "wb/_rels/workbook.xml.rels", WORKBOOK_RELS, opts);
    add(&mut zip, "wb/worksheets/sheet1.xml", sheet_xml, opts);

    zip.finish().unwrap();
    path
}

#[test]
fn a_relocated_workbook_part_with_a_far_cell_is_refused_not_allocated() {
    let dir = tempfile::tempdir().unwrap();
    let xml = sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>1</v></c></row>
           <row r="400000"><c r="XFD400000"><v>7</v></c></row>"#,
    );
    let book = write_relocated_workbook(dir.path(), "relocated_wide", &xml);

    let err = inspect(&book, None).unwrap_err();
    assert_eq!(err.kind(), "needs-memory", "got: {err}");

    let output = dir.path().join("relocated_wide.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let convert_err = convert(&book, &output, &options, |_| {}).unwrap_err();
    assert_eq!(convert_err.kind(), "needs-memory");
    assert!(!output.exists());
}

#[test]
fn an_ordinary_workbook_with_a_relocated_part_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let xml = sheet(
        "",
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>1</v></c></row>"#,
    );
    let book = write_relocated_workbook(dir.path(), "relocated_small", &xml);

    let info = inspect(&book, None).unwrap();
    assert_eq!(info.sheet_names, vec!["Sales"]);
    assert_eq!(info.row_count, Some(1));

    let output = dir.path().join("relocated_small.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&book, &output, &options, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(&output).unwrap().trim(), "id\n1");
}

#[test]
fn garbage_dimension_passes_through() {
    let dir = tempfile::tempdir().unwrap();
    let xml = sheet(
        r#"<dimension ref="not-a-range"/>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>id</t></is></c></row>
           <row r="2"><c r="A2"><v>7</v></c></row>"#,
    );
    let book = write_workbook(dir.path(), "junkdim", &xml);

    let output = dir.path().join("junkdim.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    if let Err(err) = convert(&book, &output, &options, |_| {}) {
        assert_ne!(
            err.kind(),
            "needs-memory",
            "guard must pass an unparseable dimension through, not reject it: {err}"
        );
    }
}

fn write_ods(dir: &Path, file: &str, name: &str, rows: &str) -> PathBuf {
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">
<office:body><office:spreadsheet><table:table table:name="{name}">{rows}</table:table></office:spreadsheet></office:body></office:document-content>"#
    );
    deflated(dir, &format!("{file}.ods"), content)
}

fn write_ods_dimension_variant(
    dir: &Path,
    file: &str,
    table_open: &str,
    quote: &str,
    padding: usize,
) -> PathBuf {
    let path = dir.join(format!("{file}.ods"));
    let file_handle = std::fs::File::create(&path).unwrap();
    let mut zip = zip::ZipWriter::new(file_handle);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    add(
        &mut zip,
        "mimetype",
        "application/vnd.oasis.opendocument.spreadsheet",
        stored,
    );
    zip.start_file("content.xml", deflated).unwrap();
    zip.write_all(
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\"><office:body><office:spreadsheet>",
    )
    .unwrap();
    let block = [b' '; 8192];
    let mut remaining = padding;
    while remaining > 0 {
        let count = remaining.min(block.len());
        zip.write_all(&block[..count]).unwrap();
        remaining -= count;
    }
    let table = format!(
        "{table_open}table:name={quote}sheet{quote}><table:table-row table:number-rows-repeated={quote}1048576{quote}><table:table-cell office:value-type={quote}float{quote} table:number-columns-repeated={quote}16384{quote}/></table:table-row></table:table>"
    );
    zip.write_all(table.as_bytes()).unwrap();
    zip.write_all(b"</office:spreadsheet></office:body></office:document-content>")
        .unwrap();
    zip.finish().unwrap();
    path
}

const ODS_HEADER: &str = r#"<table:table-row><table:table-cell office:value-type="string"><text:p>id</text:p></table:table-cell></table:table-row>"#;
const ODS_DATA: &str = r#"<table:table-row><table:table-cell office:value-type="float" office:value="1"><text:p>1</text:p></table:table-cell></table:table-row>"#;
const ODS_WIDE_DATA: &str = r#"<table:table-row><table:table-cell office:value-type="float" office:value="1" table:number-columns-repeated="128"><text:p>1</text:p></table:table-cell></table:table-row>"#;

#[test]
fn oversized_ods_repeat_run_is_rejected_before_loading() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        r#"{ODS_HEADER}{ODS_DATA}<table:table-row table:number-rows-repeated="18446744073709551615"><table:table-cell/></table:table-row>{ODS_WIDE_DATA}"#
    );
    let book = write_ods(dir.path(), "bomb", "s", &rows);

    let size = std::fs::metadata(&book).unwrap().len();
    assert!(size < 4096, "the bomb is only {size} bytes");

    let err = inspect(&book, None).unwrap_err();
    assert_eq!(err.kind(), "needs-memory", "got: {err}");
    assert!(
        err.to_string().contains("above the") && err.to_string().contains("safety limit"),
        "message should name the adaptive limit: {err}"
    );

    let output = dir.path().join("bomb.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let convert_err = convert(&book, &output, &options, |_| {}).unwrap_err();
    assert_eq!(convert_err.kind(), "needs-memory");
    assert!(!output.exists(), "no partial output should be written");
}

#[test]
fn ods_dimension_preflight_rejects_xml_variants_before_all_public_read_paths() {
    let dir = tempfile::tempdir().unwrap();
    let variants = [
        ("double_quotes", "<table:table ", "\"", 0),
        ("single_quotes", "<table:table ", "'", 0),
        ("newline", "<table:table\n ", "\"", 0),
        ("padded", "<table:table ", "\"", 64 * 1024 * 1024 + 1),
    ];

    for (name, table_open, quote, padding) in variants {
        let book = write_ods_dimension_variant(dir.path(), name, table_open, quote, padding);
        let inspect_error = inspect(&book, None).expect_err(name);
        assert_eq!(
            inspect_error.kind(),
            "needs-memory",
            "{name}: {inspect_error}"
        );

        let sheet_error = iqleb_core::sheets(&book).expect_err(name);
        assert_eq!(sheet_error.kind(), "needs-memory", "{name}: {sheet_error}");

        let output = book.with_extension("csv");
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let convert_error = convert(&book, &output, &options, |_| {}).expect_err(name);
        assert_eq!(
            convert_error.kind(),
            "needs-memory",
            "{name}: {convert_error}"
        );
        assert!(!output.exists(), "{name} created an output before refusal");
    }
}

#[test]
fn an_ods_with_a_trailing_repeat_run_converts_normally() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        r#"{ODS_HEADER}{ODS_DATA}<table:table-row table:number-rows-repeated="1048576"><table:table-cell/></table:table-row>"#
    );
    let book = write_ods(dir.path(), "trailing", "s", &rows);

    let info = inspect(&book, None).expect("a trailing empty run must not trip the guard");
    assert_eq!(info.row_count, Some(1), "the empty tail isn't data");
    assert_eq!(info.columns[0].name, "id");
}

#[test]
fn an_ods_with_a_modest_interior_gap_converts() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        r#"{ODS_HEADER}{ODS_DATA}<table:table-row table:number-rows-repeated="500"><table:table-cell/></table:table-row>{ODS_DATA}"#
    );
    let book = write_ods(dir.path(), "gap", "s", &rows);

    let info = inspect(&book, None).expect("a modest gap is not a bomb");
    assert_eq!(info.row_count, Some(502), "the gap is materialised");
}

#[test]
fn unparseable_ods_content_passes_through() {
    let dir = tempfile::tempdir().unwrap();
    let rows = format!(
        r#"{ODS_HEADER}{ODS_DATA}<table:table-row table:number-rows-repeated="lots"><table:table-cell/></table:table-row>{ODS_DATA}"#
    );
    let book = write_ods(dir.path(), "junk", "s", &rows);

    if let Err(err) = inspect(&book, None) {
        assert_ne!(
            err.kind(),
            "needs-memory",
            "an unparseable repeat must not manufacture a rejection: {err}"
        );
    }
}

#[test]
fn a_plain_xls_without_a_zip_trailer_converts_and_inspects() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("plain.xls");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/xls/plain.xls"),
        &book,
    )
    .unwrap();
    assert!(!std::fs::read(&book)
        .unwrap()
        .windows(4)
        .any(|window| window == b"PK\x05\x06"));

    let output = dir.path().join("plain.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    convert(&book, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "name,qty\napple,3\npear,5\n"
    );
    assert_eq!(inspect(&book, None).unwrap().row_count, Some(2));
    assert_eq!(iqleb_core::sheet_names(&book).unwrap(), ["Plain"]);
}
