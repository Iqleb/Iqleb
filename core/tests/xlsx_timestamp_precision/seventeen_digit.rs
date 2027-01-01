use super::support::*;
use chrono::{Duration, NaiveDate, NaiveDateTime};

const SPANS: [(i32, i32); 4] = [(1901, 2100), (2100, 2258), (2258, 2500), (2500, 9999)];

fn next(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state >> 33
}

fn whole_seconds(first_year: i32, last_year: i32, count: usize, seed: u64) -> Vec<NaiveDateTime> {
    let start = NaiveDate::from_ymd_opt(first_year, 1, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let end = NaiveDate::from_ymd_opt(last_year.min(9998), 12, 31)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let span = (end - start).num_seconds() as u64;
    let mut state = seed;
    (0..count)
        .map(|_| start + Duration::seconds((next(&mut state) % span) as i64))
        .collect()
}

fn epoch(date1904: bool) -> NaiveDateTime {
    let (year, month, day) = if date1904 {
        (1904, 1, 1)
    } else {
        (1899, 12, 30)
    };
    NaiveDate::from_ymd_opt(year, month, day)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
}

fn written_serial(moment: NaiveDateTime, date1904: bool) -> String {
    let elapsed = moment - epoch(date1904);
    let days = elapsed.num_days();
    let seconds = elapsed.num_seconds() - days * 86_400;
    format!("{}", days as f64 + seconds as f64 / 86_400.0)
}

fn iso(moment: NaiveDateTime) -> String {
    moment.format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn assert_reads_whole_seconds(moments: &[NaiveDateTime], date1904: bool) {
    let dir = tempfile::tempdir().unwrap();
    let texts: Vec<String> = moments
        .iter()
        .map(|m| written_serial(*m, date1904))
        .collect();
    let path = workbook_of_serial_text(dir.path(), &texts, date1904);
    let want = json_lines(moments.iter().map(|m| iso(*m)));
    assert_eq!(read_back(&path), want);
}

#[test]
fn the_issue_workbook_reads_whole_seconds() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &[
            "105438.38953703703",
            "129441.25886574075",
            "93389.49695601851",
            "73051.50001157407",
        ],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "2188-09-03T09:20:56",
            "2254-05-24T06:12:46",
            "2155-09-08T11:55:37",
            "2100-01-01T12:00:01",
        ])
    );
}

#[test]
fn seventeen_digit_whole_seconds_read_exactly_in_every_span() {
    for (index, (first, last)) in SPANS.iter().enumerate() {
        for date1904 in [false, true] {
            let moments = whole_seconds(*first, *last, 400, 7 + index as u64);
            assert_reads_whole_seconds(&moments, date1904);
        }
    }
}

#[test]
fn whole_milliseconds_typed_far_out_keep_their_value() {
    let dir = tempfile::tempdir().unwrap();
    let moments = whole_seconds(2100, 9999, 300, 99);
    let texts: Vec<String> = moments
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let elapsed = *m - epoch(false);
            let days = elapsed.num_days();
            let ms = (elapsed.num_seconds() - days * 86_400) * 1000 + (i as i64 * 37) % 1000;
            format!("{}", days as f64 + ms as f64 / 86_400_000.0)
        })
        .collect();
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    let want = json_lines(
        moments
            .iter()
            .enumerate()
            .map(|(i, m)| match (i * 37) % 1000 {
                0 => iso(*m),
                ms => format!("{}.{ms:03}", iso(*m)),
            }),
    );
    assert_eq!(read_back(&path), want);
}

#[test]
fn a_real_microsecond_beside_whole_seconds_keeps_the_column_to_microseconds() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(dir.path(), &["45366.5", "45366.500000000012"], false);
    assert_eq!(
        read_back(&path),
        json_lines(["2024-03-15T12:00:00", "2024-03-15T12:00:00.000001"])
    );
}

#[test]
fn serials_below_two_to_the_sixteenth_keep_microseconds() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &["65535.50000000001", "45366.000000000012"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines(["2079-06-04T12:00:00.000001", "2024-03-15T00:00:00.000001"])
    );
}

#[test]
fn boundary_serials_read_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &["0", "1", "59.5", "60.5", "61", "2958465.9999884259", "-1.5"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "1899-12-31T00:00:00",
            "1900-01-01T00:00:00",
            "1900-02-28T12:00:00",
            "1900-02-28T12:00:00",
            "1900-03-01T00:00:00",
            "9999-12-31T23:59:59",
            "1899-12-28T12:00:00",
        ])
    );
}

#[test]
fn the_last_microsecond_of_a_day_reads_exactly_beside_a_real_microsecond() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &["0.99999999998842593", "0.5000000000115"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines(["23:59:59.999999", "12:00:00.000001"])
    );
}

#[test]
fn a_serial_one_double_from_a_whole_second_reads_the_whole_second() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &[
            "127414.46010416665",
            "127414.46010416668",
            "92580.60083333332",
            "92580.60083333334",
        ],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "2248-11-04T11:02:33",
            "2248-11-04T11:02:33",
            "2153-06-21T14:25:12",
            "2153-06-21T14:25:12",
        ])
    );
}

#[test]
fn a_serial_two_doubles_from_a_whole_second_keeps_its_microseconds_on_each_side() {
    for (serial, want) in [
        ("99725.56122685182", "2173-01-12T13:28:09.999997"),
        ("99725.56122685187", "2173-01-12T13:28:10.000002"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = workbook_of_serial_text(dir.path(), &[serial], false);
        assert_eq!(read_back(&path), json_lines([want]), "{serial}");
    }
}

#[test]
fn negative_serials_below_minus_65536_read_the_whole_second() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &[
            "-181411.15081018515",
            "-75378.29359953705",
            "-75378.29359953702",
            "-181554.22959490743",
        ],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "1403-04-23T20:22:50",
            "1693-08-12T16:57:13",
            "1693-08-12T16:57:13",
            "1402-12-01T18:29:23",
        ])
    );
}

#[test]
fn a_serial_just_below_65536_one_double_off_keeps_its_microsecond() {
    for (serial, want) in [
        ("65535.81010416666", "2079-06-04T19:26:32.999999"),
        ("65535.810104166674", "2079-06-04T19:26:33.000001"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = workbook_of_serial_text(dir.path(), &[serial], false);
        assert_eq!(read_back(&path), json_lines([want]), "{serial}");
    }
}

#[test]
fn a_serial_at_65536_one_double_off_reads_the_whole_second() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &["65536.42216435184", "65536.42216435187"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines(["2079-06-05T10:07:55", "2079-06-05T10:07:55"])
    );
}

#[test]
fn an_early_whole_millisecond_serial_lets_its_column_snap() {
    let dir = tempfile::tempdir().unwrap();
    let mut texts = vec!["45366.04166666666".to_string()];
    let moments = whole_seconds(1901, 2079, 300, 5);
    texts.extend(moments.iter().map(|m| written_serial(*m, false)));
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    let mut want = vec!["2024-03-15T01:00:00".to_string()];
    want.extend(moments.iter().map(|m| iso(*m)));
    assert_eq!(read_back(&path), json_lines(want));
}

#[test]
fn a_hundred_microseconds_stops_an_early_column_snapping() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &["45366.04166666666", "45366.500000001157"],
        false,
    );
    assert_eq!(read_back(&path)[0], r#"{"v":"2024-03-15T00:59:59.999999"}"#);
}

#[test]
fn an_early_serial_off_by_under_half_a_microsecond_lets_its_column_snap() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &["45366.04166666666", "1000.5000000000045"],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines(["2024-03-15T01:00:00", "1902-09-26T12:00:00"])
    );
}

#[test]
fn an_early_whole_millisecond_far_from_midnight_lets_its_column_snap() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook_of_serial_text(
        dir.path(),
        &[
            "45366.04166666666",
            "51920.97728327547",
            "42434.29133688658",
        ],
        false,
    );
    assert_eq!(read_back(&path)[0], r#"{"v":"2024-03-15T01:00:00"}"#);
}
