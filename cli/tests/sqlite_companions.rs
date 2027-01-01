#[cfg(unix)]
use crate::common::run_in;
use crate::common::{inspect_json, iqleb, no_staging_file_remains, stderr_of, stdout_of};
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

fn convert_to(db: &Path, destination: &Path, extra: &[&str]) -> std::process::Output {
    iqleb()
        .args(["convert", "--to", "csv", "--json", "-o"])
        .arg(destination)
        .args(extra)
        .arg(db)
        .output()
        .expect("run iqleb")
}

fn assert_source_still_reads_every_row(db: &Path) {
    let exported = db.with_file_name("after.csv");
    let output = convert_to(db, &exported, &[]);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(std::fs::read_to_string(exported).unwrap(), "id\n1\n2\n3\n");
    let parsed = inspect_json(db);
    assert_eq!(parsed["rowCount"], 3);
}

#[test]
fn converting_onto_the_source_wal_is_refused_and_the_wal_survives() {
    let dir = tempfile::tempdir().unwrap();
    let (db, wal) = wal_only_row_fixture(dir.path());
    let db_before = std::fs::read(&db).unwrap();
    let wal_before = std::fs::read(&wal).unwrap();

    let output = convert_to(&db, &wal, &[]);

    assert!(!output.status.success(), "stdout: {}", stdout_of(&output));
    assert!(format!("{}{}", stdout_of(&output), stderr_of(&output))
        .contains("Pick a different output path."),);
    assert_eq!(std::fs::read(&db).unwrap(), db_before);
    assert_eq!(std::fs::read(&wal).unwrap(), wal_before);
    assert!(no_staging_file_remains(db.parent().unwrap()));
    assert_source_still_reads_every_row(&db);
}

#[test]
fn skip_existing_aimed_at_the_source_wal_leaves_it_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let (db, wal) = wal_only_row_fixture(dir.path());
    let wal_before = std::fs::read(&wal).unwrap();

    let _ = convert_to(&db, &wal, &["--skip-existing"]);

    assert_eq!(std::fs::read(&wal).unwrap(), wal_before);
    assert!(no_staging_file_remains(db.parent().unwrap()));
    assert_source_still_reads_every_row(&db);
}

#[cfg(unix)]
fn write_value_db(dir: &Path, name: &str, table: &str, value: i64) {
    let conn = Connection::open(dir.join(name)).unwrap();
    conn.execute_batch(&format!(
        "CREATE TABLE {table} (a INTEGER); INSERT INTO {table} VALUES ({value});"
    ))
    .unwrap();
}

#[cfg(unix)]
fn assert_relative_name_reads_that_file(name: &str, other: &str) {
    let dir = tempfile::tempdir().unwrap();
    write_value_db(dir.path(), name, "t", 111);
    write_value_db(dir.path(), other, "u", 222);

    let converted = run_in(dir.path(), &["convert", "--to", "csv", "-o", "-", name]);
    assert!(
        converted.status.success(),
        "stderr: {}",
        stderr_of(&converted)
    );
    assert_eq!(stdout_of(&converted), "a\n111\n", "{name}");

    let inspected = run_in(dir.path(), &["inspect", "--json", name]);
    assert!(
        inspected.status.success(),
        "stderr: {}",
        stderr_of(&inspected)
    );
    let parsed: serde_json::Value = serde_json::from_str(&stdout_of(&inspected)).unwrap();
    assert_eq!(parsed["rowCount"], 1, "{name}");
    assert_eq!(parsed["columns"][0]["stats"]["max"], "111", "{name}");

    let listed = run_in(dir.path(), &["inspect", "--list-tables", "--json", name]);
    assert!(listed.status.success(), "stderr: {}", stderr_of(&listed));
    let tables = stdout_of(&listed);
    assert!(
        tables.contains("\"t\"") && !tables.contains("\"u\""),
        "{name}"
    );
}

#[cfg(unix)]
#[test]
fn a_relative_name_starting_with_file_colon_reads_that_file_not_a_uri_target() {
    assert_relative_name_reads_that_file("file:sales.db", "sales.db");
}

#[cfg(unix)]
#[test]
fn a_relative_name_with_percent_escapes_after_file_colon_is_read_literally() {
    assert_relative_name_reads_that_file("file:a%41.db", "aA.db");
}

#[cfg(unix)]
#[test]
fn a_relative_name_with_a_query_after_file_colon_is_read_literally() {
    assert_relative_name_reads_that_file("file:q.db?x=1.db", "q.db");
}
