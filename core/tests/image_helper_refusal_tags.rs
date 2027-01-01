use crate::common::error_fields::{refuse, tag};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};
use rusqlite::Connection;

#[test]
fn svg_psd_and_raw_refusals_in_our_words_are_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("a.svg", b"<html><body/></html>".as_slice()),
        ("b.svg", b"\xff\xfe<\0s\0v\0g\0>\0".as_slice()),
        ("c.psd", b"8BPS\0\x03".as_slice()),
        ("d.dng", b"not a raw file".as_slice()),
    ] {
        let error = refuse(dir.path(), name, bytes, OutputFormat::Png);
        assert_eq!(
            tag(&error).as_deref(),
            Some("image-refused"),
            "{name}: {error}"
        );
    }
}

#[test]
fn svg_parser_text_stays_foreign() {
    let dir = tempfile::tempdir().unwrap();
    let error = refuse(dir.path(), "a.svg", b"<svg", OutputFormat::Png);
    assert_eq!(tag(&error).as_deref(), Some("foreign"), "{error}");
}

#[test]
fn values_verification_of_an_unsupported_output_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.csv");
    std::fs::write(&input, "a\n1\n").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Json,
        verify_values: true,
        ..Default::default()
    };
    let error = convert(&input, &dir.path().join("o.json"), &options, |_| {}).unwrap_err();
    assert_eq!(tag(&error).as_deref(), Some("output-refused"), "{error}");
}

#[test]
fn a_database_with_no_tables_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.db");
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE t (x); DROP TABLE t")
        .unwrap();
    let error = inspect(&path, None).unwrap_err();
    assert_eq!(tag(&error).as_deref(), Some("sqlite-refused"), "{error}");
}
