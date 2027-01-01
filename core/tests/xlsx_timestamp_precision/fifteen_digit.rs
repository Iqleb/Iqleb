use super::support::*;

fn fifteen_digits(serial: f64) -> String {
    format!("{serial:.14e}")
        .parse::<f64>()
        .expect("a serial")
        .to_string()
}

fn clock(day: &str, second: i64) -> String {
    chrono::DateTime::from_timestamp_micros(us_of(day) + second * 1_000_000)
        .expect("inside chrono's range")
        .naive_utc()
        .format("%Y-%m-%dT%H:%M:%S%.f")
        .to_string()
}

#[test]
fn a_libreoffice_workbook_reads_its_whole_seconds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &["43997.3333333333", "45292.5210069444", "45111.3857638889"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "2020-06-15T08:00:00",
            "2024-01-01T12:30:15",
            "2023-07-04T09:15:30"
        ])
    );
}

#[test]
fn every_second_of_a_day_written_to_fifteen_digits_reads_back_exactly() {
    let texts: Vec<String> = (0..86_400)
        .map(|second| fifteen_digits(45_366.0 + second as f64 / 86_400.0))
        .collect();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    let expected = json_lines((0..86_400).map(|second| clock("2024-03-15T00:00:00", second)));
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
fn whole_milliseconds_written_to_fifteen_digits_read_back_exactly() {
    let milliseconds = [1, 250, 999, 43_200_123, 52_334_007];
    let texts: Vec<String> = milliseconds
        .iter()
        .map(|ms| fifteen_digits(45_366.0 + *ms as f64 / 86_400_000.0))
        .collect();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    assert_eq!(
        read_back(&path),
        json_lines([
            "2024-03-15T00:00:00.001",
            "2024-03-15T00:00:00.250",
            "2024-03-15T00:00:00.999",
            "2024-03-15T12:00:00.123",
            "2024-03-15T14:32:14.007"
        ])
    );
}

#[test]
fn fifteen_digit_serials_read_to_the_second_under_the_1904_epoch() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &["43830.5210069444"], true);
    assert_eq!(read_back(&path), json_lines(["2024-01-01T12:30:15"]));
}

#[test]
fn fifteen_digit_serials_read_to_the_second_before_march_1900() {
    let texts = [31.0, 59.0].map(|day| fifteen_digits(day + 45_015.0 / 86_400.0));
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    assert_eq!(
        read_back(&path),
        json_lines(["1900-01-31T12:30:15", "1900-02-28T12:30:15"])
    );
}

#[test]
fn fifteen_digit_times_of_day_read_to_the_second() {
    let texts: Vec<String> = [3_600, 45_015, 86_399]
        .iter()
        .map(|second| fifteen_digits(*second as f64 / 86_400.0))
        .collect();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    assert_eq!(
        read_back(&path),
        json_lines(["01:00:00", "12:30:15", "23:59:59"])
    );
}

#[test]
fn fifteen_digit_serials_near_the_year_9999_read_to_the_second() {
    let seconds = [0, 1, 45_015, 86_399];
    let texts: Vec<String> = seconds
        .iter()
        .map(|second| fifteen_digits(2_958_464.0 + *second as f64 / 86_400.0))
        .collect();
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    assert_eq!(
        read_back(&path),
        json_lines(seconds.map(|second| clock("9999-12-30T00:00:00", second)))
    );
}

#[test]
fn real_microseconds_keep_their_microseconds_beside_a_fifteen_digit_column() {
    let dir = tempfile::tempdir().expect("tempdir");
    let xlsx = write_xlsx(
        dir.path(),
        &[
            us_of("2024-01-01T12:30:15.000003"),
            us_of("2024-01-01T12:30:14.999996"),
        ],
    );
    assert_eq!(
        read_back(&xlsx),
        json_lines(["2024-01-01T12:30:15.000003", "2024-01-01T12:30:14.999996"])
    );
}
