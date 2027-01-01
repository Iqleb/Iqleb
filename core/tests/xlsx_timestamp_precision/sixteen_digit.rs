use super::support::*;
use crate::common::options::options_for;
use chrono::NaiveDateTime;
use iqleb_core::{convert, OutputFormat};
use rust_xlsxwriter::{Format, Workbook};
use std::fs::File;
use std::path::{Path, PathBuf};

#[test]
fn the_writer_stores_the_full_microsecond_serial() {
    let dir = tempfile::tempdir().expect("tempdir");
    let values = [
        us_of("2024-01-15T10:30:00.123456"),
        us_of("1970-01-01T00:00:00.000001"),
        us_of("2024-01-15T23:59:59.999999"),
        us_of("1900-03-01T00:00:00"),
        0,
    ];
    let xlsx = write_xlsx(dir.path(), &values);
    for (serial, us) in serials_written(&xlsx).iter().zip(values) {
        let want = oracle_serial(us);
        let tolerance = (want.abs() * f64::EPSILON).max(f64::MIN_POSITIVE);
        assert!(
            (serial - want).abs() <= tolerance,
            "serial for {us}: wrote {serial:.12}, expected {want:.12}"
        );
    }
}

fn workbook_of_serials(dir: &Path, serials: &[f64]) -> PathBuf {
    let path = dir.join("foreign.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let ts_format = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
    sheet.write_string(0, 0, "v").expect("header");
    for (row, serial) in (1..).zip(serials) {
        sheet
            .write_number_with_format(row, 0, *serial, &ts_format)
            .expect("write serial");
    }
    workbook.save(&path).expect("save");
    path
}

#[test]
fn the_reader_recovers_microseconds_from_a_foreign_workbook() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cases = [
        ("2024-01-15T10:30:00.123456", "2024-01-15T10:30:00.123456"),
        ("2024-01-15T00:00:00.000001", "2024-01-15T00:00:00.000001"),
        ("2024-06-30T23:59:59.999999", "2024-06-30T23:59:59.999999"),
    ];
    let serials = cases.map(|(literal, _)| oracle_serial(us_of(literal)));
    let path = workbook_of_serials(dir.path(), &serials);

    let observed = read_back(&path);
    let expected: Vec<String> = cases
        .iter()
        .map(|(_, want)| format!("{{\"v\":\"{want}\"}}"))
        .collect();
    assert_eq!(observed, expected);
}

#[test]
fn the_reader_keeps_microseconds_under_the_1904_epoch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let serial_1900 = oracle_serial(us_of("2024-01-15T10:30:00.123456"));
    let built = workbook_of_serials(dir.path(), &[serial_1900 - 1462.0]);

    let path = dir.path().join("epoch1904.xlsx");
    repack_as_1904(&built, &path);

    assert_eq!(
        read_back(&path),
        vec![r#"{"v":"2024-01-15T10:30:00.123456"}"#]
    );
}

fn repack_as_1904(from: &Path, to: &Path) {
    use std::io::{Read, Write};
    let mut archive =
        zip::ZipArchive::new(File::open(from).expect("open the built workbook")).expect("read zip");
    let mut out = zip::ZipWriter::new(File::create(to).expect("create the repacked workbook"));
    let options: zip::write::FileOptions<()> =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).expect("entry");
        let name = entry.name().unwrap().to_string();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).expect("read entry");
        if name == "xl/workbook.xml" {
            let text = String::from_utf8(bytes).expect("workbook.xml is text");
            let patched = if text.contains("<workbookPr") {
                text.replacen("<workbookPr", "<workbookPr date1904=\"1\"", 1)
            } else {
                text.replacen("<sheets>", "<workbookPr date1904=\"1\"/><sheets>", 1)
            };
            assert!(
                patched.contains("date1904=\"1\""),
                "the 1904 flag must actually land in the repacked workbook"
            );
            bytes = patched.into_bytes();
        }
        out.start_file(name, options).expect("start entry");
        out.write_all(&bytes).expect("write entry");
    }
    out.finish().expect("finish the repacked workbook");
}

#[test]
fn the_reader_handles_the_1900_serial_boundaries() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serials(dir.path(), &[0.5, 59.5, 60.5, 61.5]);

    assert_eq!(
        read_back(&path),
        vec![
            r#"{"v":"12:00:00"}"#,
            r#"{"v":"1900-02-28T12:00:00"}"#,
            r#"{"v":"1900-02-28T12:00:00"}"#,
            r#"{"v":"1900-03-01T12:00:00"}"#,
        ]
    );
}

#[test]
fn the_reader_recovers_microseconds_at_the_1900_serial_boundaries() {
    let dir = tempfile::tempdir().expect("tempdir");
    let past_noon = 123_456.0 / US_PER_DAY as f64;
    let serials = [0.5, 59.5, 60.5, 61.5].map(|serial| serial + past_noon);
    let path = workbook_of_serials(dir.path(), &serials);

    assert_eq!(
        read_back(&path),
        json_lines([
            "12:00:00.123456",
            "1900-02-28T12:00:00.123456",
            "1900-02-28T12:00:00.123456",
            "1900-03-01T12:00:00.123456",
        ])
    );
}

#[test]
fn the_calendar_endpoints_stay_inside_excels_range() {
    let dir = tempfile::tempdir().expect("tempdir");
    let min_us = us_of("1900-01-01T00:00:00.000001");
    let max_us = us_of("9999-12-31T23:59:59.999999");
    let xlsx = write_xlsx(dir.path(), &[min_us, max_us]);
    let serials = serials_written(&xlsx);

    let want_min = oracle_serial(min_us);
    assert!(
        (serials[0] - want_min).abs() <= (want_min.abs() * f64::EPSILON).max(f64::MIN_POSITIVE),
        "the 1900-01-01 endpoint must be exact: wrote {}, expected {want_min}",
        serials[0]
    );

    let last_instant = oracle_serial(us_of("9999-12-31T23:59:59.999"));
    assert_eq!(
        serials[1], last_instant,
        "the year-9999 endpoint is written as Excel's last instant"
    );
    assert!(serials[1] <= 2_958_465.99999999);
}

#[test]
fn end_to_end_keeps_the_microseconds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let literals = [
        "2024-01-15T10:30:00.123456",
        "2024-01-15T10:30:00.000500",
        "2024-01-15T10:30:00.001",
        "2024-01-15T00:00:00.000001",
        "2024-01-15T23:59:59.999999",
    ];
    let values: Vec<i64> = literals.iter().copied().map(us_of).collect();
    let xlsx = write_xlsx(dir.path(), &values);
    let expected: Vec<String> = literals
        .iter()
        .map(|literal| {
            let dt = NaiveDateTime::parse_from_str(literal, "%Y-%m-%dT%H:%M:%S%.f").expect("parse");
            format!("{{\"v\":\"{}\"}}", dt.format("%Y-%m-%dT%H:%M:%S%.f"))
        })
        .collect();
    assert_eq!(read_back(&xlsx), expected);
}

#[test]
fn a_pandas_workbook_reads_back_the_times_it_was_written_from() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &[
            "45366.04166666666",
            "45366.00018518518",
            "45366.52083333334",
            "45366.73958333334",
            "45366.34409722222",
        ],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "2024-03-15T01:00:00",
            "2024-03-15T00:00:16",
            "2024-03-15T12:30:00",
            "2024-03-15T17:45:00",
            "2024-03-15T08:15:30",
        ])
    );
}

#[test]
fn every_second_of_a_day_written_to_sixteen_digits_reads_back_exactly() {
    let openpyxl_serial = |second: i64| sixteen_digits(45_366.0 + second as f64 / 86_400.0);
    assert_eq!(
        [3_600, 16, 45_000, 63_900, 29_730].map(openpyxl_serial),
        [
            "45366.04166666666",
            "45366.00018518518",
            "45366.52083333334",
            "45366.73958333334",
            "45366.34409722222",
        ]
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let texts: Vec<String> = (0..86_400).map(openpyxl_serial).collect();
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    let start = us_of("2024-03-15T00:00:00");
    let expected = json_lines((0..86_400).map(|second| {
        chrono::DateTime::from_timestamp_micros(start + second * 1_000_000)
            .expect("inside chrono's range")
            .naive_utc()
            .format("%Y-%m-%dT%H:%M:%S%.f")
    }));

    let observed = read_back(&path);
    let wrong: Vec<_> = observed
        .iter()
        .zip(&expected)
        .filter(|(seen, want)| seen != want)
        .collect();
    assert_eq!(observed.len(), expected.len());
    assert!(
        wrong.is_empty(),
        "{} of 86400 seconds read back wrong, first {:?}",
        wrong.len(),
        wrong.first()
    );
}

#[test]
fn a_sixteen_digit_serial_under_the_1904_epoch_reads_to_the_millisecond() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &["43904.04166666666"], true);
    assert_eq!(read_back(&path), json_lines(["2024-03-15T01:00:00"]));
}

#[test]
fn openpyxls_millisecond_arithmetic_keeps_its_column_to_the_millisecond() {
    let seconds = 13.0 * 3_600.0 + 16.0 * 60.0 + 20.0 + 429_000.0 / 1e6;
    assert_eq!(
        sixteen_digits(45_366.0 + seconds / 86_400.0),
        "45366.55301422453"
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &["45366.04166666666", "45366.55301422453"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines(["2024-03-15T01:00:00", "2024-03-15T13:16:20.429"])
    );
}

#[test]
fn iqleb_values_either_side_of_each_second_round_trip_through_xlsx_byte_for_byte() {
    let dir = tempfile::tempdir().expect("tempdir");
    let start = us_of("2024-03-15T00:00:00");
    let offsets = std::iter::once(1)
        .chain((1..86_400i64).flat_map(|second| [second * 1_000_000 - 1, second * 1_000_000 + 1]));
    let near: String = std::iter::once("t".to_string())
        .chain(offsets.map(|offset| {
            chrono::DateTime::from_timestamp_micros(start + offset)
                .expect("inside chrono's range")
                .naive_utc()
                .format("%Y-%m-%dT%H:%M:%S%.6f")
                .to_string()
        }))
        .map(|line| line + "\n")
        .collect();
    let csv = dir.path().join("near.csv");
    let xlsx = dir.path().join("near.xlsx");
    let back = dir.path().join("back.csv");
    std::fs::write(&csv, &near).expect("write near.csv");
    for (from, to, format) in [
        (&csv, &xlsx, OutputFormat::Xlsx),
        (&xlsx, &back, OutputFormat::Csv),
    ] {
        convert(from, to, &options_for(format), |_| {}).expect("convert");
    }

    let back = std::fs::read_to_string(&back).expect("read back.csv");
    assert!(
        back == near,
        "the round trip changed a value: {:?}",
        near.lines()
            .zip(back.lines())
            .find(|(sent, got)| sent != got)
    );
}

#[test]
fn a_text_column_reads_its_sixteen_digit_timestamps_to_the_millisecond() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("mixed.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let ts_format = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
    let serial: f64 = "45366.04166666666".parse().expect("a serial");
    sheet.write_string(0, 0, "v").expect("header");
    sheet.write_string(1, 0, "n/a").expect("text");
    sheet
        .write_number_with_format(2, 0, serial, &ts_format)
        .expect("write serial");
    workbook.save(&path).expect("save");

    assert_eq!(read_back(&path), json_lines(["n/a", "2024-03-15T01:00:00"]));
}

#[test]
fn a_seventeen_digit_whole_millisecond_no_longer_keeps_its_column_to_microseconds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("two-columns.xlsx");
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    let ts_format = Format::new().set_num_format("yyyy-mm-dd hh:mm:ss");
    let serial = |text: &str| text.parse::<f64>().expect("a serial");
    sheet.write_string(0, 0, "pandas").expect("header");
    sheet.write_string(0, 1, "mixed").expect("header");
    for (row, col, text) in [
        (1, 0, "45366.04166666666"),
        (1, 1, "45366.04166666666"),
        (2, 1, "45366.520833333336"),
    ] {
        sheet
            .write_number_with_format(row, col, serial(text), &ts_format)
            .expect("write serial");
    }
    workbook.save(&path).expect("save");

    assert_eq!(
        read_back(&path),
        vec![
            r#"{"pandas":"2024-03-15T01:00:00","mixed":"2024-03-15T01:00:00"}"#,
            r#"{"pandas":null,"mixed":"2024-03-15T12:30:00"}"#,
        ]
    );
}

#[test]
fn xlsxwriters_leap_day_arithmetic_keeps_its_column_to_the_millisecond() {
    let xlsxwriter_serial = |second: f64| 32_767.0 + second / 86_400.0 + 1.0;
    assert_eq!(
        [1.0, 6.0].map(|second| sixteen_digits(xlsxwriter_serial(second))),
        ["32768.00001157407", "32768.00006944445"]
    );
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &["32768.00001157407", "32768.00006944445"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines(["1989-09-17T00:00:01", "1989-09-17T00:00:06"])
    );
}
