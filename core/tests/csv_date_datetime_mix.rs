use crate::common::options::options_for;
use crate::common::{inspect, write_file};
use iqleb_core::{convert, convert_to_writer, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_000;

const DATE_TIMES: [&str; 16] = [
    "2020-01-01T10:00:00",
    "2020-01-01 10:00:00",
    "2020-01-01 10:00",
    "2020-01-01 10:00:00.5",
    "2020-01-01T10:00:00.123456",
    "2020-01-01 10:00:00Z",
    "2020-01-01 10:00:00z",
    "2020-01-01 10:00:00+00:00",
    "2020-01-01 10:00:00-00:00",
    "2020-01-01 10:00:00+00",
    "2020-01-01 10:00:00+0000",
    "1900-01-01 00:00:00",
    "1969-12-31 23:59:59.999999",
    "1970-01-01 00:00:00",
    "2020-12-31 23:59:59.999999",
    "2020-02-29 23:59:59",
];

fn column_type(path: &Path) -> String {
    inspect(path)
        .columns
        .iter()
        .find(|c| c.name == "d")
        .expect("d column")
        .ui_type
        .to_string()
}

fn texts(output: &str) -> Vec<String> {
    output
        .lines()
        .map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            row["d"].as_str().unwrap_or("null").to_owned()
        })
        .collect()
}

fn jsonl_file(input: &Path) -> (Vec<String>, usize) {
    let output = input.with_extension("jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(input, &output, &options, |_| {}).unwrap();
    (
        texts(&std::fs::read_to_string(output).unwrap()),
        report.notes.len(),
    )
}

fn jsonl_stdout(input: &Path) -> Vec<String> {
    let options = options_for(OutputFormat::Jsonl);
    let mut out = Vec::new();
    convert_to_writer(input, &options, &mut out, |_| {}).unwrap();
    texts(&String::from_utf8(out).unwrap())
}

fn midnight(date: &str) -> String {
    format!("{date}T00:00:00")
}

fn canonical(value: &str) -> String {
    let (date, time) = value.split_at(10);
    if time.is_empty() {
        return midnight(date);
    }
    let time = time[1..].to_owned();
    let time = if time.len() == 5 {
        format!("{time}:00")
    } else {
        time
    };
    let time = time.trim_end_matches(['Z', 'z']);
    let time = time.strip_suffix("+00:00").unwrap_or(time);
    let time = time.strip_suffix("-00:00").unwrap_or(time);
    let time = time.strip_suffix("+0000").unwrap_or(time);
    let time = time.strip_suffix("+00").unwrap_or(time);
    let time = match time.split_once('.') {
        Some((clock, fraction)) => format!("{clock}.{fraction:0<3}"),
        None => time.to_owned(),
    };
    format!("{date}T{time}")
}

fn repeated(head: &str, filler: &str, rows: usize, tail: &str) -> String {
    let mut text = String::from("d\n");
    if !head.is_empty() {
        writeln!(text, "{head}").unwrap();
    }
    for _ in 0..rows {
        writeln!(text, "{filler}").unwrap();
    }
    if !tail.is_empty() {
        writeln!(text, "{tail}").unwrap();
    }
    text
}

#[test]
fn dates_and_date_times_in_either_order_are_one_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    let expected = [
        midnight("2024-01-01"),
        midnight("2024-01-02"),
        "2024-01-03T10:00:00".to_owned(),
    ];
    for (name, text, order) in [
        (
            "mix1.csv",
            "id,d\n1,2024-01-01\n2,2024-01-02\n3,2024-01-03 10:00:00\n",
            [0, 1, 2],
        ),
        (
            "mix2.csv",
            "id,d\n1,2024-01-03 10:00:00\n2,2024-01-01\n3,2024-01-02\n",
            [2, 0, 1],
        ),
    ] {
        let input = write_file(dir.path(), name, text);
        let want: Vec<String> = order.iter().map(|&i| expected[i].clone()).collect();
        assert_eq!(column_type(&input), "timestamp", "{name}");
        let (values, notes) = jsonl_file(&input);
        assert_eq!((values, notes), (want.clone(), 0), "{name}");
        assert_eq!(jsonl_stdout(&input), want, "{name}");
        for to in [OutputFormat::Parquet, OutputFormat::Arrow] {
            let output = dir.path().join(format!("{name}.{}", to.extension()));
            let options = options_for(to);
            let report = convert(&input, &output, &options, |_| {}).unwrap();
            assert!(report.notes.is_empty(), "{name} {to:?}");
            assert_eq!(column_type(&output), "timestamp", "{name} {to:?}");
        }
        let tsv = dir.path().join(format!("{name}.tsv"));
        let options = options_for(OutputFormat::Tsv);
        let report = convert(&input, &tsv, &options, |_| {}).unwrap();
        assert!(report.notes.is_empty(), "{name}");
        let cells: Vec<String> = std::fs::read_to_string(tsv)
            .unwrap()
            .lines()
            .skip(1)
            .map(|line| line.split('\t').nth(1).unwrap().to_owned())
            .collect();
        assert_eq!(cells, want, "{name}");
    }
}

#[test]
fn every_date_and_date_time_pairing_is_a_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    for extra in DATE_TIMES {
        let dates_first = write_file(
            dir.path(),
            "dates_first.csv",
            format!("d\n2020-01-01\n2020-01-02\n2020-01-03\n{extra}\n"),
        );
        let extra_first = write_file(
            dir.path(),
            "extra_first.csv",
            format!("d\n{extra}\n2020-01-01\n2020-01-02\n2020-01-03\n"),
        );
        let dates = [
            midnight("2020-01-01"),
            midnight("2020-01-02"),
            midnight("2020-01-03"),
        ];
        let mut first: Vec<String> = dates.to_vec();
        first.push(canonical(extra));
        let mut last = vec![canonical(extra)];
        last.extend(dates);
        for (input, want) in [(&dates_first, first), (&extra_first, last)] {
            assert_eq!(column_type(input), "timestamp", "{extra}");
            let (values, notes) = jsonl_file(input);
            let utc = usize::from(extra[10..].contains(['Z', 'z', '+', '-']));
            assert_eq!((values, notes), (want.clone(), utc), "{extra}");
            assert_eq!(jsonl_stdout(input), want, "{extra}");
        }
    }
}

#[test]
fn a_date_beside_date_times_is_midnight() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "ts_first.csv",
        "d\n2020-01-01 10:00:00\n2020-01-02 11:00:00\n2020-02-29\n",
    );
    assert_eq!(column_type(&input), "timestamp");
    let (values, notes) = jsonl_file(&input);
    assert_eq!(notes, 0);
    assert_eq!(values[2], "2020-02-29T00:00:00");
    assert_eq!(jsonl_stdout(&input), values);
}

#[test]
fn an_impossible_date_keeps_the_column_text() {
    let dir = tempfile::tempdir().unwrap();
    for bad in ["2020-02-30", "2021-02-29", "0000-00-00"] {
        let input = write_file(
            dir.path(),
            "bad.csv",
            format!("d\n2020-01-01 10:00:00\n{bad}\n"),
        );
        assert_eq!(column_type(&input), "string", "{bad}");
        let (values, notes) = jsonl_file(&input);
        assert_eq!(values, ["2020-01-01 10:00:00", bad], "{bad}");
        assert_eq!(notes, 0, "{bad}");
    }
}

#[test]
fn a_date_after_the_sample_joins_a_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "late_date.csv",
        repeated("", "2020-01-01 10:00:00", SAMPLE, "2020-01-02"),
    );
    assert_eq!(column_type(&input), "timestamp");
    let (values, notes) = jsonl_file(&input);
    assert_eq!(notes, 0);
    assert_eq!(values.last().unwrap(), "2020-01-02T00:00:00");
    assert_eq!(jsonl_stdout(&input).last().unwrap(), "2020-01-02T00:00:00");
}

#[test]
fn a_date_time_after_the_sample_of_dates_widens_the_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "late_timestamp.csv",
        repeated("", "2020-01-01", SAMPLE, "2020-01-02 10:00:00"),
    );
    let (values, notes) = jsonl_file(&input);
    assert_eq!(notes, 1);
    assert_eq!(values.first().unwrap(), "2020-01-01");
    assert_eq!(values.last().unwrap(), "2020-01-02 10:00:00");
}

#[test]
fn a_small_mix_never_reports_the_sample_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "small.csv",
        repeated("2020-01-01 10:00:00", "2020-01-01", SAMPLE - 1, ""),
    );
    let (_, notes) = jsonl_file(&input);
    assert_eq!(notes, 0);
}

#[test]
fn a_file_over_the_split_threshold_types_a_mix_like_a_small_one() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 9 * 1024 * 1024 / 12;
    for (name, head, filler) in [
        ("big_dates.csv", "2020-01-01 10:00:00", "2020-01-02"),
        ("big_timestamps.csv", "2020-01-01", "2020-01-02 10:00:00"),
    ] {
        let input = write_file(dir.path(), name, repeated(head, filler, rows, ""));
        assert!(std::fs::metadata(&input).unwrap().len() >= 8 * 1024 * 1024);
        assert_eq!(column_type(&input), "timestamp", "{name}");
        let (values, notes) = jsonl_file(&input);
        assert_eq!(notes, 0, "{name}");
        assert_eq!(values[0], canonical(head), "{name}");
        assert_eq!(values.len(), rows + 1);
    }
}
