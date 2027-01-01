use super::support::*;
use crate::common::write_file;
use iqleb_core::{convert, OutputFormat};

#[test]
fn exactly_the_column_limit_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let header: Vec<String> = (0..16_384).map(|n| format!("c{n}")).collect();
    let input = write_file(dir.path(), "t.csv", format!("{}\n", header.join(",")));

    let (ods, _) = to_ods(&input);

    assert_eq!(
        part(&ods, "content.xml").matches("<text:p>c").count(),
        16_384
    );
}

#[test]
fn a_cell_of_exactly_the_character_limit_is_written_even_when_multibyte() {
    let dir = tempfile::tempdir().unwrap();
    let text = "é".repeat(32_767);
    let input = write_file(dir.path(), "t.jsonl", format!("{{\"s\":\"{text}\"}}\n"));

    let (ods, _) = to_ods(&input);

    assert_eq!(back_as_rows(&ods)[0]["s"], text.as_str());
}

#[test]
fn more_columns_than_a_sheet_holds_is_refused_without_advising_jsonl() {
    let dir = tempfile::tempdir().unwrap();
    let header: Vec<String> = (0..16_385).map(|n| format!("c{n}")).collect();
    let input = write_file(dir.path(), "t.csv", format!("{}\n", header.join(",")));
    let output = dir.path().join("t.ods");

    let error = convert(&input, &output, &options(OutputFormat::Ods), |_| {}).unwrap_err();

    refusal(
        &error,
        &output,
        "ODS output holds at most 16,384 columns; this file has 16,385. Convert to CSV or Parquet instead.",
    );
}
