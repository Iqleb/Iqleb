mod common;

#[path = "sqlite_database_files/companion_destinations.rs"]
mod companion_destinations;
#[path = "sqlite_database_files/hot_journal.rs"]
mod hot_journal;
#[path = "sqlite_database_files/read_only_access.rs"]
mod read_only_access;
#[path = "sqlite_database_files/support.rs"]
mod support;
#[cfg(unix)]
#[path = "sqlite_database_files/test_binary_copy.rs"]
mod test_binary_copy;
#[path = "sqlite_database_files/unwritable_folders.rs"]
mod unwritable_folders;

use crate::common::options::options_for;
use crate::common::sqlite::{write_db, PEOPLE};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use rusqlite::Connection;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const WORKER_EXIT_CHILD: &str = "IQLEB_SQLITE_WORKER_EXIT_CHILD";

const WORKER_EXIT_INPUT: &str = "IQLEB_SQLITE_WORKER_EXIT_INPUT";

const WORKER_EXIT_OUTPUT: &str = "IQLEB_SQLITE_WORKER_EXIT_OUTPUT";

const WORKER_EXIT_KEY: &str = "IQLEB_SQLITE_TEST_EXIT_BEFORE_PUMP";

const INTERLEAVE_CHILD: &str = "IQLEB_SQLITE_INTERLEAVE_CHILD";

const INTERLEAVE_INPUT: &str = "IQLEB_SQLITE_INTERLEAVE_INPUT";

const INTERLEAVE_OUTPUT: &str = "IQLEB_SQLITE_INTERLEAVE_OUTPUT";

const PAUSE_MARKER_KEY: &str = "IQLEB_SQLITE_TEST_PAUSE_AFTER_DISCOVERY";

#[test]
fn sqlite_worker_exit_is_a_conversion_failure() {
    if env::var(WORKER_EXIT_CHILD).as_deref() == Ok("1") {
        let input = PathBuf::from(env::var(WORKER_EXIT_INPUT).expect("child needs input"));
        let output = PathBuf::from(env::var(WORKER_EXIT_OUTPUT).expect("child needs output"));
        let err = convert(&input, &output, &ConvertOptions::default(), |_| {})
            .expect_err("worker exit without completion must fail");
        assert_eq!(err.kind(), "read-failed");
        assert!(!err.to_string().is_empty());
        assert!(!err.to_string().contains("Failed while reading '':"));
        assert!(
            err.to_string().contains("SQLite worker"),
            "unexpected error: {err}"
        );
        match &err {
            iqleb_core::IqlebError::ReadFailed { path, .. } => {
                assert_eq!(path, &input.display().to_string());
            }
            other => panic!("expected ReadFailed, got {other:?}"),
        }
        assert_eq!(std::fs::read(output).unwrap(), b"old complete output");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = write_db(dir.path(), "worker-exit.sqlite", PEOPLE);
    let output = dir.path().join("out.csv");
    std::fs::write(&output, b"old complete output").unwrap();
    let status = Command::new(env::current_exe().expect("test binary path"))
        .arg("--exact")
        .arg("sqlite_worker_exit_is_a_conversion_failure")
        .arg("--nocapture")
        .env(WORKER_EXIT_CHILD, "1")
        .env(WORKER_EXIT_INPUT, &input)
        .env(WORKER_EXIT_OUTPUT, &output)
        .env(WORKER_EXIT_KEY, "1")
        .status()
        .expect("spawn conversion child");
    assert!(status.success(), "conversion child failed");
}

fn wait_for_file(path: &Path) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !path.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for {}",
            path.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn interleave(test_name: &str, setup: &str, write: impl FnOnce(&Connection)) {
    if env::var(INTERLEAVE_CHILD).as_deref() == Ok("1") {
        let input = PathBuf::from(env::var(INTERLEAVE_INPUT).expect("child needs input"));
        let output = PathBuf::from(env::var(INTERLEAVE_OUTPUT).expect("child needs output"));
        let options = options_for(OutputFormat::Csv);
        convert(&input, &output, &options, |_| {})
            .expect("conversion must succeed despite the concurrent writer");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = write_db(dir.path(), "interleave.sqlite", setup);
    let output = dir.path().join("out.csv");
    let marker = dir.path().join("go");
    let mut child = Command::new(env::current_exe().expect("test binary path"))
        .args(["--exact", test_name, "--nocapture"])
        .env(INTERLEAVE_CHILD, "1")
        .env(INTERLEAVE_INPUT, &input)
        .env(INTERLEAVE_OUTPUT, &output)
        .env(PAUSE_MARKER_KEY, &marker)
        .spawn()
        .expect("spawn conversion child");
    wait_for_file(&marker.with_extension("ready"));

    write(&Connection::open(&input).expect("open concurrent writer connection"));

    std::fs::write(&marker, b"go").expect("signal child to continue");
    let status = child.wait().expect("wait for conversion child");
    assert!(status.success(), "conversion child failed: {status:?}");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "id,value\n1,10\n2,20\n",
        "the reader must see its transaction-start snapshot, not the concurrent write"
    );
}

#[test]
fn a_concurrent_wal_write_between_discovery_and_pump_does_not_affect_the_read_snapshot() {
    interleave(
        "a_concurrent_wal_write_between_discovery_and_pump_does_not_affect_the_read_snapshot",
        "PRAGMA journal_mode=WAL;
         CREATE TABLE t (id INTEGER, value INTEGER);
         INSERT INTO t VALUES (1, 10), (2, 20);",
        |writer| {
            writer
                .execute("INSERT INTO t VALUES (3, 'not-an-integer')", [])
                .expect("concurrent write commits");
        },
    );
}

#[test]
fn a_concurrent_write_in_rollback_journal_mode_is_locked_out_until_the_read_finishes() {
    interleave(
        "a_concurrent_write_in_rollback_journal_mode_is_locked_out_until_the_read_finishes",
        "CREATE TABLE t (id INTEGER, value INTEGER);
         INSERT INTO t VALUES (1, 10), (2, 20);",
        |writer| {
            let busy = writer.execute("INSERT INTO t VALUES (3, 30)", []);
            assert!(
                matches!(
                    busy,
                    Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::DatabaseBusy
                ),
                "a writer must be locked out while the read transaction holds its snapshot, got {busy:?}"
            );
        },
    );
}
