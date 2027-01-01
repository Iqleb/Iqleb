use crate::common;
use crate::common::options::options_for;

use common::write_file;
use iqleb_core::{convert_to_writer, IqlebError, OutputFormat};

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";

fn to_string(
    input: &std::path::Path,
    to: OutputFormat,
) -> Result<(String, Vec<String>), IqlebError> {
    let mut buf: Vec<u8> = Vec::new();
    let options = options_for(to);
    let report = convert_to_writer(input, &options, &mut buf, |_| {})?;
    Ok((String::from_utf8(buf).unwrap(), report.notes))
}

#[test]
fn streams_csv_input_to_each_text_format() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "people.csv", CSV);

    let (jsonl, _) = to_string(&input, OutputFormat::Jsonl).unwrap();
    assert_eq!(
        jsonl,
        "{\"id\":1,\"name\":\"Amina\"}\n{\"id\":2,\"name\":\"Omar\"}\n"
    );

    let (json, _) = to_string(&input, OutputFormat::Json).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        parsed,
        serde_json::json!([{"id":1,"name":"Amina"},{"id":2,"name":"Omar"}])
    );

    let (tsv, _) = to_string(&input, OutputFormat::Tsv).unwrap();
    assert_eq!(tsv, "id\tname\n1\tAmina\n2\tOmar\n");

    let (psv, _) = to_string(&input, OutputFormat::Psv).unwrap();
    assert_eq!(psv, "id|name\n1|Amina\n2|Omar\n");
}

#[test]
fn the_report_counts_the_bytes_the_writer_received() {
    let dir = tempfile::tempdir().unwrap();
    let table = write_file(dir.path(), "people.csv", CSV);
    let document = write_file(dir.path(), "note.md", "# Title\n\nSome text.\n");
    let markup = write_file(dir.path(), "note.adoc", "= Title\n\nSome text.\n");
    let mail = write_file(
        dir.path(),
        "note.eml",
        "From: a@example.com\nTo: b@example.com\nSubject: Hello\n\nSome text.\n",
    );

    for (input, to) in [
        (&table, OutputFormat::Tsv),
        (&table, OutputFormat::Json),
        (&table, OutputFormat::Jsonl),
        (&document, OutputFormat::PlainText),
        (&document, OutputFormat::Html),
        (&markup, OutputFormat::PlainText),
        (&mail, OutputFormat::PlainText),
    ] {
        let mut written = Vec::new();
        let options = options_for(to);
        let report = convert_to_writer(input, &options, &mut written, |_| {}).unwrap();
        assert!(!written.is_empty(), "{input:?} {to}");
        assert_eq!(report.output_bytes, written.len() as u64, "{input:?} {to}");
    }
}

#[test]
fn parquet_and_xlsx_output_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "people.csv", CSV);

    for to in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Xlsx,
    ] {
        let err = to_string(&input, to).unwrap_err();
        assert!(
            matches!(err, IqlebError::UnsupportedStreamingOutput { .. }),
            "{to} should be rejected for a pipe, got {err}"
        );
        assert_eq!(err.kind(), "unsupported-streaming-output");
    }
}

#[test]
fn pipe_rejection_lists_every_streamable_target() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "people.csv", CSV);
    let message = to_string(&input, OutputFormat::Parquet)
        .unwrap_err()
        .to_string();
    assert!(
        message.contains(
            "Write CSV, TSV, PSV, delimited-text, JSON, JSONL, plain-text or Markdown to a pipe"
        ),
        "{message}"
    );
}

#[test]
fn reader_advisory_rides_along_in_the_report() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "api.json",
        r#"{"data": [{"a": 1}, {"a": 2}], "meta": {}}"#,
    );

    let (jsonl, notes) = to_string(&input, OutputFormat::Jsonl).unwrap();
    assert_eq!(jsonl, "{\"a\":1}\n{\"a\":2}\n");
    assert!(
        notes.iter().any(|n| n.contains("'data'")),
        "notes: {notes:?}"
    );
}

struct FullDisk;

impl std::io::Write for FullDisk {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
    }
}

fn failure_to_full_disk(input: &std::path::Path, to: OutputFormat) -> IqlebError {
    let options = options_for(to);
    convert_to_writer(input, &options, &mut FullDisk, |_| {}).unwrap_err()
}

fn assert_write_failure_to_stdout(error: &IqlebError) {
    assert_eq!(error.kind(), "write-failed", "{error}");
    let message = error.to_string();
    assert!(message.contains("standard output"), "{message}");
    assert!(!message.contains("Could not read"), "{message}");
}

fn csv_with_name_width(width: usize) -> String {
    let mut csv = String::from("id,name\n");
    for id in 0..400 {
        csv.push_str(&format!("{id},{}\n", "x".repeat(width)));
    }
    csv
}

#[test]
fn a_full_stdout_is_a_write_failure_for_every_text_format_on_the_final_flush() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "people.csv", CSV);

    for to in [
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Tsv,
        OutputFormat::Psv,
    ] {
        assert_write_failure_to_stdout(&failure_to_full_disk(&input, to));
    }
}

#[test]
fn a_full_stdout_is_a_write_failure_for_json_and_jsonl_mid_stream() {
    let dir = tempfile::tempdir().unwrap();

    for width in 1..=24 {
        let input = write_file(dir.path(), "people.csv", csv_with_name_width(width));
        for to in [OutputFormat::Json, OutputFormat::Jsonl] {
            assert_write_failure_to_stdout(&failure_to_full_disk(&input, to));
        }
    }
}

#[test]
fn a_full_stdout_is_a_write_failure_for_markdown_to_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "note.md", "# Title\n\nBody text.\n");

    assert_write_failure_to_stdout(&failure_to_full_disk(&input, OutputFormat::PlainText));
}
