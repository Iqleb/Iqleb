use crate::common::write_file;
use iqleb_core::{convert, ConvertOptions, OutputFormat, SheetSelector};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn unix_second() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn convert_across_second_boundary(
    input: &Path,
    sheet: Option<SheetSelector>,
) -> (Vec<u8>, Vec<u8>) {
    let dir = input.parent().unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        sheet,
        ..Default::default()
    };
    let first = dir.join("first.xlsx");
    let second = dir.join("second.xlsx");
    convert(input, &first, &options, |_| {}).unwrap();
    let started = unix_second();
    let deadline = Instant::now() + Duration::from_secs(10);
    while unix_second() == started {
        assert!(Instant::now() < deadline, "the clock did not advance");
        std::thread::sleep(Duration::from_millis(20));
    }
    convert(input, &second, &options, |_| {}).unwrap();
    (
        std::fs::read(first).unwrap(),
        std::fs::read(second).unwrap(),
    )
}

#[test]
fn csv_to_xlsx_is_byte_identical_across_a_second_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "t.csv", "a,b\n1,2\n");
    let (first, second) = convert_across_second_boundary(&input, None);
    assert_eq!(first, second);
}

#[test]
fn every_table_of_a_database_is_byte_identical_across_a_second_boundary() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("book.db");
    let db = rusqlite::Connection::open(&input).unwrap();
    db.execute_batch(
        "CREATE TABLE one (a INTEGER); INSERT INTO one VALUES (1); \
         CREATE TABLE two (a INTEGER); INSERT INTO two VALUES (2);",
    )
    .unwrap();
    drop(db);
    for index in 0..2 {
        let (first, second) =
            convert_across_second_boundary(&input, Some(SheetSelector::Index(index)));
        assert_eq!(first, second, "table {index}");
    }
}
