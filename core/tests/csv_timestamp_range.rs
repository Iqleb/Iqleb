use crate::common::options::options_for;
use crate::common::write_file;
use crate::csv_timestamp_minutes::at_type;
use arrow::datatypes::{DataType, TimeUnit};
use iqleb_core::{convert, ConvertOptions, CsvOptions, OutputFormat};
use std::fmt::Write as _;
use std::path::Path;

const SAMPLE: usize = 10_000;

const OUT_OF_NANOSECOND_RANGE: [(&str, &str); 14] = [
    ("1677-09-21T00:12:43.145224", "1677-09-21T00:12:43.145224"),
    ("1677-09-21T00:12:43.145223", "1677-09-21T00:12:43.145223"),
    ("1677-09-21T00:00:00", "1677-09-21T00:00:00"),
    ("1600-01-01T00:00:00", "1600-01-01T00:00:00"),
    ("0001-01-01T00:00:00", "0001-01-01T00:00:00"),
    ("0001-01-01 00:00:00Z", "0001-01-01T00:00:00"),
    ("2262-04-11T23:47:16.854775", "2262-04-11T23:47:16.854775"),
    ("2262-04-11T23:47:16.854776", "2262-04-11T23:47:16.854776"),
    ("2262-04-12T00:00:00", "2262-04-12T00:00:00"),
    ("2300-01-01 00:00:00", "2300-01-01T00:00:00"),
    ("2300-01-01 00:00", "2300-01-01T00:00:00"),
    ("9999-01-01T00:00:00.000001", "9999-01-01T00:00:00.000001"),
    ("9999-12-31T23:59:59.999999", "9999-12-31T23:59:59.999999"),
    ("9999-12-31T23:59:59+00:00", "9999-12-31T23:59:59"),
];

fn convert_with(
    input: &Path,
    to: OutputFormat,
    csv: CsvOptions,
) -> (std::path::PathBuf, Vec<String>) {
    let output = input.with_extension(to.extension());
    let options = ConvertOptions {
        to,
        csv,
        ..Default::default()
    };
    let report = convert(input, &output, &options, |_| {}).unwrap();
    (output, report.notes)
}

fn jsonl_at(input: &Path) -> (Vec<String>, Vec<String>) {
    let (output, notes) = convert_with(input, OutputFormat::Jsonl, CsvOptions::default());
    let values = std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            row["at"].as_str().unwrap_or("null").to_owned()
        })
        .collect();
    (values, notes)
}

fn late(filler: &str, tail: &[&str]) -> String {
    let mut text = String::from("id,at\n");
    for i in 0..SAMPLE {
        writeln!(text, "{i},{filler}").unwrap();
    }
    for (i, value) in tail.iter().enumerate() {
        writeln!(text, "{},{value}", SAMPLE + i).unwrap();
    }
    text
}

fn arrow_unit(path: &Path) -> DataType {
    let file = std::fs::File::open(path).unwrap();
    let reader = arrow::ipc::reader::FileReader::try_new(file, None).unwrap();
    reader
        .schema()
        .field_with_name("at")
        .unwrap()
        .data_type()
        .clone()
}

#[test]
fn a_timestamp_outside_the_nanosecond_range_types_the_column_as_a_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    for (value, expected) in OUT_OF_NANOSECOND_RANGE {
        for (name, text) in [
            (
                "after.csv",
                format!("id,at\n1,2024-01-01T00:00:00\n2,{value}\n"),
            ),
            (
                "first.csv",
                format!("id,at\n1,{value}\n2,2024-01-01T00:00:00\n"),
            ),
            ("only.csv", format!("id,at\n1,{value}\n")),
        ] {
            let input = write_file(dir.path(), name, text);
            assert_eq!(at_type(&input), "timestamp", "{value} {name}");
            let (values, notes) = jsonl_at(&input);
            let dropped = value.ends_with('Z') || value.ends_with("+00:00");
            assert_eq!(
                notes
                    .iter()
                    .map(|n| n.contains("UTC marker"))
                    .collect::<Vec<_>>(),
                if dropped { vec![true] } else { vec![] },
                "{value} {name}: {notes:?}"
            );
            assert!(
                values.contains(&expected.to_owned()),
                "{value} {name}: {values:?}"
            );
        }
    }
}

#[test]
fn a_date_beside_a_timestamp_outside_the_nanosecond_range_is_one_timestamp_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "mix.csv",
        "id,at\n1,0001-01-01\n2,9999-12-31T23:59:59.999999\n3,2024-01-01\n",
    );
    assert_eq!(at_type(&input), "timestamp");
    let (values, notes) = jsonl_at(&input);
    assert!(notes.is_empty());
    assert_eq!(
        values,
        [
            "0001-01-01T00:00:00",
            "9999-12-31T23:59:59.999999",
            "2024-01-01T00:00:00"
        ]
    );
}

#[test]
fn parquet_and_arrow_keep_microsecond_values_outside_the_nanosecond_range() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "edge.csv",
        "id,at\n1,0001-01-01T00:00:00\n2,9999-12-31T23:59:59.999999\n3,2024-01-01T00:00:00\n",
    );
    let (parquet, _) = convert_with(&input, OutputFormat::Parquet, CsvOptions::default());
    let (arrow, _) = convert_with(&input, OutputFormat::Arrow, CsvOptions::default());
    assert_eq!(at_type(&parquet), "timestamp");
    assert_eq!(at_type(&arrow), "timestamp");
    assert_eq!(
        arrow_unit(&arrow),
        DataType::Timestamp(TimeUnit::Microsecond, None)
    );
    let expected = jsonl_at(&input).0;
    assert_eq!(jsonl_at(&parquet).0, expected);
    assert_eq!(jsonl_at(&arrow).0, expected);
}

#[test]
fn a_late_timestamp_outside_the_nanosecond_range_stays_a_timestamp() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "late.csv",
        late(
            "2024-01-01T10:00:00",
            &["0001-01-01T00:00:00", "9999-12-31T23:59:59.999999"],
        ),
    );
    assert_eq!(at_type(&input), "timestamp");
    let (values, notes) = jsonl_at(&input);
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(values[SAMPLE], "0001-01-01T00:00:00");
    assert_eq!(values[SAMPLE + 1], "9999-12-31T23:59:59.999999");
}

#[test]
fn a_late_invalid_timestamp_widens_a_column_that_holds_wide_range_values() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        "0000-01-01T00:00:00",
        "2300-13-01T00:00:00",
        "9999-12-31T24:00:00",
    ] {
        let input = write_file(
            dir.path(),
            "late_bad.csv",
            late("9999-12-31T23:59:59", &[bad]),
        );
        let (values, notes) = jsonl_at(&input);
        assert_eq!(notes.len(), 1, "{bad}: {notes:?}");
        assert!(notes[0].contains("'at'"), "{}", notes[0]);
        assert_eq!(values[SAMPLE], bad);
        assert_eq!(values[0], "9999-12-31T23:59:59");
    }
}

#[test]
fn a_timestamp_in_year_zero_keeps_the_column_text() {
    let dir = tempfile::tempdir().unwrap();
    for bad in [
        "0000-01-01T00:00:00",
        "0000-12-31 23:59:59",
        "0000-06-01T10:30",
    ] {
        let input = write_file(
            dir.path(),
            "zero.csv",
            format!("id,at\n1,2024-01-01T00:00:00\n2,{bad}\n"),
        );
        assert_eq!(at_type(&input), "string", "{bad}");
        let (values, notes) = jsonl_at(&input);
        assert!(notes.is_empty());
        assert_eq!(values[1], bad);
    }
}

#[test]
fn all_strings_keeps_the_wide_range_text() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "s.csv", "id,at\n1,9999-12-31 23:59:59\n");
    let (output, _) = convert_with(
        &input,
        OutputFormat::Jsonl,
        CsvOptions {
            all_strings: true,
            ..Default::default()
        },
    );
    let text = std::fs::read_to_string(output).unwrap();
    assert!(text.contains("9999-12-31 23:59:59"), "{text}");
}

#[test]
fn xlsx_still_refuses_a_timestamp_before_1900() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "x.csv", "id,at\n1,1600-01-01T00:00:00\n");
    let options = options_for(OutputFormat::Xlsx);
    let error = convert(&input, &input.with_extension("xlsx"), &options, |_| {}).unwrap_err();
    assert!(error.to_string().contains("1600-01-01"), "{error}");
}
