use super::support::*;

fn half_up_digits(serial: f64, digits: usize) -> String {
    let shortest = format!("{serial}");
    let (whole, fraction) = shortest.split_once('.').unwrap_or((&shortest, ""));
    let all = format!("{whole}{fraction}");
    if all.len() <= digits {
        return shortest;
    }
    let mut head: u128 = all.parse().expect("digits");
    for _ in digits..all.len() {
        head = head / 10 + u128::from(head % 10 >= 5);
    }
    format!("{head}e-{}", digits - whole.len())
        .parse::<f64>()
        .expect("a serial")
        .to_string()
}

fn pseudo_random_seconds(count: usize) -> Vec<i64> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    (0..count)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % 86_400) as i64
        })
        .collect()
}

#[test]
fn a_tie_serial_stored_by_libreoffice_reads_its_whole_second() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(dir.path(), &["44280.9853819445"], false);
    assert_eq!(read_back(&path), json_lines(["2021-03-25T23:38:57"]));
    let path =
        workbook_of_serial_text(dir.path(), &["44280.9853819445", "44503.8634953704"], false);
    assert_eq!(
        read_back(&path),
        json_lines(["2021-03-25T23:38:57", "2021-11-03T20:43:26"])
    );
}

#[test]
fn a_tie_beside_ordinary_whole_seconds_does_not_defeat_the_column() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = workbook_of_serial_text(
        dir.path(),
        &[
            "43997.3333333333",
            "44280.9853819445",
            "45292.5210069444",
            "45111.3857638889",
        ],
        false,
    );
    assert_eq!(
        read_back(&path),
        json_lines([
            "2020-06-15T08:00:00",
            "2021-03-25T23:38:57",
            "2024-01-01T12:30:15",
            "2023-07-04T09:15:30"
        ])
    );
}

#[test]
fn random_whole_seconds_rounded_half_up_to_fifteen_digits_read_back_exactly() {
    let seconds = pseudo_random_seconds(1000);
    for day in [1.0, 44_280.0, 45_366.0, 2_958_464.0] {
        let texts: Vec<String> = seconds
            .iter()
            .map(|second| half_up_digits(day + *second as f64 / 86_400.0, 15))
            .collect();
        let dir = tempfile::tempdir().expect("tempdir");
        let path = workbook_of_serial_text(dir.path(), &texts, false);
        let observed = read_back(&path);
        let wrong = observed
            .iter()
            .zip(&seconds)
            .filter(|(seen, second)| {
                let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 31).expect("epoch")
                    + chrono::TimeDelta::days(day as i64 - i64::from(day > 59.0));
                let want =
                    base.and_time(chrono::NaiveTime::MIN) + chrono::TimeDelta::seconds(**second);
                **seen != format!("{{\"v\":\"{}\"}}", want.format("%Y-%m-%dT%H:%M:%S"))
            })
            .count();
        assert_eq!(observed.len(), seconds.len());
        assert_eq!(
            wrong, 0,
            "day {day}: {wrong} of 1000 seconds read back wrong"
        );
    }
}

#[test]
fn genuine_milliseconds_and_microseconds_survive_beside_ties() {
    let dir = tempfile::tempdir().expect("tempdir");
    let texts = [
        half_up_digits(44_280.0 + 85_137_000.0 / 86_400_000.0, 15),
        half_up_digits(44_280.0 + 85_137_123.0 / 86_400_000.0, 15),
    ];
    let path = workbook_of_serial_text(dir.path(), &texts, false);
    assert_eq!(
        read_back(&path),
        json_lines(["2021-03-25T23:38:57", "2021-03-25T23:38:57.123"])
    );
    let xlsx = write_xlsx(
        dir.path(),
        &[
            us_of("2021-03-25T23:38:57"),
            us_of("2021-03-25T23:38:57.000005"),
            us_of("2021-03-25T23:38:56.999999"),
            us_of("2024-01-01T00:59:59.999999"),
            us_of("2024-01-01T12:30:15.000003"),
        ],
    );
    assert_eq!(
        read_back(&xlsx),
        json_lines([
            "2021-03-25T23:38:57",
            "2021-03-25T23:38:57.000005",
            "2021-03-25T23:38:56.999999",
            "2024-01-01T00:59:59.999999",
            "2024-01-01T12:30:15.000003"
        ])
    );
}
