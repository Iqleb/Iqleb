use crate::support::{assert_all_same_bytes, nested_jsonl, wide_csv};
use iqleb_core::{ConvertOptions, OutputFormat, SheetSelector};

fn workbook_is_deterministic(to: OutputFormat) {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("book.db");
    let connection = rusqlite::Connection::open(&database).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE one (a INTEGER, b TEXT); INSERT INTO one VALUES (1, 'x'); \
             CREATE TABLE two (c REAL, d BLOB); INSERT INTO two VALUES (2.5, x'0102');",
        )
        .unwrap();
    drop(connection);
    let cases = [
        (wide_csv(dir.path()), None),
        (nested_jsonl(dir.path()), None),
        (database.clone(), Some(SheetSelector::Index(0))),
        (database, Some(SheetSelector::Index(1))),
    ]
    .map(|(input, sheet)| {
        let options = ConvertOptions {
            to,
            sheet,
            ..Default::default()
        };
        (input, options)
    });
    assert_all_same_bytes(&cases);
}

#[test]
fn ods_writer_is_deterministic() {
    workbook_is_deterministic(OutputFormat::Ods);
}

#[test]
fn xlsx_writer_is_deterministic() {
    workbook_is_deterministic(OutputFormat::Xlsx);
}
