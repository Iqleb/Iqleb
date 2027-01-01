use super::cells;
use super::strict::{carries_utc_marker, strict_date, strict_float, strict_int, strict_timestamp};
use crate::test_support::Xorshift;

fn written(numbers: &mut Xorshift, alphabet: &[u8], longest: usize) -> String {
    (0..1 + numbers.below(longest as u64))
        .map(|_| numbers.pick(alphabet) as char)
        .collect()
}

#[test]
fn numbers_have_the_value_of_the_strict_parsers() {
    let mut numbers = Xorshift(1);
    for _ in 0..200_000 {
        for alphabet in [&b"0123456789"[..], b"0123456789..--", b"0159+-.eE infa"] {
            let cell = written(&mut numbers, alphabet, 21);
            assert_eq!(
                cells::int(cell.as_bytes(), || false),
                strict_int(&cell),
                "{cell}"
            );
            assert_eq!(
                cells::float(cell.as_bytes(), || false).0.map(f64::to_bits),
                strict_float(&cell).map(f64::to_bits),
                "{cell}"
            );
        }
    }
}

#[test]
fn dates_have_the_day_of_the_strict_parser() {
    for year in (0..5).chain(1580..2110).chain(9_995..10_000) {
        for month in 0..14 {
            for day in 0..33 {
                let cell = format!("{year:04}-{month:02}-{day:02}");
                assert_eq!(cells::date(cell.as_bytes()), strict_date(&cell), "{cell}");
            }
        }
    }
}

#[test]
fn damaged_dates_and_timestamps_have_the_value_of_the_strict_parsers() {
    let mut numbers = Xorshift(3);
    let shapes = [
        "2024-02-29",
        "2024-02-29T23:59:59",
        "1969-12-31 00:00:00.1",
        "2024-02-29T23:59:59.123456",
        "2024-02-29T23:59",
        "0001-01-01T00:00:00Z",
        "2024-02-29T23:59:59.123456+00:00",
    ];
    for _ in 0..300_000 {
        let mut cell = numbers.pick(&shapes).as_bytes().to_vec();
        for _ in 0..numbers.below(3) {
            let at = numbers.below(cell.len() as u64) as usize;
            cell[at] = numbers.pick(b"0123456789-:.TZ +");
        }
        if numbers.below(4) == 0 {
            cell.truncate(1 + numbers.below(cell.len() as u64) as usize);
        }
        let cell = String::from_utf8(cell).unwrap();
        assert_eq!(cells::date(cell.as_bytes()), strict_date(&cell), "{cell}");
        let expected = strict_timestamp(&cell);
        let (value, marked) = cells::timestamp(cell.as_bytes());
        assert_eq!(value, expected, "{cell}");
        if expected.is_some() {
            assert_eq!(marked, carries_utc_marker(&cell), "{cell}");
        }
    }
}
