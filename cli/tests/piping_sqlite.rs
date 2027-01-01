#![cfg(unix)]

use crate::common::{listing, run_between, run_with_stdin_env, stderr_of};

fn sqlite_bytes(journal_mode: &str, sql: &str) -> Vec<u8> {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("source.db");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.pragma_update(None, "journal_mode", journal_mode)
        .unwrap();
    conn.execute_batch(sql).unwrap();
    conn.close().unwrap();
    std::fs::read(&db).unwrap()
}

fn stdin_sqlite_leaves_nothing(database: &[u8], succeeds: bool) {
    let temp = tempfile::tempdir().unwrap();
    let out = run_with_stdin_env(
        &[
            "convert", "-", "--from", "sqlite", "--to", "jsonl", "-o", "-",
        ],
        &[("TMPDIR", temp.path().to_str().unwrap())],
        database,
    );
    assert_eq!(
        out.status.success(),
        succeeds,
        "stderr: {}",
        stderr_of(&out)
    );
    let left = listing(temp.path());
    assert!(left.is_empty(), "left in the temp directory: {left:?}");
}

const ONE_ROW: &str = "CREATE TABLE t(a INTEGER); INSERT INTO t VALUES (1);";
const BAD_TEXT: &str = "CREATE TABLE t(a TEXT); INSERT INTO t VALUES (CAST(X'436166E9' AS TEXT));";

#[test]
fn a_wal_database_on_stdin_leaves_no_staged_files_after_success() {
    stdin_sqlite_leaves_nothing(&sqlite_bytes("wal", ONE_ROW), true);
}

#[test]
fn a_wal_database_on_stdin_leaves_no_staged_files_after_a_conversion_failure() {
    stdin_sqlite_leaves_nothing(&sqlite_bytes("wal", BAD_TEXT), false);
}

#[test]
fn a_corrupt_wal_database_on_stdin_leaves_no_staged_files() {
    let mut database = sqlite_bytes("wal", ONE_ROW);
    for byte in &mut database[4096..] {
        *byte = 0xff;
    }
    stdin_sqlite_leaves_nothing(&database, false);
}

#[test]
fn a_rollback_journal_database_on_stdin_leaves_no_staged_files() {
    stdin_sqlite_leaves_nothing(&sqlite_bytes("delete", ONE_ROW), true);
}

#[test]
fn a_wal_database_beside_the_user_keeps_its_sidecars_after_a_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("live.db");
    let writer = rusqlite::Connection::open(&db).unwrap();
    writer.pragma_update(None, "journal_mode", "wal").unwrap();
    writer.execute_batch(ONE_ROW).unwrap();

    let out = run_between(&["convert"], &db, &["--to", "jsonl", "-o", "-"]);

    assert!(out.status.success(), "stderr: {}", stderr_of(&out));
    assert!(dir.path().join("live.db-wal").exists());
    assert!(dir.path().join("live.db-shm").exists());
    drop(writer);
}
