use crate::common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::{core_fixture, iqleb, run_between, run_on, stderr_of, write_file};

const ORC_DATA_STREAM_BYTE: usize = 587;

fn corpus_seed(target: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/fuzz/corpus")
        .join(target)
        .join(name)
}

fn only_stderr_line(output: &Output) -> String {
    let stderr = stderr_of(output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    stderr.trim_end().to_string()
}

fn json_failure(input: &Path) -> serde_json::Value {
    let output = run_on(&["convert", "--json", "--to", "csv"], input);
    assert_eq!(only_stderr_line(&output), "1 of 1 conversions failed.");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["results"][0].clone()
}

#[test]
fn a_recovered_parquet_panic_prints_only_the_invalid_data_error() {
    for (seed, detail, tag) in [
        (
            "page_levels_bit_overrun_second_page",
            "a data page is damaged",
            "parquet-data-page-damaged",
        ),
        (
            "column_chunk_negative_offset",
            "a page header is damaged",
            "parquet-header-overruns",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(format!("{seed}.parquet"));
        std::fs::copy(corpus_seed("parquet_read", seed), &input).unwrap();
        let expected = format!("isn't valid — expected Parquet: {detail}");

        let convert = run_between(&["convert"], &input, &["--to", "csv"]);
        let inspect = run_on(&["inspect"], &input);
        for output in [convert, inspect] {
            let line = only_stderr_line(&output);
            assert!(line.ends_with(&expected), "{seed}: {line}");
        }

        let result = json_failure(&input);
        assert_eq!(result["errorKind"], "invalid-data", "{seed}: {result}");
        assert_eq!(result["errorFields"]["detailTag"], tag, "{seed}: {result}");
        if tag == "parquet-header-overruns" {
            assert_eq!(
                result["errorFields"]["innerMessage"], "panic",
                "{seed}: {result}"
            );
        }
    }
}

#[test]
fn a_recovered_orc_panic_prints_only_the_read_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = std::fs::read(corpus_seed("orc_read", "apache_test1")).unwrap();
    bytes[ORC_DATA_STREAM_BYTE] = 0x80;
    let input = write_file(dir.path(), "damaged.orc", bytes);

    let convert = run_between(&["convert"], &input, &["--to", "csv"]);
    let inspect = run_on(&["inspect"], &input);
    for output in [convert, inspect] {
        let line = only_stderr_line(&output);
        assert!(
            line.contains("isn't valid \u{2014} expected ORC file: the ORC reader could not decode ")
                && line.ends_with("; the file is probably damaged")
                || line.ends_with(
                    "isn't valid \u{2014} expected ORC file: the ORC reader could not decode this file; it is probably damaged"
                ),
            "{line}"
        );
        assert!(!line.contains("panicked"), "{line}");
    }
}

#[cfg(debug_assertions)]
#[test]
fn an_uncaught_panic_still_prints_the_internal_error() {
    let output = iqleb()
        .arg("formats")
        .env("IQLEB_CLI_TEST_PANIC", "1")
        .output()
        .expect("run iqleb");
    assert_eq!(
        only_stderr_line(&output),
        "iqleb hit an unexpected internal error. Please report this at https://github.com/Iqleb/Iqleb/issues"
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn an_unusable_temp_directory_fails_each_xlsx_conversion_and_keeps_the_json_summary() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-dir");
    let inputs = [
        write_file(dir.path(), "a.csv", "id,name\n1,a\n2,b\n"),
        write_file(dir.path(), "t.tsv", "id\tname\n1\ta\n"),
        write_file(dir.path(), "b.jsonl", "{\"id\":1}\n"),
    ];

    let output = iqleb()
        .args(["convert", "--json", "--to", "xlsx"])
        .args(&inputs)
        .env("TMPDIR", &missing)
        .env("TMP", &missing)
        .env("TEMP", &missing)
        .output()
        .expect("run iqleb");

    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(!stderr.contains("unexpected internal error"), "{stderr}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let results = value["results"].as_array().unwrap();
    assert_eq!(results.len(), 3, "{value}");
    for result in results {
        assert_eq!(result["errorKind"], "write-failed", "{value}");
        let message = result["error"].as_str().unwrap_or_default();
        assert!(message.contains("temporary directory"), "{value}");
    }
    assert!(!dir.path().join("a.xlsx").exists());
}

#[test]
fn an_unusable_temp_directory_prints_one_xlsx_write_error_line() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-dir");
    let input = write_file(dir.path(), "a.csv", "id,name\n1,a\n");

    let output = iqleb()
        .args(["convert", "--to", "xlsx"])
        .arg(&input)
        .env("TMPDIR", &missing)
        .env("TMP", &missing)
        .env("TEMP", &missing)
        .output()
        .expect("run iqleb");

    let line = only_stderr_line(&output);
    assert!(line.contains("temporary directory"), "{line}");
    assert!(!line.contains("unexpected internal error"), "{line}");
}

fn run_with_closed_stderr(command: &mut Command, stdin: Option<&[u8]>) -> Output {
    let mut child = command
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    drop(child.stderr.take());
    if let Some(bytes) = stdin {
        let mut pipe = child.stdin.take().unwrap();
        let _ = pipe.write_all(bytes);
    }
    child.wait_with_output().unwrap()
}

fn staged_stdin_copies(dir: &Path) -> Vec<String> {
    let mut names = common::listing(dir);
    names.retain(|name| name.starts_with("iqleb-stdin-"));
    names
}

#[test]
fn a_missing_input_with_closed_stderr_exits_one() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec!["convert", "missing.csv"],
        vec!["convert", "missing.csv", "--json"],
        vec!["inspect", "missing.csv"],
        vec!["inspect", "missing.csv", "--json"],
    ] {
        let output = run_with_closed_stderr(iqleb().current_dir(dir.path()).args(&args), None);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
    }
}

#[test]
fn a_delimiter_advisory_with_closed_stderr_keeps_the_json_result() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "semicolon.csv", "id;name\n1;Amina\n");

    let inspect = run_with_closed_stderr(
        iqleb()
            .current_dir(dir.path())
            .args(["inspect", "semicolon.csv", "--json"]),
        None,
    );
    assert_eq!(inspect.status.code(), Some(0));
    let value: serde_json::Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert!(value.is_object(), "{value}");

    let convert = run_with_closed_stderr(
        iqleb().current_dir(dir.path()).args([
            "convert",
            "semicolon.csv",
            "--to",
            "jsonl",
            "--json",
        ]),
        None,
    );
    assert_eq!(convert.status.code(), Some(0));
    let value: serde_json::Value = serde_json::from_slice(&convert.stdout).unwrap();
    assert_eq!(value["converted"], 1, "{value}");
    assert!(dir.path().join("semicolon.jsonl").exists());
}

#[test]
fn a_stdin_advisory_with_closed_stderr_leaves_no_staged_copy() {
    let dir = tempfile::tempdir().unwrap();
    let temp = tempfile::tempdir().unwrap();

    let output = run_with_closed_stderr(
        iqleb()
            .current_dir(dir.path())
            .args(["convert", "-", "--from", "csv", "--to", "jsonl"])
            .env("TMPDIR", temp.path())
            .env("TMP", temp.path())
            .env("TEMP", temp.path()),
        Some(b"id;name\n1;Amina\n"),
    );

    assert_eq!(output.status.code(), Some(0));
    assert!(!output.stdout.is_empty());
    assert_eq!(staged_stdin_copies(temp.path()), Vec::<String>::new());
}

#[test]
fn closing_stdout_and_stderr_does_not_abort_a_large_streamed_conversion() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "large.csv", common::big_csv());

    let mut child = iqleb()
        .current_dir(dir.path())
        .args(["convert", "large.csv", "--to", "jsonl", "-o", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    drop(child.stdout.take());
    drop(child.stderr.take());
    let status = child.wait().unwrap();

    assert!(matches!(status.code(), Some(0 | 1)), "{status:?}");
}

#[cfg(debug_assertions)]
#[test]
fn an_uncaught_panic_with_closed_stderr_still_exits_one() {
    let output = run_with_closed_stderr(
        iqleb().arg("formats").env("IQLEB_CLI_TEST_PANIC", "1"),
        None,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
}

fn flipped_fixture(dir: &Path, fixture: &str, name: &str, offset: usize) -> PathBuf {
    let mut bytes = std::fs::read(core_fixture(fixture)).unwrap();
    bytes[offset] = 0xFF;
    write_file(dir, name, bytes)
}

#[test]
fn a_recovered_excel_panic_prints_only_the_invalid_data_error() {
    let dir = tempfile::tempdir().unwrap();
    for (fixture, name, offset, format) in [
        ("chart-sheets/charted.xlsb", "b3.xlsb", 1936, "XLSB"),
        ("chart-sheets/charted.xlsb", "strings.xlsb", 10010, "XLSB"),
        ("chart-sheets/charted.xls", "x4.xls", 4235, "XLS"),
    ] {
        let input = flipped_fixture(dir.path(), fixture, name, offset);
        let expected = format!(
            "'{}' isn't valid \u{2014} expected {format}: the Excel reader could not decode this file; it is probably damaged",
            input.display()
        );
        let convert = run_between(&["convert"], &input, &["--to", "parquet"]);
        let inspect = run_on(&["inspect"], &input);
        let inspect_json = run_on(&["inspect", "--json"], &input);
        for output in [convert, inspect, inspect_json] {
            assert_eq!(only_stderr_line(&output), expected, "{name}");
        }

        let result = json_failure(&input);
        assert_eq!(result["errorKind"], "invalid-data", "{name}: {result}");
        assert_eq!(
            result["errorFields"]["detailTag"], "excel-undecodable",
            "{name}: {result}"
        );
    }
}

#[test]
fn a_recovered_panic_in_one_sheet_leaves_the_other_sheets_converting() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("book.xlsb");
    std::fs::copy(core_fixture("xlsb/one_damaged_sheet.xlsb"), &input).unwrap();
    let output = run_between(&["convert"], &input, &["--sheet", "all", "--to", "csv"]);
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert_eq!(stderr.lines().count(), 2, "{stderr}");
    assert!(
        stderr.contains("book-Data2.csv: ")
            && stderr.contains("expected XLSB: the Excel reader could not decode this file"),
        "{stderr}"
    );
    assert!(stderr.ends_with("1 of 3 conversions failed.\n"), "{stderr}");
    assert!(dir.path().join("book-Data.csv").exists());
    assert!(!dir.path().join("book-Data2.csv").exists());
    assert!(dir.path().join("book-Data3.csv").exists());
}
