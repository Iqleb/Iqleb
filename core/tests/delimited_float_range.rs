use crate::common;
use crate::common::options::options_for;

use common::{convert_to, inspect, schema_of, write_file};
use iqleb_core::{convert, OutputFormat};
use std::path::Path;

const LITERALS: [&str; 5] = ["1e309", "-1e309", "1e-400", "-1e-400", "1.5"];

fn payload(separator: char, values: &[&str]) -> String {
    let mut text = format!("id{separator}value\n");
    for (i, value) in values.iter().enumerate() {
        text.push_str(&format!("{}{separator}{value}\n", i + 1));
    }
    text
}

fn jsonl_text(input: &Path) -> String {
    std::fs::read_to_string(convert_to(input, OutputFormat::Jsonl)).unwrap()
}

fn expected_jsonl(values: &[&str]) -> String {
    values
        .iter()
        .enumerate()
        .map(|(i, value)| format!("{{\"id\":{},\"value\":\"{value}\"}}\n", i + 1))
        .collect()
}

#[test]
fn out_of_range_literals_stay_text_in_every_delimited_format_and_output() {
    let dir = tempfile::tempdir().unwrap();
    for (name, separator) in [
        ("finite.csv", ','),
        ("finite.tsv", '\t'),
        ("finite.psv", '|'),
    ] {
        let input = write_file(dir.path(), name, payload(separator, &LITERALS));
        assert_eq!(jsonl_text(&input), expected_jsonl(&LITERALS), "{name}");
        for to in [OutputFormat::Parquet, OutputFormat::Arrow] {
            let info = inspect(&convert_to(&input, to));
            assert_eq!(
                schema_of(&info),
                vec![
                    ("id".into(), "integer".into()),
                    ("value".into(), "string".into())
                ],
                "{name}"
            );
            let sample: Vec<_> = info
                .sample
                .iter()
                .map(|row| row[1].clone().unwrap())
                .collect();
            assert_eq!(sample, LITERALS, "{name}");
        }
    }
}

#[test]
fn a_single_out_of_range_value_keeps_its_literal() {
    let dir = tempfile::tempdir().unwrap();
    for value in [
        "1e309",
        "-1e309",
        "1e-400",
        "-1e-400",
        "+1E400",
        "0.000001e-400",
    ] {
        let input = write_file(dir.path(), "one.csv", format!("value\n{value}\n"));
        assert_eq!(
            jsonl_text(&input),
            format!("{{\"value\":\"{value}\"}}\n"),
            "{value}"
        );
    }
}

#[test]
fn out_of_range_values_after_the_sample_widen_the_column_to_text() {
    let dir = tempfile::tempdir().unwrap();
    for late in ["1e309", "-1e309", "1e-400", "-1e-400"] {
        let mut text = String::from("value\n");
        for _ in 0..10_001 {
            text.push_str("1.5\n");
        }
        text.push_str(late);
        text.push('\n');
        let input = write_file(dir.path(), "late.csv", text);
        let output = dir.path().join("late.jsonl");
        let options = options_for(OutputFormat::Jsonl);
        let report = convert(&input, &output, &options, |_| {}).unwrap();
        assert_eq!(report.rows, 10_002);
        assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
        let lines: Vec<String> = std::fs::read_to_string(&output)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(lines.len(), 10_002);
        assert_eq!(lines[0], "{\"value\":\"1.5\"}");
        assert_eq!(lines[10_001], format!("{{\"value\":\"{late}\"}}"));
    }
}

#[test]
fn out_of_range_values_in_a_file_large_enough_for_parallel_decoding_stay_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("value\n");
    while text.len() < 9 * 1024 * 1024 {
        text.push_str("1.500000000000000\n");
    }
    let rows = text.lines().count() - 1 + 2;
    text.push_str("1e309\n1e-400\n");
    let input = write_file(dir.path(), "big.csv", text);
    let output = dir.path().join("big.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.rows as usize, rows);
    let written = std::fs::read_to_string(&output).unwrap();
    assert!(written.ends_with("{\"value\":\"1e309\"}\n{\"value\":\"1e-400\"}\n"));
    assert!(written.starts_with("{\"value\":\"1.500000000000000\"}\n"));
}

#[test]
fn special_zero_subnormal_and_extreme_in_range_values_stay_numeric() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "controls.csv",
        "value\nNaN\ninf\n-inf\n0\n-0.0\n0e999\n0.000e-400\n5e-324\n1e-323\n1.7976931348623157e308\n-1.7976931348623157e308\n1e308\n",
    );
    assert_eq!(
        schema_of(&inspect(&convert_to(&input, OutputFormat::Parquet))),
        vec![("value".into(), "float".into())]
    );
    let text = jsonl_text(&input);
    assert!(text.contains("5e-324"), "{text}");
    assert!(text.contains("1.7976931348623157e+308"), "{text}");
}
