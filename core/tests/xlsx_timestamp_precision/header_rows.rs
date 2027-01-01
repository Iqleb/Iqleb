use super::support::*;
use crate::common::csv_text::csv_text;
use std::path::{Path, PathBuf};

fn workbook_with_header(dir: &Path, header: &[impl AsRef<str>], date1904: bool) -> PathBuf {
    let cell = |i: usize, row: usize, body: &str| {
        let column = (b'A' + i as u8) as char;
        format!(r#"<c r="{column}{row}" s="1">{body}</c>"#)
    };
    let top: String = header
        .iter()
        .enumerate()
        .map(|(i, text)| cell(i, 1, &format!("<v>{}</v>", text.as_ref())))
        .collect();
    let below: String = (0..header.len()).map(|i| cell(i, 2, "<v>1</v>")).collect();
    let sheet = format!(r#"<row r="1">{top}</row><row r="2">{below}</row>"#);
    pack_workbook(dir, &sheet, date1904)
}

fn convert_to_csv(path: &Path) -> Result<Vec<String>, String> {
    let csv = csv_text(path).map_err(|error| error.to_string())?;
    Ok(csv.lines().map(str::to_string).collect())
}

fn header_of(path: &Path) -> String {
    convert_to_csv(path).expect("convert from xlsx")[0].clone()
}

const PANDAS_HEADERS: [&str; 3] = [
    "45306.52083333334",
    "45352.38576388889",
    "45111.78136574074",
];

const SECOND_HEADERS: &str = "2024-01-15T12:30:00,2024-03-01T09:15:30,2023-07-04T18:45:10";

#[test]
fn a_header_row_of_sixteen_digit_timestamps_reads_to_the_millisecond() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_with_header(dir.path(), &PANDAS_HEADERS, false);
    assert_eq!(header_of(&path), SECOND_HEADERS);
}

#[test]
fn a_header_row_under_the_1904_epoch_reads_to_the_millisecond() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_with_header(
        dir.path(),
        &[
            "43844.52083333334",
            "43890.38576388889",
            "43649.78136574074",
        ],
        true,
    );
    assert_eq!(header_of(&path), SECOND_HEADERS);
}

#[test]
fn a_header_row_of_whole_milliseconds_keeps_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let texts: Vec<String> = ["2024-01-15T12:30:00.123", "2024-03-01T09:15:30.005"]
        .iter()
        .map(|literal| sixteen_digits(oracle_serial(us_of(literal))))
        .collect();
    let path = workbook_with_header(dir.path(), &texts, false);
    assert_eq!(
        header_of(&path),
        "2024-01-15T12:30:00.123,2024-03-01T09:15:30.005"
    );
}

#[test]
fn a_header_holding_an_iqleb_written_microsecond_reads_back_to_the_microsecond() {
    let dir = tempfile::tempdir().expect("tempdir");
    let written = write_xlsx(dir.path(), &[us_of("2024-01-15T12:30:00.123456")]);
    let serial = sixteen_digits(serials_written(&written)[0]);
    let path = workbook_with_header(dir.path(), &[serial], false);
    assert_eq!(header_of(&path), "2024-01-15T12:30:00.123456");
}

#[test]
fn a_header_row_with_a_real_microsecond_keeps_every_header_to_the_microsecond() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_with_header(
        dir.path(),
        &["45306.52083333334", "45352.38576531778"],
        false,
    );
    assert_eq!(
        header_of(&path),
        "2024-01-15T12:30:00.000001,2024-03-01T09:15:30.123456"
    );
}

#[test]
fn two_headers_that_snap_to_the_same_millisecond_are_a_duplicate_column() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_with_header(
        dir.path(),
        &["45306.52083333334", "45306.5208333333"],
        false,
    );
    let error = convert_to_csv(&path).expect_err("a duplicate header");
    assert!(error.contains("2024-01-15T12:30:00"), "{error}");
    assert!(error.contains("appears twice"), "{error}");
}

#[test]
fn a_date_header_is_unchanged() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_with_header(dir.path(), &["45306", "45307"], false);
    assert_eq!(header_of(&path), "2024-01-15,2024-01-16");
}

#[test]
fn a_time_of_day_header_reads_to_the_second() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_with_header(dir.path(), &["0.5208333333333334"], false);
    assert_eq!(header_of(&path), "12:30:00");
}
