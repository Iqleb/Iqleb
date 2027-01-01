use crate::common::{convert_in, run_on_two, stderr_of, stdout_of, write_file};
use rusqlite::Connection;
use std::path::Path;
use std::process::Output;

const CONTENT: &str = "a,b\n1,x\n2,y\n";

fn run(dir: &Path, args: &[&str]) -> Output {
    convert_in(dir, &[args, &["--skip-existing"]].concat())
}

fn assert_refused(dir: &Path, args: &[&str]) {
    let output = run(dir, args);
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    assert!(
        stderr_of(&output).contains("same as the input file"),
        "{args:?}: {}",
        stderr_of(&output)
    );
    assert!(!stdout_of(&output).contains("skipped"), "{args:?}");
    assert_eq!(
        std::fs::read(dir.join("data.parquet")).unwrap(),
        original(dir),
        "{args:?}"
    );
}

fn original(dir: &Path) -> Vec<u8> {
    std::fs::read(dir.join("original.bin")).unwrap()
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "source.csv", CONTENT);
    let output = run_on_two(
        &["convert", "--to", "parquet", "-o"],
        dir.path().join("data.parquet"),
        &csv,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    std::fs::remove_file(csv).unwrap();
    let bytes = std::fs::read(dir.path().join("data.parquet")).unwrap();
    std::fs::write(dir.path().join("original.bin"), bytes).unwrap();
    dir
}

#[test]
fn every_spelling_of_the_input_path_is_refused() {
    let dir = fixture();
    let absolute = dir.path().canonicalize().unwrap().join("data.parquet");
    for args in [
        &["-o", "data.parquet"][..],
        &["-o", "./data.parquet"],
        &["-o", absolute.to_str().unwrap()],
        &["--output-dir", "."],
    ] {
        let selected = &["data.parquet", "--to", "parquet"][..];
        assert_refused(dir.path(), &[selected, args].concat());
    }
}

#[cfg(unix)]
#[test]
fn a_path_through_a_symlinked_directory_is_refused() {
    let dir = fixture();
    std::os::unix::fs::symlink(".", dir.path().join("link")).unwrap();
    assert_refused(
        dir.path(),
        &["data.parquet", "--to", "parquet", "-o", "link/data.parquet"],
    );
    assert_refused(
        dir.path(),
        &["data.parquet", "--to", "parquet", "--output-dir", "link"],
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_to_the_input_is_refused() {
    let dir = fixture();
    std::os::unix::fs::symlink("data.parquet", dir.path().join("alias.parquet")).unwrap();
    assert_refused(
        dir.path(),
        &["data.parquet", "--to", "parquet", "-o", "alias.parquet"],
    );
}

#[test]
fn json_reports_a_failed_entry_with_the_error_kind() {
    let dir = fixture();
    let output = run(
        dir.path(),
        &[
            "data.parquet",
            "--to",
            "parquet",
            "-o",
            "data.parquet",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
    assert_eq!(report["skipped"], 0);
    assert_eq!(report["failed"], 1);
    assert_eq!(report["results"][0]["status"], "failed");
    assert_eq!(report["results"][0]["errorKind"], "output-is-input");
}

#[test]
fn a_selected_input_listed_twice_is_refused() {
    let dir = fixture();
    assert_refused(
        dir.path(),
        &[
            "data.parquet",
            "data.parquet",
            "--to",
            "parquet",
            "--output-dir",
            ".",
        ],
    );
}

#[test]
fn an_output_that_is_another_selected_input_is_refused() {
    let dir = fixture();
    write_file(dir.path(), "data.csv", CONTENT);
    let output = run(dir.path(), &["data.csv", "data.parquet", "--to", "parquet"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("overwrite selected input"));
}

#[test]
fn an_existing_output_that_is_not_an_input_is_still_skipped() {
    let dir = fixture();
    write_file(dir.path(), "other.csv", "kept\n");
    let output = run(
        dir.path(),
        &["data.parquet", "--to", "parquet", "-o", "other.csv"],
    );
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout_of(&output).contains("skipped: already exists"));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("other.csv")).unwrap(),
        "kept\n"
    );
}

#[test]
fn a_sqlite_companion_of_the_input_is_refused() {
    for suffix in ["-wal", "-shm", "-journal"] {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("d.db");
        Connection::open(&db)
            .unwrap()
            .execute_batch("CREATE TABLE t (id INTEGER); INSERT INTO t VALUES (1);")
            .unwrap();
        let companion = dir.path().join(format!("d.db{suffix}"));
        std::fs::write(&companion, b"companion bytes").unwrap();
        let output = run(
            dir.path(),
            &[
                "d.db",
                "--to",
                "csv",
                "-o",
                companion.file_name().unwrap().to_str().unwrap(),
                "--json",
            ],
        );
        assert_eq!(output.status.code(), Some(1), "{suffix}");
        let report: serde_json::Value = serde_json::from_str(&stdout_of(&output)).unwrap();
        assert_eq!(report["skipped"], 0, "{suffix}");
        assert_eq!(report["results"][0]["status"], "failed", "{suffix}");
        assert_eq!(
            report["results"][0]["errorKind"], "output-is-input",
            "{suffix}"
        );
        assert_eq!(std::fs::read(&companion).unwrap(), b"companion bytes");
    }
}
