use crate::common::dirs::names as files_in;
use crate::common::sqlite::{write_db, PEOPLE};
use crate::common::{convert_to, write_file};
use iqleb_core::OutputFormat;
use rusqlite::Connection;

#[test]
fn a_file_that_is_not_a_database_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let fake = write_file(dir.path(), "notes.db", "this is not a database at all\n");
    let err = iqleb_core::inspect(&fake, None).expect_err("not a database");
    assert_eq!(err.kind(), "invalid-data");
    assert!(err.to_string().contains("a SQLite database"), "{err}");

    let empty = write_file(dir.path(), "empty.db", "");
    let err = iqleb_core::inspect(&empty, None).expect_err("empty file");
    assert_eq!(err.kind(), "empty-input");
}

#[test]
fn converting_a_database_does_not_touch_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(dir.path(), "people.sqlite", PEOPLE);
    let before = std::fs::read(&db).unwrap();

    let out = convert_to(&db, OutputFormat::Parquet);
    assert!(out.exists());

    assert_eq!(std::fs::read(&db).unwrap(), before, "the database changed");
    assert_eq!(
        files_in(dir.path()),
        vec!["people.parquet".to_string(), "people.sqlite".to_string()],
        "a sidecar file appeared next to the database"
    );
}

#[test]
fn a_wal_database_reads_without_modifying_it() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_db(
        dir.path(),
        "wal.sqlite",
        "PRAGMA journal_mode=WAL;
         CREATE TABLE people (id INTEGER, name TEXT);
         INSERT INTO people VALUES (1, 'Amina'), (2, 'Omar');",
    );
    assert_eq!(files_in(dir.path()), vec!["wal.sqlite".to_string()]);
    let before = std::fs::read(&db).unwrap();

    let csv = convert_to(&db, OutputFormat::Csv);
    assert_eq!(
        std::fs::read_to_string(csv).unwrap(),
        "id,name\n1,Amina\n2,Omar\n"
    );

    assert_eq!(std::fs::read(&db).unwrap(), before, "the database changed");
    let added: Vec<String> = files_in(dir.path())
        .into_iter()
        .filter(|n| n != "wal.sqlite" && n != "wal.csv")
        .collect();
    for name in &added {
        assert!(
            name == "wal.sqlite-shm" || name == "wal.sqlite-wal",
            "an unexpected file appeared beside the database: {name}"
        );
    }
}

#[test]
fn a_wal_database_reads_rows_that_are_only_in_the_wal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.sqlite");
    let conn = Connection::open(&path).expect("create database");
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE t (id INTEGER);
         INSERT INTO t VALUES (1), (2);",
    )
    .expect("populate");
    conn.execute_batch("PRAGMA wal_checkpoint(FULL); INSERT INTO t VALUES (3);")
        .expect("write past the checkpoint");
    assert!(
        dir.path().join("live.sqlite-wal").exists(),
        "the fixture must leave a live -wal"
    );

    let csv = convert_to(&path, OutputFormat::Csv);
    assert_eq!(
        std::fs::read_to_string(csv).unwrap(),
        "id\n1\n2\n3\n",
        "the row that lives only in the -wal was dropped"
    );
    drop(conn);
}
