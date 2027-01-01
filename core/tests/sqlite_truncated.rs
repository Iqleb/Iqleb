use crate::common::options::options_for;
use crate::common::{convert_to, write_file};
use iqleb_core::{convert, OutputFormat};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

const ROWS: i64 = 50;

fn write_db(dir: &Path, name: &str, page_size: u32, journal: &str) -> PathBuf {
    let path = dir.join(name);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(&format!(
        "PRAGMA page_size={page_size}; PRAGMA journal_mode={journal};
         CREATE TABLE t(id INTEGER PRIMARY KEY, name TEXT, b BLOB);"
    ))
    .unwrap();
    for i in 0..ROWS {
        conn.execute(
            "INSERT INTO t VALUES (?1, ?2, ?3)",
            rusqlite::params![
                i,
                format!("n{i}").repeat(1 + (i % 20) as usize),
                vec![i as u8; 5]
            ],
        )
        .unwrap();
    }
    conn.close().unwrap();
    path
}

fn cut(dir: &Path, source: &Path, name: &str, drop: usize) -> PathBuf {
    let bytes = std::fs::read(source).unwrap();
    write_file(dir, name, &bytes[..bytes.len() - drop])
}

fn assert_refused_as_cut(path: &Path) {
    let output = path.with_extension("jsonl");
    let options = options_for(OutputFormat::Jsonl);
    for error in [
        convert(path, &output, &options, |_| {}).expect_err("convert must refuse"),
        iqleb_core::inspect(path, None).expect_err("inspect must refuse"),
    ] {
        assert_eq!(error.kind(), "invalid-data", "{error}");
        let message = error.to_string();
        assert!(
            message.contains("shorter than its header says"),
            "{message}"
        );
        assert!(
            message.contains(path.file_name().unwrap().to_str().unwrap()),
            "{message}"
        );
    }
    assert!(!output.exists());
}

fn set_u32(path: &Path, at: usize, value: u32) {
    let mut bytes = std::fs::read(path).unwrap();
    bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn a_file_cut_inside_its_last_page_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let full = write_db(dir.path(), "t.sqlite", 1024, "DELETE");
    for drop in [1, 2, 500, 1023] {
        assert_refused_as_cut(&cut(dir.path(), &full, &format!("cut{drop}.sqlite"), drop));
    }
}

#[test]
fn a_file_cut_on_a_page_boundary_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let full = write_db(dir.path(), "t.sqlite", 1024, "DELETE");
    assert_refused_as_cut(&cut(dir.path(), &full, "cut.sqlite", 1024));
}

#[test]
fn every_page_size_converts_whole_and_is_refused_cut() {
    let dir = tempfile::tempdir().unwrap();
    for page_size in [512, 1024, 2048, 4096, 8192, 16384, 32768, 65536] {
        let full = write_db(
            dir.path(),
            &format!("p{page_size}.sqlite"),
            page_size,
            "DELETE",
        );
        let rows = std::fs::read_to_string(convert_to(&full, OutputFormat::Jsonl)).unwrap();
        assert_eq!(rows.lines().count() as i64, ROWS, "{page_size}");
        assert_refused_as_cut(&cut(dir.path(), &full, &format!("c{page_size}.sqlite"), 1));
    }
}

#[test]
fn a_file_longer_than_its_header_size_converts() {
    let dir = tempfile::tempdir().unwrap();
    let full = write_db(dir.path(), "t.sqlite", 1024, "DELETE");
    let mut bytes = std::fs::read(&full).unwrap();
    bytes.extend_from_slice(&[0; 700]);
    let longer = write_file(dir.path(), "longer.sqlite", bytes);
    let rows = std::fs::read_to_string(convert_to(&longer, OutputFormat::Jsonl)).unwrap();
    assert_eq!(rows.lines().count() as i64, ROWS);
}

#[test]
fn a_header_size_that_is_not_trusted_does_not_refuse() {
    let dir = tempfile::tempdir().unwrap();
    let full = write_db(dir.path(), "t.sqlite", 1024, "DELETE");

    let stale = cut(dir.path(), &full, "stale.sqlite", 1);
    set_u32(&stale, 92, 12345);
    iqleb_core::inspect(&stale, None).expect("stale size is derived from the file length");

    let zero = cut(dir.path(), &full, "zero.sqlite", 1);
    set_u32(&zero, 28, 0);
    iqleb_core::inspect(&zero, None).expect("a zero size is derived from the file length");
}

#[test]
fn a_wal_database_with_a_write_ahead_log_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("w.sqlite");
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0;
         CREATE TABLE t(id INTEGER); INSERT INTO t VALUES (1), (2);",
    )
    .unwrap();
    assert!(dir.path().join("w.sqlite-wal").metadata().unwrap().len() > 0);
    let copy_dir = tempfile::tempdir().unwrap();
    for suffix in ["", "-wal", "-shm"] {
        let name = format!("w.sqlite{suffix}");
        std::fs::copy(dir.path().join(&name), copy_dir.path().join(&name)).unwrap();
    }
    conn.close().unwrap();
    let rows = std::fs::read_to_string(convert_to(
        &copy_dir.path().join("w.sqlite"),
        OutputFormat::Jsonl,
    ))
    .unwrap();
    assert_eq!(rows.lines().count(), 2);
}

#[test]
fn a_checkpointed_wal_database_is_checked_like_any_other() {
    let dir = tempfile::tempdir().unwrap();
    let full = write_db(dir.path(), "w.sqlite", 1024, "WAL");
    assert!(!dir.path().join("w.sqlite-wal").exists());
    assert_refused_as_cut(&cut(dir.path(), &full, "cut.sqlite", 1));
}

#[test]
fn a_cut_file_beside_a_write_ahead_log_is_left_to_sqlite() {
    let dir = tempfile::tempdir().unwrap();
    let full = write_db(dir.path(), "w.sqlite", 1024, "WAL");
    let cut = cut(dir.path(), &full, "cut.sqlite", 1);
    write_file(dir.path(), "cut.sqlite-wal", [0u8; 32]);
    let outcome = iqleb_core::inspect(&cut, None);
    if let Err(error) = outcome {
        assert!(
            !error.to_string().contains("shorter than its header says"),
            "{error}"
        );
    }
}

#[test]
fn a_cut_file_beside_an_empty_write_ahead_log_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let full = write_db(dir.path(), "w.sqlite", 1024, "WAL");
    let cut = cut(dir.path(), &full, "cut.sqlite", 1);
    write_file(dir.path(), "cut.sqlite-wal", []);
    assert_refused_as_cut(&cut);
}
