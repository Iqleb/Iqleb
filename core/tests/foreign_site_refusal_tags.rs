use crate::common::error_fields::{assert_tag, refuse, tag};
use iqleb_core::OutputFormat;
use std::io::Write;

#[test]
fn an_orc_file_shorter_than_its_header_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.orc", b"ORC", OutputFormat::Jsonl),
        "read-refused",
        "shorter than the ORC header and postscript",
    );
}

#[test]
fn a_caption_file_that_is_not_webvtt_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.vtt", b"hello\n", OutputFormat::Srt),
        "read-refused",
        "does not start with WEBVTT",
    );
}

#[test]
fn a_text_file_with_a_compression_suffix_but_plain_text_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(dir.path(), "t.csv.gz", b"a,b\n1,2\n", OutputFormat::Jsonl),
        "read-refused",
        "it is not compressed",
    );
}

#[test]
fn a_text_file_holding_compressed_bytes_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(b"a,b\n1,2\n").unwrap();
    let error = refuse(
        dir.path(),
        "t.csv",
        &encoder.finish().unwrap(),
        OutputFormat::Jsonl,
    );
    assert_eq!(tag(&error).as_deref(), Some("read-refused"), "{error}");
}

#[test]
fn a_json_wrapper_with_a_repeated_key_is_tagged_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    assert_tag(
        &refuse(
            dir.path(),
            "t.json",
            br#"{"a":[{"x":1}],"a":[{"x":2}]}"#,
            OutputFormat::Jsonl,
        ),
        "json-refused",
        "duplicate key 'a' in wrapper object",
    );
}
