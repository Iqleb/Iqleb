use crate::common;
use crate::common::options::options_for;

use common::write_file;
use iqleb_core::{
    convert, verify_output, ConvertOptions, ConvertReport, CsvOptions, IqlebError, OutputFormat,
};
use std::path::{Path, PathBuf};

fn convert_to_csv(dir: &Path, body: &str) -> (PathBuf, PathBuf, u64) {
    let input = write_file(dir, "data.tsv", body);
    let output = dir.join("data.csv");
    let options = options_for(OutputFormat::Csv);
    let report = convert(&input, &output, &options, |_| {}).expect("conversion succeeds");
    (input, output, report.rows)
}

fn verify(input: &Path, output: &Path, to: OutputFormat, rows: u64) -> Result<(), IqlebError> {
    verify_output(
        input,
        output,
        to,
        rows,
        None,
        &CsvOptions::default(),
        &Default::default(),
    )
}

#[test]
fn a_short_output_is_caught_with_both_counts() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output, rows) = convert_to_csv(dir.path(), "a\tb\n1\t2\n3\t4\n5\t6\n");
    assert_eq!(rows, 3);

    std::fs::write(&output, "a,b\n1,2\n").unwrap();

    let err =
        verify(&input, &output, OutputFormat::Csv, rows).expect_err("verification must notice");
    assert_eq!(err.kind(), "verify-mismatch");
    match &err {
        IqlebError::VerifyMismatch {
            expected_rows,
            actual_rows,
            expected_columns,
            actual_columns,
            ..
        } => {
            assert_eq!(*expected_rows, 3, "what the conversion reported");
            assert_eq!(*actual_rows, 1, "what re-reading the output found");
            assert_eq!(*expected_columns, 2);
            assert_eq!(*actual_columns, 2);
        }
        other => panic!("expected VerifyMismatch, got {other}"),
    }

    assert!(
        output.exists(),
        "a failed verification must leave the output in place to inspect"
    );
    let message = err.to_string();
    assert!(
        message.contains("left in place"),
        "message should say the file was kept: {message}"
    );
}

#[test]
fn a_narrower_output_is_caught() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output, rows) = convert_to_csv(dir.path(), "a\tb\tc\n1\t2\t3\n4\t5\t6\n");
    assert_eq!(rows, 2);

    std::fs::write(&output, "a,b\n1,2\n4,5\n").unwrap();

    let err =
        verify(&input, &output, OutputFormat::Csv, rows).expect_err("verification must notice");
    match &err {
        IqlebError::VerifyMismatch {
            expected_rows,
            actual_rows,
            expected_columns,
            actual_columns,
            ..
        } => {
            assert_eq!((*expected_rows, *actual_rows), (2, 2), "rows still line up");
            assert_eq!(*expected_columns, 3, "the input has three columns");
            assert_eq!(*actual_columns, 2, "the output has two");
        }
        other => panic!("expected VerifyMismatch, got {other}"),
    }
    assert!(output.exists());
}

#[test]
fn a_longer_output_is_caught() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output, rows) = convert_to_csv(dir.path(), "a\tb\n1\t2\n");
    assert_eq!(rows, 1);

    std::fs::write(&output, "a,b\n1,2\n1,2\n").unwrap();

    let err =
        verify(&input, &output, OutputFormat::Csv, rows).expect_err("verification must notice");
    match &err {
        IqlebError::VerifyMismatch {
            expected_rows,
            actual_rows,
            ..
        } => assert_eq!((*expected_rows, *actual_rows), (1, 2)),
        other => panic!("expected VerifyMismatch, got {other}"),
    }
}

#[test]
fn an_untouched_output_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output, rows) = convert_to_csv(dir.path(), "a\tb\n1\t2\n3\t4\n5\t6\n");
    verify(&input, &output, OutputFormat::Csv, rows).expect("an intact conversion verifies");
}

#[test]
fn a_missing_output_is_an_io_error_not_a_mismatch() {
    let dir = tempfile::tempdir().unwrap();
    let (input, output, rows) = convert_to_csv(dir.path(), "a\tb\n1\t2\n");
    std::fs::remove_file(&output).unwrap();

    let err = verify(&input, &output, OutputFormat::Csv, rows)
        .expect_err("a vanished output can't verify");
    assert_ne!(
        err.kind(),
        "verify-mismatch",
        "a missing file is not a count mismatch: {err}"
    );
}

#[test]
fn headerless_delimited_output_verifies_without_losing_first_row() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.tsv", "a\tb\n1\t2\n3\t4\n");
    let output = dir.path().join("data.txt");
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: iqleb_core::DelimitedOutputOptions {
            delimiter: Some(b';'),
            header: false,
            line_ending: iqleb_core::LineEnding::Lf,
        },
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).expect("convert succeeds");
    assert_eq!(report.rows, 2);
    verify_output(
        &input,
        &output,
        OutputFormat::DelimitedText,
        report.rows,
        None,
        &CsvOptions::default(),
        &options.delimited,
    )
    .expect("headerless custom-delimited verification succeeds without row loss");
}

#[test]
fn zero_row_headerless_delimited_output_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.tsv", "a\tb\n");
    let output = dir.path().join("data.txt");
    let options = ConvertOptions {
        to: OutputFormat::DelimitedText,
        delimited: iqleb_core::DelimitedOutputOptions {
            delimiter: Some(b';'),
            header: false,
            line_ending: iqleb_core::LineEnding::Lf,
        },
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).expect("convert succeeds");
    assert_eq!(report.rows, 0);
    verify_output(
        &input,
        &output,
        OutputFormat::DelimitedText,
        report.rows,
        None,
        &CsvOptions::default(),
        &options.delimited,
    )
    .expect("zero-row headerless verification succeeds");
}

fn verify_conversion(input: &Path, to: OutputFormat) -> Result<ConvertReport, IqlebError> {
    let output = input.with_extension(to.extension());
    let options = options_for(to);
    let report = convert(input, &output, &options, |_| {})?;
    verify(input, &output, to, report.rows)?;
    Ok(report)
}

fn codes_with_a_late_word() -> impl Iterator<Item = (usize, String)> {
    (0..10_050).map(|id| match id {
        10_020 => (id, "X-17".to_string()),
        _ => (id, (1000 + id).to_string()),
    })
}

#[test]
fn numeric_codes_followed_by_a_word_verify() {
    let dir = tempfile::tempdir().unwrap();
    let records: Vec<String> = codes_with_a_late_word()
        .map(|(id, code)| format!(r#"{{"id":{id},"code":"{code}"}}"#))
        .collect();
    let input = write_file(dir.path(), "codes.json", format!("[{}]", records.join(",")));

    let report = verify_conversion(&input, OutputFormat::Csv).expect("the CSV verifies");
    assert_eq!(report.rows, 10_050);
}

#[test]
fn a_column_the_conversion_widened_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let rows: String = codes_with_a_late_word()
        .map(|(id, code)| format!("{id},{code}\n"))
        .collect();
    let input = write_file(dir.path(), "codes.csv", format!("id,code\n{rows}"));

    let report = verify_conversion(&input, OutputFormat::Tsv).expect("the TSV verifies");
    assert!(
        report.notes.iter().any(|note| note.contains("'code'")),
        "the conversion read 'code' as text: {:?}",
        report.notes
    );
}

#[test]
fn text_that_looks_like_a_date_or_timestamp_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "log.jsonl",
        concat!(
            r#"{"day":"0000-00-00","line":"2024-01-02 10:00:00 INFO service started"}"#,
            "\n",
            r#"{"day":"0000-00-00","line":"2024-01-02 12:00:00 PM"}"#,
            "\n",
        ),
    );

    for to in [
        OutputFormat::Csv,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::DelimitedText,
    ] {
        verify_conversion(&input, to).unwrap_or_else(|e| panic!("{to} output: {e}"));
    }
}

#[test]
fn zero_row_json_and_jsonl_outputs_fail_verification_because_they_cannot_be_read_back() {
    let dir = tempfile::tempdir().unwrap();
    let header_only = write_file(dir.path(), "header_only.csv", "id,name\n");
    let empty_parquet = common::convert_to(&header_only, OutputFormat::Parquet);

    for input in [&header_only, &empty_parquet] {
        for to in [OutputFormat::Json, OutputFormat::Jsonl] {
            let error = verify_conversion(input, to)
                .expect_err(&format!("{} to {to} cannot be read back", input.display()));
            assert_eq!(error.kind(), "verify-read-failed");
        }
    }
}

#[test]
fn an_emptied_json_or_jsonl_output_of_a_non_empty_conversion_fails() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.tsv", "a\tb\n1\t2\n3\t4\n");

    for (to, emptied) in [(OutputFormat::Json, "[]"), (OutputFormat::Jsonl, "")] {
        let output = common::convert_to(&input, to);
        std::fs::write(&output, emptied).unwrap();
        verify(&input, &output, to, 2).expect_err("an emptied output must fail verification");
    }
}

fn convert_and_verify(to: OutputFormat, file_name: &str) -> Result<(), IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "a.jsonl",
        "{\"id\":1,\"name\":\"alice\",\"score\":3.5}\n{\"id\":2,\"name\":\"bob\",\"score\":4.0}\n{\"id\":3,\"name\":\"carol\",\"score\":null}\n",
    );
    let output = dir.path().join(file_name);
    let options = options_for(to);
    let report = convert(&input, &output, &options, |_| {}).expect("conversion succeeds");
    verify(&input, &output, to, report.rows)
}

#[test]
fn tab_delimited_output_in_a_txt_file_verifies() {
    convert_and_verify(OutputFormat::Tsv, "out.txt").expect("tsv in .txt verifies");
}

#[test]
fn pipe_delimited_output_in_a_txt_file_verifies() {
    convert_and_verify(OutputFormat::Psv, "out.txt").expect("psv in .txt verifies");
}

#[test]
fn csv_output_in_a_tsv_file_verifies() {
    convert_and_verify(OutputFormat::Csv, "out.tsv").expect("csv in .tsv verifies");
}

#[test]
fn json_output_in_an_ndjson_file_verifies() {
    convert_and_verify(OutputFormat::Json, "out.ndjson").expect("json in .ndjson verifies");
}

#[test]
fn output_with_an_unrecognized_extension_verifies() {
    convert_and_verify(OutputFormat::Csv, "out.dat").expect("csv in .dat verifies");
}

#[test]
fn zero_row_json_output_in_an_ndjson_file_fails_verification() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "empty.csv", "id,name\n");
    let output = dir.path().join("empty.ndjson");
    let options = options_for(OutputFormat::Json);
    let report = convert(&input, &output, &options, |_| {}).expect("conversion succeeds");
    assert_eq!(report.rows, 0);
    let error = verify(&input, &output, OutputFormat::Json, report.rows)
        .expect_err("empty json array in .ndjson cannot be read back");
    assert_eq!(error.kind(), "verify-read-failed");
}

#[test]
fn a_real_mismatch_in_a_misnamed_file_still_fails() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.csv", "id,name\n1,alice\n2,bob\n");
    let output = write_file(dir.path(), "out.txt", "id\tname\n1\talice\n");
    let err = verify(&input, &output, OutputFormat::Tsv, 2).expect_err("short output must fail");
    assert_eq!(err.kind(), "verify-mismatch");
}

#[test]
fn a_re_read_failure_names_the_output_and_says_it_was_kept() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let output = write_file(dir.path(), "out.jsonl", "{\"a\":1,\"b\":2}\n{not json\n");

    let err = verify(&input, &output, OutputFormat::Jsonl, 2)
        .expect_err("an unreadable output can't verify");

    assert_eq!(err.kind(), "verify-read-failed", "{err}");
    let message = err.to_string();
    assert!(message.contains("out.jsonl"), "names the output: {message}");
    assert!(
        message.contains("left in place"),
        "says it was kept: {message}"
    );
    assert!(output.exists());
    assert!(
        err.fields().iter().any(|(name, _)| *name == "output"),
        "output field: {:?}",
        err.fields()
    );
}
