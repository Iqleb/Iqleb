use super::support::*;
use crate::common::write_file;
use iqleb_core::{convert, convert_with_cancellation, ConversionCancellation, OutputFormat};

#[test]
fn cancelling_keeps_the_destination_and_clears_the_temporary() {
    let dir = tempfile::tempdir().unwrap();
    let line = format!("{{\"s\":\"{}\"}}\n", "x".repeat(100));
    let input = write_file(dir.path(), "t.jsonl", line.repeat(300_000));
    let output = dir.path().join("t.ods");
    std::fs::write(&output, KEPT).unwrap();
    let cancellation = ConversionCancellation::new();
    let from_callback = cancellation.clone();

    let error = convert_with_cancellation(
        &input,
        &output,
        &options(OutputFormat::Ods),
        &cancellation,
        move |progress| {
            if progress.rows > 0 {
                from_callback.cancel();
            }
        },
    )
    .unwrap_err();

    assert_eq!(error.kind(), "cancelled");
    assert_eq!(
        error
            .fields()
            .into_iter()
            .find(|(name, _)| *name == "stage")
            .unwrap()
            .1,
        "encode"
    );
    assert_eq!(std::fs::read_to_string(&output).unwrap(), KEPT);
    assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
}

#[test]
fn an_ods_input_cannot_target_ods() {
    assert!(!iqleb_core::allowed_outputs(iqleb_core::InputFormat::Ods).contains(&OutputFormat::Ods));
}

#[test]
fn the_other_refusals_keep_their_full_wording() {
    let dir = tempfile::tempdir().unwrap();
    let long = write_file(
        dir.path(),
        "long.jsonl",
        format!("{{\"s\":\"{}\"}}\n", "x".repeat(32_768)),
    );
    let output = dir.path().join("long.ods");
    let error = convert(&long, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();
    refusal(
        &error,
        &output,
        &format!("column 1 ('s') of '{}' has a cell of more than 32,767 characters in row 1; ODS output holds at most 32,767 characters per cell, the limit Iqleb mirrors from XLSX. Convert to CSV, JSONL or Parquet instead.", long.display()),
    );

    let control = write_file(dir.path(), "control.jsonl", "{\"s\":\"a\\u000bb\"}\n");
    let output = dir.path().join("control.ods");
    let error = convert(&control, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();
    refusal(
        &error,
        &output,
        "column 's' contains U+000B, a character an XML document such as ODS content can't hold. Convert to CSV, JSONL or Parquet instead.",
    );
}

#[test]
fn a_long_cell_of_a_delimited_input_names_the_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let long = "x".repeat(32_768);
    for (name, text, comment, line) in [
        ("blank.csv", format!("a,s\n\n1,x\n\n\n2,{long}\n"), None, 6),
        (
            "quoted.csv",
            format!("a,s\n1,\"x\ny\"\n2,{long}\n"),
            None,
            4,
        ),
        (
            "comment.tsv",
            format!("a\ts\n#c\n1\t{long}\n"),
            Some(b'#'),
            3,
        ),
        ("header.csv", format!("\n\na,{long}\n1,x\n"), None, 3),
    ] {
        let input = write_file(dir.path(), name, text);
        let mut options = options(OutputFormat::Ods);
        options.csv.comment = comment;
        let output = dir.path().join("long.ods");
        let message = convert(&input, &output, &options, |_| {})
            .unwrap_err()
            .to_string();
        assert!(
            message.contains(&format!("32,767 characters on line {line}; ODS")),
            "{name}: {message}"
        );
        assert!(!output.exists());
    }
}
