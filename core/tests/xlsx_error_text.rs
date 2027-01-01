use crate::common::options::options_for as options;
use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, CsvOptions, FixedWidths, OutputFormat};
use std::path::Path;

const LONG_NAME_CHARS: usize = 100_000;
const MESSAGE_BUDGET: usize = 600;

#[test]
fn an_overlong_column_name_is_worded_as_a_name_and_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let name = "é".repeat(LONG_NAME_CHARS);
    let input = write_file(dir.path(), "in.csv", format!("id,{name}\n1,2\n"));
    let output = dir.path().join("out.xlsx");
    let error = convert(&input, &output, &options(OutputFormat::Xlsx), |_| {}).unwrap_err();
    let message = error.to_string();
    assert_eq!(error.kind(), "excel-cell-length", "{message}");
    assert!(message.contains("column name"), "{message}");
    assert!(message.contains("column 2"), "{message}");
    assert!(message.contains(&"é".repeat(40)), "{message}");
    assert!(!message.contains("record 0"), "{message}");
    assert!(!message.contains("line"), "{message}");
    assert!(message.contains("has 100,000."), "{message}");
    assert!(message.len() < MESSAGE_BUDGET, "{}", message.len());
    let fields = error.fields();
    assert!(
        fields.iter().all(|(_, value)| value.len() < 200),
        "{fields:?}"
    );
    assert!(
        fields.contains(&("position", "2".to_string())),
        "{fields:?}"
    );
    assert!(fields.iter().all(|(key, _)| *key != "line"), "{fields:?}");
    assert!(!output.exists());
}

#[test]
fn an_overlong_cell_of_a_delimited_input_names_its_file_line_and_position() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.csv",
        format!("id,notes\n1,fine\n\n2,{}\n", "x".repeat(40_000)),
    );
    let error = overlong_cell(&input, CsvOptions::default());
    let message = error.to_string();
    assert!(
        message.contains("holds 40,000 characters on line 4."),
        "{message}"
    );
    assert!(!message.contains("record"), "{message}");
    let fields = error.fields();
    for field in [("position", "2"), ("row", "2"), ("line", "4")] {
        assert!(
            fields.contains(&(field.0, field.1.to_string())),
            "{fields:?}"
        );
    }
}

#[test]
fn an_overlong_cell_of_a_headerless_delimited_input_names_its_file_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.csv",
        format!("1,fine\n\n2,{}\n", "x".repeat(40_000)),
    );
    let csv = CsvOptions {
        has_header: false,
        ..Default::default()
    };
    let message = overlong_cell(&input, csv).to_string();
    assert!(
        message.contains("holds 40,000 characters on line 3."),
        "{message}"
    );
}

#[test]
fn an_overlong_cell_of_a_fixed_width_input_keeps_its_record_wording() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.txt",
        format!("ab\n1f\n2{}\n", "x".repeat(40_000)),
    );
    let csv = CsvOptions {
        fixed_widths: Some(std::sync::Arc::new(FixedWidths::parse("1,40000").unwrap())),
        ..Default::default()
    };
    let error = overlong_cell(&input, csv);
    let message = error.to_string();
    assert!(
        message.contains("holds 40,000 characters in record 2."),
        "{message}"
    );
    assert!(
        error.fields().iter().all(|(key, _)| *key != "line"),
        "{:?}",
        error.fields()
    );
}

#[test]
fn an_overlong_cell_of_a_jsonl_input_keeps_its_record_wording() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "in.jsonl",
        format!(
            "{{\"a\":\"fine\"}}\n\n{{\"a\":\"{}\"}}\n",
            "x".repeat(40_000)
        ),
    );
    let message = overlong_cell(&input, CsvOptions::default()).to_string();
    assert!(
        message.contains("holds 40,000 characters in record 2."),
        "{message}"
    );
}

fn overlong_cell(input: &Path, csv: CsvOptions) -> iqleb_core::IqlebError {
    let output = input.with_extension("xlsx");
    let options = ConvertOptions {
        csv,
        ..options(OutputFormat::Xlsx)
    };
    let error = convert(input, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "excel-cell-length", "{error}");
    assert!(!output.exists());
    error
}

#[test]
fn a_repeated_overlong_column_name_is_bounded_in_message_and_fields() {
    let dir = tempfile::tempdir().unwrap();
    let name = "d".repeat(LONG_NAME_CHARS);
    let input = write_file(dir.path(), "in.csv", format!("{name},{name}\n1,2\n"));
    let output = dir.path().join("out.tsv");
    let error = convert(&input, &output, &options(OutputFormat::Tsv), |_| {}).unwrap_err();
    assert_eq!(error.kind(), "duplicate-column");
    assert!(
        error.to_string().len() < MESSAGE_BUDGET,
        "{}",
        error.to_string().len()
    );
    assert!(error.fields().iter().all(|(_, value)| value.len() < 200));
}

fn duplicate_error(name: &str) -> iqleb_core::IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.csv", format!("{name},{name}\n1,2\n"));
    let output = dir.path().join("out.tsv");
    convert(&input, &output, &options(OutputFormat::Tsv), |_| {}).unwrap_err()
}

#[test]
fn a_column_name_of_exactly_the_cap_is_echoed_whole() {
    for ch in ['d', 'é', '😀'] {
        let name = ch.to_string().repeat(40);
        let error = duplicate_error(&name);
        assert!(error.to_string().contains(&format!("'{name}'")), "{error}");
        assert!(!error.to_string().contains('…'), "{error}");
        assert_eq!(error.fields(), vec![("name", name)]);
    }
}

#[test]
fn a_column_name_one_past_the_cap_is_cut_to_forty_characters_and_an_ellipsis() {
    for ch in ['d', 'é', '😀'] {
        let name = ch.to_string().repeat(41);
        let shown = format!("{}…", ch.to_string().repeat(40));
        let error = duplicate_error(&name);
        assert!(error.to_string().contains(&format!("'{shown}'")), "{error}");
        assert_eq!(error.fields(), vec![("name", shown)]);
    }
}
