use crate::common::options::options_for as to;
use crate::common::write_file;
use iqleb_core::{convert, convert_to_writer, verify_output, CsvOptions, NoteKind, OutputFormat};
use std::path::Path;

const TABLES: [(&str, &[&str]); 3] = [
    ("one.csv", &["a"]),
    ("three.csv", &["a", "b", "c"]),
    ("odd.csv", &["naïve", "q\"uote", "Name", "name"]),
];

fn header_only(dir: &Path, file: &str, names: &[&str]) -> std::path::PathBuf {
    let header: Vec<String> = names
        .iter()
        .map(|name| format!("\"{}\"", name.replace('"', "\"\"")))
        .collect();
    write_file(dir, file, format!("{}\n", header.join(",")))
}

fn empty_bytes(format: OutputFormat) -> &'static [u8] {
    match format {
        OutputFormat::Json => b"[]\n",
        _ => b"",
    }
}

#[test]
fn a_table_without_rows_says_json_and_jsonl_do_not_store_its_columns() {
    let dir = tempfile::tempdir().unwrap();
    for (file, names) in TABLES {
        let input = header_only(dir.path(), file, names);
        for format in [OutputFormat::Json, OutputFormat::Jsonl] {
            let output = dir.path().join(format!("{file}.{}", format.extension()));
            let report = convert(&input, &output, &to(format), |_| {}).unwrap();
            assert_eq!(report.rows, 0);
            assert_eq!(std::fs::read(&output).unwrap(), empty_bytes(format));
            let [detail] = report.note_details.as_slice() else {
                panic!("{file} to {format:?}: {:?}", report.note_details);
            };
            assert_eq!(detail.kind, NoteKind::EmptyTableColumnsNotStored);
            assert_eq!(detail.columns, names);
            let [text] = report.notes.as_slice() else {
                panic!("{file} to {format:?}: {:?}", report.notes);
            };
            let written = format!("so the {} file", format.extension().to_uppercase());
            assert!(text.contains(&written), "{text}");
            for name in names {
                assert!(text.contains(name), "{text}");
            }
        }
    }
}

#[test]
fn streaming_a_table_without_rows_carries_the_same_note() {
    let dir = tempfile::tempdir().unwrap();
    for (file, names) in TABLES {
        let input = header_only(dir.path(), file, names);
        for format in [OutputFormat::Json, OutputFormat::Jsonl] {
            let mut written = Vec::new();
            let report = convert_to_writer(&input, &to(format), &mut written, |_| {}).unwrap();
            assert_eq!(written, empty_bytes(format));
            let [detail] = report.note_details.as_slice() else {
                panic!("{file} to {format:?}: {:?}", report.note_details);
            };
            assert_eq!(detail.kind, NoteKind::EmptyTableColumnsNotStored);
            assert_eq!(detail.columns, names);
        }
    }
}

#[test]
fn verify_fails_when_iqleb_cannot_read_a_table_without_rows_back() {
    let dir = tempfile::tempdir().unwrap();
    for (file, names) in TABLES {
        let input = header_only(dir.path(), file, names);
        for format in [OutputFormat::Json, OutputFormat::Jsonl] {
            let output = dir.path().join(format!("{file}.{}", format.extension()));
            convert(&input, &output, &to(format), |_| {}).unwrap();
            let error = verify_output(
                &input,
                &output,
                format,
                0,
                None,
                &CsvOptions::default(),
                &Default::default(),
            )
            .expect_err("an output Iqleb refuses to read is not verified");
            assert_eq!(error.kind(), "verify-read-failed");
        }
    }
}

#[test]
fn a_table_with_rows_carries_no_such_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "rows.csv", "a,b\n1,2\n");
    for format in [OutputFormat::Json, OutputFormat::Jsonl] {
        let output = dir.path().join(format!("rows.{}", format.extension()));
        let report = convert(&input, &output, &to(format), |_| {}).unwrap();
        assert!(report.note_details.is_empty());
        verify_output(
            &input,
            &output,
            format,
            report.rows,
            None,
            &CsvOptions::default(),
            &Default::default(),
        )
        .unwrap();
    }
}
