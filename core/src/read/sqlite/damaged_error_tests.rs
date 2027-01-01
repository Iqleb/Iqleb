use super::errors::damaged_error;
use rusqlite::ffi;
use std::path::Path;

fn failure(code: i32, message: Option<&str>) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(ffi::Error::new(code), message.map(str::to_owned))
}

#[test]
fn corrupt_not_a_database_unsupported_format_and_utf8_errors_are_damage() {
    let invalid = vec![0xFF_u8];
    let utf8 = std::str::from_utf8(&invalid).unwrap_err();
    for error in [
        failure(ffi::SQLITE_CORRUPT, None),
        failure(ffi::SQLITE_NOTADB, None),
        failure(ffi::SQLITE_ERROR, Some("unsupported file format")),
        rusqlite::Error::Utf8Error(0, utf8),
    ] {
        let refused = damaged_error(Path::new("a.db"), &error).expect("damage");
        assert_eq!(refused.kind(), "invalid-data", "{error}");
        assert!(
            format!("{:?}", refused.fields()).contains("sqlite-database-damaged"),
            "{error}"
        );
    }
}

#[test]
fn a_busy_database_and_other_failures_are_not_damage() {
    for error in [
        failure(ffi::SQLITE_BUSY, Some("database is locked")),
        failure(ffi::SQLITE_LOCKED, None),
        failure(ffi::SQLITE_ERROR, Some("SQL logic error")),
        failure(ffi::SQLITE_READONLY, None),
        rusqlite::Error::QueryReturnedNoRows,
    ] {
        assert!(
            damaged_error(Path::new("a.db"), &error).is_none(),
            "{error}"
        );
    }
}
