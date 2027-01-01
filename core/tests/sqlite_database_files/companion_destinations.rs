use crate::common::dirs::names as files_in;
use crate::common::options::options_for;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

fn wal_only_row_fixture(dir: &Path) -> (PathBuf, PathBuf) {
    let origin = dir.join("origin");
    std::fs::create_dir(&origin).unwrap();
    let db = origin.join("live.db");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA wal_autocheckpoint=0;
         CREATE TABLE t (id INTEGER);
         INSERT INTO t VALUES (1), (2);
         PRAGMA wal_checkpoint(TRUNCATE);
         INSERT INTO t VALUES (3);",
    )
    .unwrap();
    let selected = dir.join("selected");
    std::fs::create_dir(&selected).unwrap();
    std::fs::copy(&db, selected.join("live.db")).unwrap();
    std::fs::copy(origin.join("live.db-wal"), selected.join("live.db-wal")).unwrap();
    drop(conn);
    (selected.join("live.db"), selected.join("live.db-wal"))
}

fn assert_wal_rows_survive(db: &Path) {
    let csv = db.with_file_name("verify.csv");
    convert(db, &csv, &csv_options(), |_| {}).expect("the source must still convert");
    assert_eq!(std::fs::read_to_string(csv).unwrap(), "id\n1\n2\n3\n");
}

fn csv_options() -> ConvertOptions {
    options_for(OutputFormat::Csv)
}

#[test]
fn a_destination_equal_to_the_source_wal_is_refused_and_the_wal_survives() {
    let dir = tempfile::tempdir().unwrap();
    let (db, wal) = wal_only_row_fixture(dir.path());
    let selected = db.parent().unwrap();
    let db_before = std::fs::read(&db).unwrap();
    let wal_before = std::fs::read(&wal).unwrap();
    let names_before = files_in(selected);

    let err =
        convert(&db, &wal, &csv_options(), |_| {}).expect_err("the -wal is part of the input");

    assert_eq!(err.kind(), "output-is-input", "{err}");
    assert_eq!(std::fs::read(&db).unwrap(), db_before);
    assert_eq!(std::fs::read(&wal).unwrap(), wal_before);
    assert_eq!(files_in(selected), names_before);
    assert_wal_rows_survive(&db);
}

#[test]
fn a_destination_equal_to_any_sqlite_companion_is_refused_without_creating_it() {
    let dir = tempfile::tempdir().unwrap();
    let (db, _wal) = wal_only_row_fixture(dir.path());
    let selected = db.parent().unwrap();
    for suffix in ["-shm", "-journal"] {
        let destination = selected.join(format!("live.db{suffix}"));
        let names_before = files_in(selected);

        let err = convert(&db, &destination, &csv_options(), |_| {})
            .expect_err("a SQLite companion is part of the input");

        assert_eq!(err.kind(), "output-is-input", "{suffix}: {err}");
        assert_eq!(files_in(selected), names_before, "{suffix}");
    }
    assert_wal_rows_survive(&db);
}

#[test]
fn a_differently_spelled_source_wal_destination_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (db, wal) = wal_only_row_fixture(dir.path());
    let selected = db.parent().unwrap();
    let wal_before = std::fs::read(&wal).unwrap();
    let alias = selected
        .join("..")
        .join("selected")
        .join(".")
        .join("live.db-wal");

    let err = convert(&db, &alias, &csv_options(), |_| {}).expect_err("an alias of the -wal");

    assert_eq!(err.kind(), "output-is-input", "{err}");
    assert_eq!(std::fs::read(&wal).unwrap(), wal_before);
    #[cfg(windows)]
    {
        let upper = selected.join("LIVE.DB-WAL");
        let err = convert(&db, &upper, &csv_options(), |_| {}).expect_err("a case alias");
        assert_eq!(err.kind(), "output-is-input", "{err}");
        assert_eq!(std::fs::read(&wal).unwrap(), wal_before);
    }
    assert_wal_rows_survive(&db);
}

#[test]
fn a_skip_existing_run_aimed_at_the_source_wal_leaves_it_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let (db, wal) = wal_only_row_fixture(dir.path());
    let wal_before = std::fs::read(&wal).unwrap();

    let _ = iqleb_core::convert_on_existing(
        &db,
        &wal,
        &csv_options(),
        iqleb_core::OnExisting::Preserve,
        &iqleb_core::ConversionCancellation::new(),
        |_| {},
    );

    assert_eq!(std::fs::read(&wal).unwrap(), wal_before);
    assert_wal_rows_survive(&db);
}

#[test]
fn a_destination_beside_the_database_that_is_not_a_companion_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let (db, _wal) = wal_only_row_fixture(dir.path());
    let destination = db.with_file_name("live.db-export.csv");

    convert(&db, &destination, &csv_options(), |_| {}).expect("an unrelated destination converts");

    assert_eq!(
        std::fs::read_to_string(destination).unwrap(),
        "id\n1\n2\n3\n"
    );
}
