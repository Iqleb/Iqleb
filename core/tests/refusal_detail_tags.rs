use crate::common::error_fields::tag_text as tag;
use crate::common::options::options_for;
use crate::common::write_file;
use apache_avro::{types::Value, Codec, DeflateSettings, Schema, Writer};
use arrow::array::{ArrayRef, Int64Array, RecordBatch};
use arrow::ipc::writer::StreamWriter;
use iqleb_core::{convert, IqlebError, OutputFormat};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const TAG: &str = "input-variant-unsupported";

fn refusal(path: &Path, to: OutputFormat) -> IqlebError {
    let options = options_for(to);
    convert(path, &path.with_extension("out"), &options, |_| {}).expect_err("must be refused")
}

fn assert_refusal(error: IqlebError, kind: &str, expected_tag: &str, sentence: &str) {
    let text = error.to_string();
    assert_eq!(error.kind(), kind, "{text}");
    assert_eq!(tag(&error), expected_tag, "{text}");
    assert!(text.contains(sentence), "{text}");
}

fn avro_with(schema: &str, value: Value) -> Vec<u8> {
    let schema = Schema::parse_str(schema).unwrap();
    let mut writer = Writer::with_codec(
        &schema,
        Vec::new(),
        Codec::Deflate(DeflateSettings::default()),
    )
    .unwrap();
    writer.append_value_ref(&value).unwrap();
    writer.into_inner().unwrap()
}

fn encrypted_ods(dir: &Path) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/people.ods");
    let mut archive = zip::ZipArchive::new(std::fs::File::open(source).unwrap()).unwrap();
    let path = dir.join("book.ods");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let manifest = r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"><manifest:encryption-data manifest:checksum-type="SHA1/1K" manifest:checksum="AAAA"><manifest:algorithm manifest:algorithm-name="http://www.w3.org/2001/04/xmlenc#aes256-cbc" manifest:initialisation-vector="AAAA"/></manifest:encryption-data></manifest:file-entry></manifest:manifest>"#;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        if entry.is_dir() {
            continue;
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        if name == "META-INF/manifest.xml" {
            bytes = manifest.as_bytes().to_vec();
        }
        writer
            .start_file(&name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap();
    path
}

fn xlsx_without_sheet_part(dir: &Path) -> PathBuf {
    let path = dir.join("book.xlsx");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let parts = [
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId4"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#,
        ),
    ];
    for (name, body) in parts {
        zip.start_file(name, options).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

#[test]
fn an_arrow_ipc_stream_is_refused_with_its_own_tag() {
    let dir = tempfile::tempdir().unwrap();
    let batch =
        RecordBatch::try_from_iter([("a", Arc::new(Int64Array::from(vec![1, 2])) as ArrayRef)])
            .unwrap();
    let mut bytes = Vec::new();
    let mut writer = StreamWriter::try_new(&mut bytes, &batch.schema()).unwrap();
    writer.write(&batch).unwrap();
    writer.finish().unwrap();
    let path = write_file(dir.path(), "stream.arrow", bytes);
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "read-failed",
        TAG,
        "it is an Arrow IPC stream, and Iqleb reads the Arrow IPC file format (Feather V2) — save it as a file instead.",
    );
}

#[test]
fn a_feather_v1_file_is_refused_with_its_own_tag() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_file(
        dir.path(),
        "v1.arrow",
        [b"FEA1".as_slice(), &[0; 64]].concat(),
    );
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "read-failed",
        TAG,
        "it is a Feather V1 file, and Iqleb reads Feather V2",
    );
}

#[test]
fn an_avro_codec_iqleb_does_not_read_is_refused_with_its_own_tag() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = avro_with(
        r#"{"type":"record","name":"r","fields":[{"name":"a","type":"long"}]}"#,
        Value::Record(vec![("a".into(), Value::Long(1))]),
    );
    let codec = b"avro.codec\x0edeflate";
    let at = bytes
        .windows(codec.len())
        .position(|window| window == codec)
        .unwrap();
    bytes[at + 11..at + 18].copy_from_slice(b"zzzzzzz");
    let path = write_file(dir.path(), "codec.avro", bytes);
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "read-failed",
        TAG,
        "the Avro codec 'zzzzzzz' isn't supported — Iqleb reads null, deflate, snappy and zstandard.",
    );
}

#[test]
fn avro_rows_that_are_not_records_are_refused_with_the_variant_tag() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = avro_with(
        r#"["null","string"]"#,
        Value::Union(1, Box::new(Value::String("x".into()))),
    );
    let path = write_file(dir.path(), "union.avro", bytes);
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "read-failed",
        TAG,
        "its rows are union values, and Iqleb reads Avro files whose rows are records.",
    );
}

#[test]
fn a_password_protected_workbook_is_refused_with_the_encrypted_tag() {
    let dir = tempfile::tempdir().unwrap();
    let path = encrypted_ods(dir.path());
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "document-refused",
        "document-encrypted",
        "workbook is password-protected; remove the password and try again",
    );
}

#[test]
fn a_cell_too_long_for_ods_is_refused_with_its_own_tag() {
    let dir = tempfile::tempdir().unwrap();
    let csv = format!("a\n{}\n", "x".repeat(40_000));
    let path = write_file(dir.path(), "wide.csv", csv);
    assert_refusal(
        refusal(&path, OutputFormat::Ods),
        "write-failed",
        "ods-output-too-large",
        "ODS output holds at most 32,767 characters per cell",
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_damaged_xls_container_is_refused_with_the_workbook_tag() {
    let dir = tempfile::tempdir().unwrap();
    let header = crate::excel_legacy_allocation::valid_workbook().header;
    let path = write_file(dir.path(), "book.xls", header);
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "invalid-data",
        "workbook-damaged",
        "its FAT sectors cannot be read",
    );
}

#[test]
fn bytes_that_are_not_a_workbook_are_refused_with_the_workbook_tag() {
    let dir = tempfile::tempdir().unwrap();
    let bytes: Vec<u8> = (0..700u32)
        .map(|k| (k.wrapping_mul(37) % 251) as u8)
        .collect();
    let path = write_file(dir.path(), "noise.xls", bytes);
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "invalid-data",
        "workbook-damaged",
        "expected an Excel or ODS workbook: not a workbook",
    );
}

#[test]
fn an_xlsx_sheet_without_its_relationship_is_refused_with_the_workbook_tag() {
    let dir = tempfile::tempdir().unwrap();
    let path = xlsx_without_sheet_part(dir.path());
    assert_refusal(
        refusal(&path, OutputFormat::Csv),
        "invalid-data",
        "workbook-damaged",
        "sheet 'Sheet1' has no part to read: relationship rId4 does not exist",
    );
}
