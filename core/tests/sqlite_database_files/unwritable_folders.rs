use super::support::*;
use crate::common::dirs::names as files_in;
use crate::common::inspect;
use crate::common::options::options_for;
use crate::common::sqlite::write_db;
use iqleb_core::{convert, OutputFormat};
use rusqlite::Connection;
use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

struct WriteDenied(PathBuf);

impl Drop for WriteDenied {
    fn drop(&mut self) {
        restore_writes(&self.0);
    }
}

#[cfg(unix)]
fn restore_writes(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
}

#[cfg(windows)]
fn restore_writes(dir: &Path) {
    let user = env::var("USERNAME").unwrap();
    let _ = Command::new("icacls")
        .arg(dir)
        .args(["/remove:d", &user])
        .output();
}

#[cfg(not(any(unix, windows)))]
fn restore_writes(_dir: &Path) {}

#[cfg(unix)]
fn forbid_writes(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
}

#[cfg(windows)]
fn forbid_writes(dir: &Path) {
    let user = env::var("USERNAME").unwrap();
    let status = Command::new("icacls")
        .arg(dir)
        .args(["/deny", &format!("{user}:(WD,AD)")])
        .output()
        .unwrap()
        .status;
    assert!(status.success(), "icacls could not deny writes");
}

#[cfg(not(any(unix, windows)))]
fn forbid_writes(_dir: &Path) {}

fn deny_writes(dir: &Path) -> Option<WriteDenied> {
    forbid_writes(dir);
    let denied = WriteDenied(dir.to_path_buf());
    let probe = dir.join("write-probe");
    if std::fs::File::create(&probe).is_ok() {
        let _ = std::fs::remove_file(&probe);
        return None;
    }
    Some(denied)
}

#[cfg(unix)]
const UNPRIVILEGED_CHILD: &str = "IQLEB_SQLITE_UNPRIVILEGED_CHILD";

#[cfg(unix)]
fn rerun_without_privileges() {
    use std::os::unix::process::CommandExt;
    let test = std::thread::current().name().unwrap().to_string();
    if env::var_os(UNPRIVILEGED_CHILD).is_some() {
        return eprintln!("SKIPPED {test}: folder permissions do not apply to this user");
    }
    let copy = TestBinaryCopy::new();
    let output = output_retrying_text_file_busy(
        Command::new(&copy.exe)
            .args(["--exact", &test, "--include-ignored", "--nocapture"])
            .env(UNPRIVILEGED_CHILD, "1")
            .uid(65534)
            .gid(65534),
    );
    match output {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "{test} failed as uid 65534: {text}"
            );
            assert!(!text.contains("SKIPPED"), "{text}");
        }
        Err(error) => panic!(
            "{test} runs as root and cannot start the copy {} as uid 65534: {error}; the temp directory must be traversable by uid 65534",
            copy.exe.display()
        ),
    }
}

#[cfg(not(unix))]
fn rerun_without_privileges() {
    eprintln!("SKIPPED: folder permissions do not apply to this user");
}

fn write_wal_database(dir: &Path, name: &str) -> PathBuf {
    write_db(
        dir,
        name,
        "PRAGMA journal_mode=WAL;
         CREATE TABLE t (a INTEGER, b TEXT);
         INSERT INTO t VALUES (0, 'x0'), (1, 'x1'), (2, 'x2'), (3, 'x3'), (4, 'x4');",
    )
}

fn assert_wal_database_converts_from_unwritable_folder(name: &str) {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("shared");
    std::fs::create_dir(&shared).unwrap();
    let db = write_wal_database(&shared, name);
    assert_eq!(files_in(&shared), vec![name.to_string()]);
    let Some(_denied) = deny_writes(&shared) else {
        return rerun_without_privileges();
    };

    let output = dir.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    convert(&db, &output, &options, |_| {}).expect("the database should convert");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "a,b\n0,x0\n1,x1\n2,x2\n3,x3\n4,x4\n"
    );
    assert_eq!(inspect(&db).columns[0].name, "a");
    assert_eq!(files_in(&shared), vec![name.to_string()]);
}

#[test]
fn a_wal_database_with_no_wal_file_converts_from_a_folder_that_cannot_be_written() {
    assert_wal_database_converts_from_unwritable_folder("app.db");
}

#[test]
fn a_wal_database_whose_name_looks_like_a_uri_converts_from_a_folder_that_cannot_be_written() {
    assert_wal_database_converts_from_unwritable_folder("we ird#%41 &name.db");
}

#[cfg(windows)]
#[test]
fn a_wal_database_at_a_long_path_converts_from_a_folder_that_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut shared = dir.path().to_path_buf();
    for i in 0..5 {
        shared.push(format!("nested{i}{}", "x".repeat(45)));
    }
    std::fs::create_dir_all(&shared).unwrap();
    let seed = write_wal_database(dir.path(), "seed.db");
    let db = shared.join("app.db");
    std::fs::copy(&seed, &db).unwrap();
    assert!(db.to_str().unwrap().len() > 260);
    assert_eq!(
        files_in(dir.path()),
        vec![
            "nested0".to_string() + &"x".repeat(45),
            "seed.db".to_string()
        ]
    );
    assert_eq!(files_in(&shared), vec!["app.db".to_string()]);
    let before = std::fs::read(&db).unwrap();
    let Some(_denied) = deny_writes(&shared) else {
        return rerun_without_privileges();
    };

    let output = dir.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    convert(&db, &output, &options, |_| {}).expect("the database should convert");
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "a,b
0,x0
1,x1
2,x2
3,x3
4,x4
"
    );
    assert_eq!(inspect(&db).columns[0].name, "a");
    assert_eq!(files_in(&shared), vec!["app.db".to_string()]);
    assert_eq!(std::fs::read(&db).unwrap(), before);
}

#[test]
fn a_wal_database_with_a_wal_file_is_refused_from_a_folder_that_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let db = source.join("live.db");
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         CREATE TABLE t (id INTEGER);
         INSERT INTO t VALUES (1), (2);
         PRAGMA wal_checkpoint(FULL);
         INSERT INTO t VALUES (3);",
    )
    .unwrap();
    let wal = source.join("live.db-wal");
    assert!(wal.metadata().unwrap().len() > 0);
    let shared = dir.path().join("shared");
    std::fs::create_dir(&shared).unwrap();
    std::fs::copy(&db, shared.join("live.db")).unwrap();
    std::fs::copy(&wal, shared.join("live.db-wal")).unwrap();
    drop(conn);
    let Some(_denied) = deny_writes(&shared) else {
        return rerun_without_privileges();
    };

    let err = iqleb_core::inspect(&shared.join("live.db"), None).expect_err("needs a -shm file");
    assert_eq!(err.kind(), "read-failed");
    let text = err.to_string();
    assert!(text.contains("-shm"), "{text}");
    assert!(text.contains("folder you can write to"), "{text}");
    assert!(!text.contains("unable to open database file"), "{text}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_wal_database_in_a_non_utf8_read_only_folder_names_the_shm_file() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join(std::ffi::OsStr::from_bytes(b"shared_\xff"));
    std::fs::create_dir(&shared).unwrap();
    let db = write_wal_database(&shared, "app.db");
    let Some(_denied) = deny_writes(&shared) else {
        return rerun_without_privileges();
    };

    let err =
        iqleb_core::inspect(&db, None).expect_err("the immutable fallback needs a UTF-8 path");
    assert_eq!(err.kind(), "read-failed");
    let text = err.to_string();
    assert!(text.contains("-shm"), "{text}");
    assert!(text.contains("folder you can write to"), "{text}");
    assert!(!text.contains("readonly database"), "{text}");
}

#[test]
fn a_database_with_an_unfinished_journal_is_refused_from_a_folder_that_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_hot_journal_database(dir.path());
    let folder = db.parent().unwrap();
    let before = files_in(folder);
    let Some(_denied) = deny_writes(folder) else {
        return rerun_without_privileges();
    };

    let text = iqleb_core::inspect(&db, None)
        .expect_err("hot journal")
        .to_string();
    assert!(text.contains("journal"), "{text}");
    assert!(!text.contains("readonly database"), "{text}");
    assert_eq!(files_in(folder), before);
}

#[test]
fn a_rollback_journal_database_converts_from_a_folder_that_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let shared = dir.path().join("shared");
    std::fs::create_dir(&shared).unwrap();
    let db = write_db(
        &shared,
        "app.db",
        "CREATE TABLE t (a INTEGER); INSERT INTO t VALUES (1), (2);",
    );
    let Some(_denied) = deny_writes(&shared) else {
        return rerun_without_privileges();
    };

    assert_eq!(inspect(&db).columns[0].name, "a");
    assert_eq!(files_in(&shared), vec!["app.db".to_string()]);
}
