use super::support::*;
use crate::common;
use crate::common::options::options_for;
use common::{convert_to, schema_of};
use iqleb_core::{convert, inspect, OutputFormat};
use std::path::{Path, PathBuf};

fn ods_with_date_values(dir: &Path, name: &str, replacements: &[(&str, &str)]) -> PathBuf {
    let attributes: Vec<(String, String)> = replacements
        .iter()
        .map(|(from, to)| {
            (
                format!(r#"office:date-value="{from}""#),
                format!(r#"office:date-value="{to}""#),
            )
        })
        .collect();
    ods_with_content(dir, name, &attributes)
}

#[test]
fn ods_timezone_bearing_timestamps_normalize_to_utc() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_date_values(
        dir.path(),
        "tz_dates.ods",
        &[
            ("2024-01-15", "2024-01-15T09:00:00"),
            ("2023-06-01", "2024-02-20T18:15:30Z"),
            ("2022-11-30", "2024-03-10T23:45:00+05:30"),
        ],
    );

    let info = inspect(&ods, None).unwrap();
    assert_eq!(
        schema_of(&info),
        vec![
            ("id".to_string(), "integer".to_string()),
            ("score".to_string(), "float".to_string()),
            ("name".to_string(), "string".to_string()),
            ("joined".to_string(), "timestamp".to_string()),
        ]
    );
    assert_eq!(
        info.sample[0][3],
        Some("2024-01-15T09:00:00".to_string()),
        "a naive timestamp is unaffected by the timezone-aware parse path"
    );
    assert_eq!(
        info.sample[1][3],
        Some("2024-02-20T18:15:30".to_string()),
        "a 'Z' suffix is UTC and round-trips unchanged"
    );
    assert_eq!(
        info.sample[2][3],
        Some("2024-03-10T18:15:00".to_string()),
        "a '+05:30' offset is normalized to its UTC instant"
    );

    let parquet = convert_to(&ods, OutputFormat::Parquet);
    let after = inspect(&parquet, None).unwrap();
    assert_eq!(schema_of(&after), schema_of(&info));
    assert_eq!(after.sample, info.sample);
}

#[test]
fn ods_unparseable_datetime_errors_instead_of_becoming_null() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_date_values(
        dir.path(),
        "bad_date.ods",
        &[("2024-01-15", "not-a-timestamp")],
    );

    let inspect_err =
        inspect(&ods, None).expect_err("an unparseable date-time cell must not convert to null");
    assert_eq!(inspect_err.kind(), "read-failed");
    assert!(
        inspect_err.to_string().contains("not-a-timestamp"),
        "the diagnostic should name the offending value: {inspect_err}"
    );
    assert!(
        inspect_err.to_string().contains(&ods.display().to_string()),
        "{inspect_err}"
    );

    let output = dir.path().join("bad_date_out.csv");
    let prior_destination = "preserved destination content";
    std::fs::write(&output, prior_destination).unwrap();
    let options = options_for(OutputFormat::Csv);
    let convert_err = convert(&ods, &output, &options, |_| {})
        .expect_err("an unparseable date-time cell must fail the conversion");
    assert_eq!(convert_err.kind(), "read-failed");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        prior_destination,
        "a rejected conversion must not overwrite the existing destination"
    );
}

fn ods_with_times(dir: &Path, name: &str, times: [&str; 3]) -> PathBuf {
    let replacements: Vec<(String, String)> = ["2024-01-15", "2023-06-01", "2022-11-30"]
        .iter()
        .zip(times)
        .map(|(date, time)| {
            (
                format!(r#"office:value-type="date" office:date-value="{date}""#),
                format!(r#"office:value-type="time" office:time-value="{time}""#),
            )
        })
        .collect();
    ods_with_content(dir, name, &replacements)
}

fn joined_values(path: &Path) -> Vec<String> {
    let csv = std::fs::read_to_string(convert_to(path, OutputFormat::Csv)).unwrap();
    csv.lines()
        .skip(1)
        .map(|line| line.rsplit(',').next().unwrap().to_string())
        .collect()
}

#[test]
fn ods_time_values_read_as_times_without_a_date() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_times(
        dir.path(),
        "times.ods",
        ["PT06H00M00S", "PT22H30M00S", "PT00H00M00.5S"],
    );

    let info = inspect(&ods, None).unwrap();
    assert_eq!(info.columns[3].ui_type.to_string(), "string");
    assert_eq!(
        joined_values(&ods),
        ["06:00:00", "22:30:00", "00:00:00.500"]
    );

    let xlsx = inspect(&convert_to(&ods, OutputFormat::Xlsx), None).unwrap();
    assert_eq!(xlsx.columns[3].ui_type.to_string(), "string");
    assert_eq!(xlsx.sample[0][3].as_deref(), Some("06:00:00"));
}

#[test]
fn an_ods_time_value_keeps_nine_fraction_digits_and_its_own_text_beyond_them() {
    let dir = tempfile::tempdir().unwrap();
    let libreoffice_average = "PT08H46M17.142857143S";
    for (values, expected) in [
        (
            [libreoffice_average, "PT08H30M00S", "PT00H00M00.0000001S"],
            ["08:46:17.142857143", "08:30:00", "00:00:00.000000100"],
        ),
        (
            [
                "PT23H59M59.9999999S",
                "PT01H00M00S",
                "PT10H30M00.1234567891S",
            ],
            ["23:59:59.999999900", "01:00:00", "PT10H30M00.1234567891S"],
        ),
    ] {
        let ods = ods_with_times(dir.path(), "fine_times.ods", values);
        assert_eq!(joined_values(&ods), expected);
    }
}

#[test]
fn ods_time_values_beyond_a_day_stay_text() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_times(
        dir.path(),
        "long_times.ods",
        ["PT30H00M00S", "PT24H00M00S", "PT100H30M00S"],
    );

    let info = inspect(&ods, None).unwrap();
    assert_eq!(info.columns[3].ui_type.to_string(), "string");
    assert_eq!(
        joined_values(&ods),
        ["PT30H00M00S", "PT24H00M00S", "PT100H30M00S"]
    );
}

#[test]
fn ods_a_long_time_keeps_every_time_in_its_column_as_duration_text() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_times(
        dir.path(),
        "mixed_times.ods",
        ["PT01H30M00S", "PT30H00M00S", "PT00H45M00S"],
    );

    let info = inspect(&ods, None).unwrap();
    assert_eq!(info.columns[3].ui_type.to_string(), "string");
    assert_eq!(
        joined_values(&ods),
        ["PT01H30M00S", "PT30H00M00S", "PT00H45M00S"]
    );
}

#[test]
fn ods_a_long_time_keeps_fractional_seconds_as_duration_text() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_times(
        dir.path(),
        "fractional_times.ods",
        ["PT01H02M03.456S", "PT25H00M00.5S", "PT00H00M00S"],
    );

    assert_eq!(
        joined_values(&ods),
        ["PT01H02M03.456S", "PT25H00M00.5S", "PT00H00M00S"]
    );
}

#[test]
fn ods_dates_read_like_the_same_dates_stored_in_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let ods = stage_fixture(dir.path(), "people.ods");
    let info = inspect(&ods, None).unwrap();
    assert_eq!(info.columns[3].ui_type.to_string(), "date");
    assert_eq!(info.sample[0][3], Some("2024-01-15".to_string()));
    assert_eq!(
        joined_values(&ods),
        ["2024-01-15", "2023-06-01", "2022-11-30"]
    );
}

#[test]
fn ods_date_values_with_a_zone_read_as_dates() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_date_values(
        dir.path(),
        "zoned_dates.ods",
        &[
            ("2024-01-15", "2024-01-15Z"),
            ("2023-06-01", "2023-06-01+02:00"),
        ],
    );

    let info = inspect(&ods, None).unwrap();
    assert_eq!(info.columns[3].ui_type.to_string(), "date");
    assert_eq!(info.sample[0][3], Some("2024-01-15".to_string()));
    assert_eq!(info.sample[1][3], Some("2023-06-01".to_string()));
}

#[test]
fn an_ods_time_beside_a_date_is_a_time_in_a_text_column() {
    let dir = tempfile::tempdir().unwrap();
    let ods = ods_with_content(
        dir.path(),
        "time_and_dates.ods",
        &[(
            r#"office:value-type="date" office:date-value="2024-01-15""#.to_string(),
            r#"office:value-type="time" office:time-value="PT08H30M00S""#.to_string(),
        )],
    );

    let info = inspect(&ods, None).unwrap();
    assert_eq!(info.columns[3].ui_type.to_string(), "string");
    assert_eq!(
        joined_values(&ods),
        ["08:30:00", "2023-06-01", "2022-11-30"]
    );
}

#[test]
fn an_ods_header_row_of_times_follows_the_rule_of_a_column_of_times() {
    let dir = tempfile::tempdir().unwrap();
    let text = |header: &str| {
        format!(r#"office:value-type="string" calcext:value-type="string"><text:p>{header}<"#)
    };
    let time = |value: &str| {
        format!(r#"office:value-type="time" office:time-value="{value}"><text:p>{value}<"#)
    };
    for (first, second, expected) in [
        ("PT00H00M00S", "PT08H30M00S", "00:00:00,08:30:00,"),
        ("PT30H00M00S", "PT01H00M00S", "PT30H00M00S,PT01H00M00S,"),
    ] {
        let ods = ods_with_content(
            dir.path(),
            "time_headers.ods",
            &[(text("id"), time(first)), (text("score"), time(second))],
        );
        let csv = std::fs::read_to_string(convert_to(&ods, OutputFormat::Csv)).unwrap();
        assert!(csv.starts_with(expected), "{csv}");
    }
}
