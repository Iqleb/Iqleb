use crate::common;
use crate::common::options::options_for;

use crate::common::unqueued::convert;
use crate::csv_timestamp_minutes::at_type;
use common::write_file;
use iqleb_core::{convert_to_writer, ConvertOptions, CsvOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const ZONED: &str = "id,at\n1,2024-01-01T10:00:00+05:00\n2,2024-01-01 10:00:00 America/New_York\n3,2024-01-01T00:00:00.123456789\n";

fn jsonl_lines(input: &Path, csv: CsvOptions) -> Vec<serde_json::Value> {
    let output = input.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn padded(head: &str, rows: usize) -> String {
    let mut text = String::from("id,at\n");
    text.push_str(head);
    for i in 0..rows {
        writeln!(text, "{i},2024-01-01 10:00:00").unwrap();
    }
    text
}

#[test]
fn zoned_and_sub_microsecond_timestamps_keep_their_original_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "at.csv", ZONED);
    let rows = jsonl_lines(&input, CsvOptions::default());
    let at: Vec<&str> = rows.iter().map(|r| r["at"].as_str().unwrap()).collect();
    assert_eq!(
        at,
        [
            "2024-01-01T10:00:00+05:00",
            "2024-01-01 10:00:00 America/New_York",
            "2024-01-01T00:00:00.123456789",
        ]
    );
    assert_eq!(at_type(&input), "string");
}

#[test]
fn naive_and_utc_timestamps_stay_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("naive.csv", "id,at\n1,2024-01-01 10:00:00\n2,2024-01-01T11:00:00.123456\n"),
        ("z.csv", "id,at\n1,2024-01-01T10:00:00Z\n2,2024-01-01T11:00:00+00:00\n3,2024-01-01T12:00:00-00:00\n"),
    ] {
        let input = write_file(dir.path(), name, text);
        assert_eq!(at_type(&input), "timestamp", "{name}");
    }
}

#[test]
fn all_strings_keeps_the_zoned_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "at.csv", ZONED);
    let csv = CsvOptions {
        all_strings: true,
        ..Default::default()
    };
    let rows = jsonl_lines(&input, csv);
    assert_eq!(rows[0]["at"], "2024-01-01T10:00:00+05:00");
}

#[test]
fn a_file_over_the_split_threshold_types_the_column_like_a_small_one() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9 * 1024 * 1024 / 22;
    let zoned = write_file(
        dir.path(),
        "zoned.csv",
        padded("1,2024-01-01T10:00:00+05:00\n", rows),
    );
    let naive = write_file(
        dir.path(),
        "naive.csv",
        padded("1,2024-01-01 09:00:00\n", rows),
    );
    assert!(std::fs::metadata(&zoned).unwrap().len() >= 8 * 1024 * 1024);
    assert_eq!(at_type(&zoned), "string");
    assert_eq!(at_type(&naive), "timestamp");
    let lines = jsonl_lines(&zoned, CsvOptions::default());
    assert_eq!(lines[0]["at"], "2024-01-01T10:00:00+05:00");
}

const SAMPLE: usize = 10_000;

const LATE_FIDELITY_VALUES: [&str; 4] = [
    "2024-01-01T10:00:00.123456789+05:00",
    "2024-01-01 10:00:00 America/New_York",
    "2024-01-01T10:00:00.1234567",
    "2024-01-01T10:00:00-03:30",
];

fn late_text(separator: char, tail: &[&str]) -> String {
    let mut text = format!("id{separator}at\n");
    for i in 1..=SAMPLE {
        writeln!(text, "{i}{separator}2024-01-01T10:00:00").unwrap();
    }
    for (i, value) in tail.iter().enumerate() {
        writeln!(text, "{}{separator}{value}", SAMPLE + 1 + i).unwrap();
    }
    text
}

#[test]
fn a_zoned_or_nanosecond_timestamp_after_the_sample_widens_the_column_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for (name, separator) in [
        ("c.csv", ','),
        ("t.tsv", '\t'),
        ("p.psv", '|'),
        ("s.txt", ';'),
    ] {
        for value in LATE_FIDELITY_VALUES {
            let input = write_file(dir.path(), name, late_text(separator, &[value]));
            let output = input.with_extension("jsonl");
            let options = options_for(OutputFormat::Jsonl);
            let report = convert(&input, &output, &options, |_| {}).unwrap();
            assert_eq!(report.rows, SAMPLE as u64 + 1, "{name} {value}");
            assert_eq!(report.notes.len(), 1, "{name} {value}: {:?}", report.notes);
            assert!(report.notes[0].contains("'at'"), "{}", report.notes[0]);
            let text = std::fs::read_to_string(&output).unwrap();
            let last: serde_json::Value =
                serde_json::from_str(text.lines().last().unwrap()).unwrap();
            assert_eq!(last["at"], value, "{name}");
            let first: serde_json::Value =
                serde_json::from_str(text.lines().next().unwrap()).unwrap();
            assert_eq!(first["at"], "2024-01-01T10:00:00", "{name}");
            assert_eq!(at_type(&input), "string", "{name} {value}");
        }
    }
}

#[test]
fn a_late_zoned_timestamp_widens_around_nulls_and_custom_dialects() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "dialect.csv",
        late_text(',', &["", "2024-01-01T10:00:00+05:00", ""])
            .replace(",2024-01-01T10:00:00\n", ",'2024-01-01T10:00:00'\n"),
    );
    let csv = CsvOptions {
        quote: Some(b'\''),
        ..Default::default()
    };
    let rows = jsonl_lines(&input, csv);
    assert_eq!(rows.len(), SAMPLE + 3);
    assert_eq!(rows[SAMPLE]["at"], serde_json::Value::Null);
    assert_eq!(rows[SAMPLE + 1]["at"], "2024-01-01T10:00:00+05:00");
    assert_eq!(rows[SAMPLE + 2]["at"], serde_json::Value::Null);
    assert_eq!(rows[0]["at"], "2024-01-01T10:00:00");
}

#[test]
fn a_late_naive_or_utc_timestamp_stays_a_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "plain.csv",
        late_text(
            ',',
            &[
                "2024-01-01T10:00:00Z",
                "2024-01-01T10:00:00+00:00",
                "2024-01-01 10:00:00.123456",
                "",
            ],
        ),
    );
    let output = input.with_extension("jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(
        report.notes[0]
            .starts_with("Dropped the UTC marker (Z or +00:00) from 2 timestamps in 'at' (2)"),
        "{:?}",
        report.notes
    );
    assert_eq!(at_type(&input), "timestamp");
}

#[test]
fn a_late_zoned_timestamp_in_a_split_file_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9 * 1024 * 1024 / 22;
    let mut text = padded("", rows);
    text.push_str("0,2024-01-01T10:00:00.123456789+05:00\n");
    let input = write_file(dir.path(), "late_split.csv", text);
    assert!(std::fs::metadata(&input).unwrap().len() >= 8 * 1024 * 1024);
    let lines = jsonl_lines(&input, CsvOptions::default());
    assert_eq!(lines.len(), rows + 1);
    assert_eq!(lines[0]["at"], "2024-01-01 10:00:00");
    assert_eq!(lines[rows]["at"], "2024-01-01T10:00:00.123456789+05:00");
}

#[test]
fn a_late_zoned_timestamp_streamed_to_a_writer_names_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "stream.csv",
        late_text(',', &["2024-01-01T10:00:00.123456789+05:00"]),
    );
    let options = options_for(OutputFormat::Jsonl);
    let err = convert_to_writer(&input, &options, std::io::sink(), |_| {}).unwrap_err();
    assert_eq!(err.kind(), "value-out-of-range", "{err}");
    let message = err.to_string();
    assert!(message.starts_with("Column 'at' "), "{message}");
    assert!(message.contains(" at line 10002"), "{message}");
}

const SECOND_SIXTY: [&str; 6] = [
    "2024-01-31 13:45:60",
    "2016-12-31 23:59:60",
    "2024-01-31T13:45:60",
    "2024-01-31 13:45:60.5",
    "2024-01-31T13:45:60Z",
    "2024-01-31T13:45:60+00:00",
];

#[test]
fn a_timestamp_with_seconds_sixty_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    for value in SECOND_SIXTY {
        let input = write_file(
            dir.path(),
            "sec60.csv",
            format!("id,at\n1,2024-01-31 13:45:30\n2,{value}\n"),
        );
        let rows = jsonl_lines(&input, CsvOptions::default());
        assert_eq!(rows[0]["at"], "2024-01-31 13:45:30", "{value}");
        assert_eq!(rows[1]["at"], value);
        assert_eq!(at_type(&input), "string", "{value}");
    }
}

#[test]
fn a_late_timestamp_with_seconds_sixty_widens_the_column_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for value in SECOND_SIXTY {
        let input = write_file(dir.path(), "late60.csv", late_text(',', &[value]));
        let output = input.with_extension("jsonl");
        let options = options_for(OutputFormat::Jsonl);
        let report = convert(&input, &output, &options, |_| {}).unwrap();
        assert_eq!(report.notes.len(), 1, "{value}: {:?}", report.notes);
        assert!(report.notes[0].contains("'at'"), "{}", report.notes[0]);
        let text = std::fs::read_to_string(&output).unwrap();
        let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
        assert_eq!(last["at"], value);
    }
}

#[test]
fn a_late_timestamp_with_seconds_sixty_in_a_split_file_keeps_its_text() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9 * 1024 * 1024 / 22;
    let mut text = padded("", rows);
    text.push_str("0,2024-01-01 00:00:60\n");
    let input = write_file(dir.path(), "late60_split.csv", text);
    assert!(std::fs::metadata(&input).unwrap().len() >= 8 * 1024 * 1024);
    let lines = jsonl_lines(&input, CsvOptions::default());
    assert_eq!(lines.len(), rows + 1);
    assert_eq!(lines[rows]["at"], "2024-01-01 00:00:60");
}

#[test]
fn timestamps_with_seconds_up_to_fifty_nine_stay_timestamps() {
    let dir = tempfile::tempdir().unwrap();
    for value in [
        "2024-01-31 13:45:59",
        "2024-01-31T13:45:59.999999",
        "2024-01-31T13:45:59Z",
        "2024-01-31 13:45:00+00:00",
    ] {
        let input = write_file(
            dir.path(),
            "sec59.csv",
            format!("id,at\n1,2024-01-31 13:45:30\n2,{value}\n"),
        );
        assert_eq!(at_type(&input), "timestamp", "{value}");
    }
}
