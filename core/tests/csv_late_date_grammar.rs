use crate::common::options::options_for;
use crate::common::unqueued::convert;
use crate::common::{inspect, write_file};
use iqleb_core::OutputFormat;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const SAMPLE: usize = 10_000;

const BAD_DATES: [&str; 8] = [
    "24-01-01",
    "2024-1-1",
    "2024-01-1",
    "+2024-01-01",
    "-2024-01-01",
    " 2024-01-01",
    "2024-01-01 ",
    "+02024-01-01",
];

const BAD_TIMESTAMPS: [&str; 5] = [
    "2024-03-15t12:34:56",
    "2024-03-15 123456",
    " 2024-03-15 12:34:56",
    "2024-3-15 12:34:56",
    "2024-03-15T12:34:56.",
];

fn column(head: &str, rows: usize, tail: &[&str]) -> String {
    let mut text = String::from("d\n");
    for _ in 0..rows {
        writeln!(text, "{head}").unwrap();
    }
    for value in tail {
        writeln!(text, "{value}").unwrap();
    }
    text
}

fn last_row(input: &Path) -> (serde_json::Value, usize, String) {
    let output = input.with_extension("jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(input, &output, &options, |_| {}).unwrap();
    let text = std::fs::read_to_string(&output).unwrap();
    let last = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    (
        last,
        report.notes.len(),
        text.lines().next().unwrap().to_owned(),
    )
}

fn assert_widens(dir: &Path, head: &str, value: &str, rows: usize) -> PathBuf {
    let input = write_file(dir, "late.csv", column(head, rows, &[value]));
    let (last, notes, first) = last_row(&input);
    assert_eq!(last["d"], value, "{value:?}");
    assert_eq!(notes, 1, "{value:?}");
    assert_eq!(first, format!("{{\"d\":\"{head}\"}}"), "{value:?}");
    input
}

#[test]
fn a_non_iso_date_after_the_sample_widens_the_column_to_text() {
    let dir = tempfile::tempdir().unwrap();
    for value in BAD_DATES {
        let input = assert_widens(dir.path(), "2024-01-01", value, SAMPLE);
        assert_eq!(inspect(&input).columns[0].ui_type.to_string(), "string");
    }
}

#[test]
fn a_non_iso_timestamp_after_the_sample_widens_the_column_to_text() {
    let dir = tempfile::tempdir().unwrap();
    for value in BAD_TIMESTAMPS {
        let input = assert_widens(dir.path(), "2024-03-15 12:34:56", value, SAMPLE);
        assert_eq!(inspect(&input).columns[0].ui_type.to_string(), "string");
    }
}

#[test]
fn a_file_over_the_split_threshold_widens_on_a_late_non_iso_date() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9 * 1024 * 1024 / 11;
    for value in ["24-01-01", "2024-1-1", "+2024-01-01", " 2024-01-01"] {
        assert_widens(dir.path(), "2024-01-01", value, rows);
    }
}

#[test]
fn the_same_cells_in_the_sample_agree_with_the_late_path() {
    let dir = tempfile::tempdir().unwrap();
    for value in BAD_DATES {
        let input = write_file(dir.path(), "early.csv", format!("d\n2024-01-01\n{value}\n"));
        assert_eq!(
            inspect(&input).columns[0].ui_type.to_string(),
            "string",
            "{value:?}"
        );
    }
}

#[test]
fn iso_dates_and_timestamps_after_the_sample_stay_typed() {
    let dir = tempfile::tempdir().unwrap();
    for (head, tail) in [
        ("2024-01-01", ["2024-02-29", "0001-01-01", "9999-12-31"]),
        (
            "2024-03-15 12:34:56",
            [
                "2024-03-15T12:34:56",
                "2024-03-15 12:34:56.123456",
                "2024-03-15T12:34:56Z",
            ],
        ),
    ] {
        let input = write_file(dir.path(), "iso.csv", column(head, SAMPLE, &tail));
        let (_, notes, _) = last_row(&input);
        let utc = tail.iter().any(|value| value.ends_with('Z'));
        assert_eq!(notes, usize::from(utc), "{head}");
        assert_ne!(
            inspect(&input).columns[0].ui_type.to_string(),
            "string",
            "{head}"
        );
    }
}

const OUT_OF_RANGE_YEARS: [&str; 3] = ["0000-01-01", "0000-02-29", "0000-12-31"];

#[test]
fn a_year_zero_date_in_the_sample_keeps_the_column_text() {
    let dir = tempfile::tempdir().unwrap();
    for value in OUT_OF_RANGE_YEARS {
        for body in [
            format!("d\n{value}\n2024-01-01\n"),
            format!("d\n2024-01-01\n{value}\n2024-01-02\n"),
        ] {
            let input = write_file(dir.path(), "zero.csv", body);
            assert_eq!(
                inspect(&input).columns[0].ui_type.to_string(),
                "string",
                "{value}"
            );
            let (_, notes, _) = last_row(&input);
            assert_eq!(notes, 0, "{value}");
            let text = std::fs::read_to_string(input.with_extension("jsonl")).unwrap();
            assert!(text.contains(&format!("\"{value}\"")), "{value}");
        }
    }
}

#[test]
fn a_year_zero_date_after_the_sample_widens_the_column_to_text() {
    let dir = tempfile::tempdir().unwrap();
    for value in OUT_OF_RANGE_YEARS {
        assert_widens(dir.path(), "2024-01-01", value, SAMPLE);
    }
}

#[test]
fn a_file_over_the_split_threshold_widens_on_a_late_year_zero_date() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9 * 1024 * 1024 / 11;
    assert_widens(dir.path(), "2024-01-01", "0000-01-01", rows);
}

#[test]
fn the_first_and_last_representable_years_stay_dates() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "edge.csv", "d\n0001-01-01\n9999-12-31\n");
    assert_eq!(inspect(&input).columns[0].ui_type.to_string(), "date");
    let (_, notes, _) = last_row(&input);
    assert_eq!(notes, 0);
}

#[test]
fn five_digit_and_signed_years_keep_the_column_text() {
    let dir = tempfile::tempdir().unwrap();
    for value in ["10000-01-01", "-001-01-01"] {
        let input = write_file(dir.path(), "wide.csv", format!("d\n2024-01-01\n{value}\n"));
        assert_eq!(
            inspect(&input).columns[0].ui_type.to_string(),
            "string",
            "{value}"
        );
    }
}
