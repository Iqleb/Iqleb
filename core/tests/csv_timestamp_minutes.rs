use crate::common::options::options_for;
use crate::common::unqueued::convert;
use crate::common::{inspect, write_file};
use iqleb_core::{ConvertOptions, CsvOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_000;

pub(crate) fn at_type(path: &Path) -> String {
    inspect(path)
        .columns
        .iter()
        .find(|c| c.name == "at")
        .expect("at column")
        .ui_type
        .to_string()
}

fn jsonl_at(input: &Path, csv: CsvOptions) -> (Vec<String>, usize) {
    let output = input.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv,
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {}).unwrap();
    let values = std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            row["at"].as_str().unwrap_or("null").to_owned()
        })
        .collect();
    (values, report.notes.len())
}

fn column(head: &[&str], filler: &str, tail: &[&str]) -> String {
    let mut text = String::from("id,at\n");
    for (i, value) in head.iter().enumerate() {
        writeln!(text, "{i},{value}").unwrap();
    }
    for i in 0..SAMPLE {
        writeln!(text, "{i},{filler}").unwrap();
    }
    for (i, value) in tail.iter().enumerate() {
        writeln!(text, "{i},{value}").unwrap();
    }
    text
}

#[test]
fn minutes_with_a_space_or_t_type_as_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        (
            "space.csv",
            "id,at\n1,2024-01-31 13:45\n2,2024-02-01 00:00\n3,2024-02-02 09:30\n",
        ),
        (
            "t.csv",
            "id,at\n1,2024-01-31T13:45\n2,2024-02-01T00:00\n3,2024-02-02T09:30\n",
        ),
    ] {
        let input = write_file(dir.path(), name, text);
        assert_eq!(at_type(&input), "timestamp", "{name}");
        let (values, notes) = jsonl_at(&input, CsvOptions::default());
        assert_eq!(
            values,
            [
                "2024-01-31T13:45:00",
                "2024-02-01T00:00:00",
                "2024-02-02T09:30:00"
            ],
            "{name}"
        );
        assert_eq!(notes, 0, "{name}");
        let parquet = dir.path().join(format!("{name}.parquet"));
        let options = options_for(OutputFormat::Parquet);
        convert(&input, &parquet, &options, |_| {}).unwrap();
        assert_eq!(at_type(&parquet), "timestamp", "{name}");
    }
}

#[test]
fn nonexistent_minute_times_keep_the_column_text() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        "2024-01-31 24:00",
        "2024-01-31 13:60",
        "2024-01-31 24:61",
        "2024-02-30 10:00",
        "2024-01-31T24:00",
    ] {
        let input = write_file(
            dir.path(),
            "bad.csv",
            format!("id,at\n1,2024-01-31 13:45\n2,{bad}\n"),
        );
        assert_eq!(at_type(&input), "string", "{bad}");
        let (values, _) = jsonl_at(&input, CsvOptions::default());
        assert_eq!(values, ["2024-01-31 13:45", bad]);
    }
}

#[test]
fn minutes_and_seconds_in_one_column_are_one_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    let small = write_file(
        dir.path(),
        "small.csv",
        "id,at\n1,2024-01-31 13:45\n2,2024-01-31T13:45:30\n3,\n",
    );
    assert_eq!(at_type(&small), "timestamp");
    let (values, notes) = jsonl_at(&small, CsvOptions::default());
    assert_eq!(values[..2], ["2024-01-31T13:45:00", "2024-01-31T13:45:30"]);
    assert_eq!(notes, 0);

    for (name, head, filler, tail) in [
        (
            "minutes_first.csv",
            vec!["2024-01-31 13:45"],
            "2024-01-31 13:45:30",
            vec![],
        ),
        (
            "minutes_late.csv",
            vec![],
            "2024-01-31 13:45:30",
            vec!["2024-01-31 13:45", "2024-01-31T13:46"],
        ),
        (
            "seconds_late.csv",
            vec![],
            "2024-01-31 13:45",
            vec!["2024-01-31 13:45:30"],
        ),
    ] {
        let input = write_file(dir.path(), name, column(&head, filler, &tail));
        assert_eq!(at_type(&input), "timestamp", "{name}");
        let (values, notes) = jsonl_at(&input, CsvOptions::default());
        assert_eq!(notes, 0, "{name}");
        assert!(
            values.iter().all(|v| v.len() == 19 && v.contains('T')),
            "{name}"
        );
    }
}

#[test]
fn a_minutes_cell_after_the_sample_stays_a_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "late.csv",
        column(&[], "2024-01-31 13:45:00", &["2024-02-01 00:00"]),
    );
    assert_eq!(at_type(&input), "timestamp");
    let (values, notes) = jsonl_at(&input, CsvOptions::default());
    assert_eq!(notes, 0);
    assert_eq!(values.last().unwrap(), "2024-02-01T00:00:00");
}

#[test]
fn a_nonexistent_minutes_cell_after_the_sample_widens_the_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "late_bad.csv",
        column(&[], "2024-01-31 13:45", &["2024-01-31 24:00"]),
    );
    let (values, notes) = jsonl_at(&input, CsvOptions::default());
    assert_eq!(notes, 1);
    assert_eq!(values.last().unwrap(), "2024-01-31 24:00");
    assert_eq!(values[0], "2024-01-31 13:45");
}

#[test]
fn a_fraction_or_zone_after_the_minutes_keeps_the_column_text() {
    let dir = tempfile::tempdir().unwrap();
    for suffix in [".5", "Z", "+02:00", "-00:00", " UTC", ":"] {
        let value = format!("2024-01-31 13:45{suffix}");
        let input = write_file(
            dir.path(),
            "suffix.csv",
            format!("id,at\n1,2024-01-31 13:45\n2,{value}\n"),
        );
        assert_eq!(at_type(&input), "string", "{value}");
        let (values, _) = jsonl_at(&input, CsvOptions::default());
        assert_eq!(values, ["2024-01-31 13:45", value.as_str()]);
    }
}

#[test]
fn all_strings_keeps_the_minutes_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "m.csv",
        "id,at\n1,2024-01-31 13:45\n2,2024-01-31T13:46\n",
    );
    let csv = CsvOptions {
        all_strings: true,
        ..Default::default()
    };
    let (values, _) = jsonl_at(&input, csv);
    assert_eq!(values, ["2024-01-31 13:45", "2024-01-31T13:46"]);
}

#[test]
fn a_file_over_the_split_threshold_types_minutes_like_a_small_one() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9 * 1024 * 1024 / 20;
    let mut text = String::from("id,at\n1,2024-01-31 13:45\n");
    for i in 0..rows {
        writeln!(text, "{i},2024-01-31 13:45:30").unwrap();
    }
    let input = write_file(dir.path(), "big.csv", text);
    assert!(std::fs::metadata(&input).unwrap().len() >= 8 * 1024 * 1024);
    assert_eq!(at_type(&input), "timestamp");
    let (values, notes) = jsonl_at(&input, CsvOptions::default());
    assert_eq!(notes, 0);
    assert_eq!(values[0], "2024-01-31T13:45:00");
}
