use crate::common::error_fields::assert_tag;
use crate::common::options::options_for;
use crate::common::packages::zip_with;
use iqleb_core::{convert, IqlebError, OutputFormat};
use rusqlite::Connection;
use std::path::Path;

fn refuse(dir: &Path, name: &str, bytes: &[u8]) -> IqlebError {
    let input = dir.join(name);
    std::fs::write(&input, bytes).unwrap();
    convert_file(dir, &input)
}

fn convert_file(dir: &Path, input: &Path) -> IqlebError {
    let options = options_for(OutputFormat::Jsonl);
    convert(input, &dir.join("o.jsonl"), &options, |_| {}).expect_err("must be refused")
}

#[test]
fn a_dbase_record_length_of_zero_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = vec![0u8; 33];
    bytes[0] = 0x03;
    bytes[8] = 33;
    bytes[32] = 0x0D;
    assert_tag(
        &refuse(dir.path(), "t.dbf", &bytes),
        "read-refused",
        "its record length is 0",
    );
}

#[test]
fn a_file_that_is_not_stata_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.dta", &[b'x'; 200]),
        "read-refused",
        "it does not start like a Stata data file",
    );
}

#[test]
fn a_file_that_is_not_sas_transport_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.xpt", &[b'x'; 400]),
        "read-refused",
        "it does not start like a SAS transport file",
    );
}

#[test]
fn a_kmz_with_no_kml_file_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.kmz", &zip_with(&[("notes.txt", b"x")])),
        "read-refused",
        "the archive holds no .kml file",
    );
}

#[test]
fn a_kmz_that_is_not_a_zip_keeps_the_library_text_as_foreign() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.kmz", b"not a zip archive at all"),
        "foreign",
        "the archive is not a readable ZIP",
    );
}

#[test]
fn a_geopackage_without_contents_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.gpkg");
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE t (x)")
        .unwrap();
    assert_tag(
        &convert_file(dir.path(), &path),
        "read-refused",
        "no gpkg_contents table",
    );
}

#[test]
fn a_shapefile_without_its_index_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.shp", &[0u8; 100]),
        "read-refused",
        "that file is not there",
    );
}
