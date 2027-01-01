use crate::common::sqlite::write_db;
use rusqlite::Connection;
#[cfg(unix)]
use std::env;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;

pub(super) fn write_hot_journal_database(dir: &Path) -> PathBuf {
    let source = dir.join("source");
    std::fs::create_dir(&source).unwrap();
    let db = write_db(
        &source,
        "hot.db",
        "CREATE TABLE t (id INTEGER, pad TEXT);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
         INSERT INTO t SELECT i, hex(randomblob(200)) FROM n;",
    );
    let writer = Connection::open(&db).unwrap();
    writer
        .execute_batch(
            "PRAGMA cache_size=2; PRAGMA synchronous=OFF; BEGIN; UPDATE t SET pad = hex(randomblob(300));",
        )
        .unwrap();
    let journal = source.join("hot.db-journal");
    assert!(journal.metadata().unwrap().len() > 512);
    let copy = dir.join("copy");
    std::fs::create_dir(&copy).unwrap();
    std::fs::copy(&db, copy.join("hot.db")).unwrap();
    std::fs::copy(&journal, copy.join("hot.db-journal")).unwrap();
    drop(writer);
    copy.join("hot.db")
}

#[cfg(unix)]
pub(super) static BINARY_COPIES: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

#[cfg(unix)]
pub(super) struct TestBinaryCopy {
    pub(super) dir: PathBuf,
    pub(super) exe: PathBuf,
}

#[cfg(unix)]
impl TestBinaryCopy {
    pub(super) fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let n = BINARY_COPIES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = env::temp_dir().join(format!("iqleb-sqlite-{}-{n}", std::process::id()));
        std::fs::create_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot create {}: {e}", dir.display()));
        let exe = dir.join("sqlite-test");
        let copy = Self { dir, exe };
        let mode = |path: &Path| std::fs::set_permissions(path, PermissionsExt::from_mode(0o755));
        mode(&copy.dir)
            .and_then(|()| std::fs::copy(env::current_exe().unwrap(), &copy.exe))
            .and_then(|_| mode(&copy.exe))
            .unwrap_or_else(|e| {
                panic!("cannot copy the test binary to {}: {e}", copy.exe.display())
            });
        copy
    }
}

#[cfg(unix)]
impl Drop for TestBinaryCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg(unix)]
pub(super) fn output_retrying_text_file_busy(
    command: &mut Command,
) -> std::io::Result<std::process::Output> {
    output_counting_attempts(command).0
}

#[cfg(unix)]
pub(super) fn output_counting_attempts(
    command: &mut Command,
) -> (std::io::Result<std::process::Output>, u32) {
    const TEXT_FILE_BUSY: i32 = 26;
    let mut attempts = 1;
    loop {
        match command.output() {
            Err(error) if error.raw_os_error() == Some(TEXT_FILE_BUSY) && attempts < 50 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            result => return (result, attempts),
        }
    }
}
