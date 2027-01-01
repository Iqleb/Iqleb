use crate::common::{iqleb, run_between, run_on, stderr_of, stdout_of};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn database(dir: &Path, name: &str, sql: &str) -> PathBuf {
    let path = dir.join(name);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(sql).unwrap();
    conn.close().unwrap();
    path
}

fn sentence(path: &Path) -> String {
    format!(
        "'{}' contains no data to convert — the database has no tables, and views aren't converted.",
        path.display()
    )
}

fn run(path: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let out = iqleb()
        .args(["convert", "--to", "csv", "--output-dir"])
        .arg(path.parent().unwrap().join("out"))
        .arg(path)
        .args(args)
        .output()
        .unwrap();
    (out.status.code(), stdout_of(&out), stderr_of(&out))
}

fn failure(path: &Path, args: &[&str]) -> Value {
    let (code, stdout, _) = run(path, &[args, &["--json"]].concat());
    assert_eq!(code, Some(1));
    let summary: Value = serde_json::from_str(&stdout).unwrap();
    summary["results"][0].clone()
}

fn empty_databases(dir: &Path) -> Vec<PathBuf> {
    vec![
        database(dir, "dropped.db", "CREATE TABLE t (a); DROP TABLE t"),
        database(dir, "views.db", "CREATE VIEW v AS SELECT 1 AS n"),
        database(
            dir,
            "sequence.db",
            "CREATE TABLE t (id INTEGER PRIMARY KEY AUTOINCREMENT); DROP TABLE t",
        ),
    ]
}

#[test]
fn the_table_all_refusal_of_a_database_without_tables_matches_the_default_refusal() {
    let dir = tempfile::tempdir().unwrap();
    for path in empty_databases(dir.path()) {
        let (code, _, default) = run(&path, &[]);
        assert_eq!(code, Some(1));
        assert!(default.contains(&sentence(&path)), "{default}");
        let (code, _, all) = run(&path, &["--table", "all"]);
        assert_eq!(code, Some(1));
        assert!(all.contains(&sentence(&path)), "{all}");
    }
}

#[test]
fn the_table_all_json_failure_of_a_database_without_tables_matches_the_default_failure() {
    let dir = tempfile::tempdir().unwrap();
    for path in empty_databases(dir.path()) {
        let default = failure(&path, &[]);
        let all = failure(&path, &["--table", "all"]);
        assert_eq!(all["errorKind"], "empty-input");
        assert_eq!(all["error"], sentence(&path));
        assert_eq!(all["errorFields"]["detailTag"], "sqlite-refused");
        assert_eq!(all["errorFields"], default["errorFields"]);
        assert_eq!(all["errorFields"]["path"], path.display().to_string());
    }
}

#[test]
fn the_table_all_dry_run_refusal_of_a_database_without_tables_matches_the_default_refusal() {
    let dir = tempfile::tempdir().unwrap();
    for path in empty_databases(dir.path()) {
        let (code, stdout, stderr) = run(&path, &["--table", "all", "--dry-run"]);
        let text = format!("{stdout}{stderr}");
        assert_eq!(code, Some(1), "{text}");
        assert!(text.contains(&sentence(&path)), "{text}");
    }
}

#[test]
fn a_zero_byte_database_has_the_same_json_failure_with_table_all() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("zero.db");
    std::fs::write(&path, []).unwrap();
    let default = failure(&path, &[]);
    let all = failure(&path, &["--table", "all"]);
    assert_eq!(all["errorKind"], "empty-input");
    assert_eq!(all["errorFields"], default["errorFields"]);
    assert_eq!(all["error"], default["error"]);
}

#[test]
fn table_index_zero_of_a_database_without_tables_says_it_has_no_tables() {
    let dir = tempfile::tempdir().unwrap();
    for path in empty_databases(dir.path()) {
        let (code, _, stderr) = run(&path, &["--table", "0"]);
        assert_eq!(code, Some(1));
        assert!(stderr.contains(&sentence(&path)), "{stderr}");
        let inspect = run_between(&["inspect"], &path, &["--table", "0"]);
        assert!(stderr_of(&inspect).contains(&sentence(&path)));
    }
}

#[test]
fn an_index_past_the_end_of_a_database_with_tables_keeps_its_wording() {
    let dir = tempfile::tempdir().unwrap();
    let path = database(
        dir.path(),
        "two.db",
        "CREATE TABLE a (x); CREATE TABLE b (y)",
    );
    let (code, _, stderr) = run(&path, &["--table", "5"]);
    assert_eq!(code, Some(1));
    assert!(
        stderr.contains("Table index 5 is out of range — this database has 2 tables."),
        "{stderr}"
    );
}

#[test]
fn a_batch_reports_the_same_refusal_for_every_database_without_tables() {
    let dir = tempfile::tempdir().unwrap();
    let paths = empty_databases(dir.path());
    let out = iqleb()
        .args([
            "convert",
            "--to",
            "csv",
            "--table",
            "all",
            "--json",
            "--output-dir",
        ])
        .arg(dir.path().join("out"))
        .args(&paths)
        .output()
        .unwrap();
    let summary: Value = serde_json::from_str(&stdout_of(&out)).unwrap();
    for (result, path) in summary["results"].as_array().unwrap().iter().zip(&paths) {
        assert_eq!(result["errorKind"], "empty-input");
        assert_eq!(result["error"], sentence(path));
    }
}

#[test]
fn a_table_name_in_a_database_without_tables_gets_the_no_tables_refusal() {
    let dir = tempfile::tempdir().unwrap();
    for path in empty_databases(dir.path()) {
        let (code, _, stderr) = run(&path, &["--table", "nosuch"]);
        assert_eq!(code, Some(1));
        assert!(stderr.contains(&sentence(&path)), "{stderr}");
        assert!(!stderr.contains("contains: ."), "{stderr}");
        let inspect = run_between(&["inspect"], &path, &["--table", "nosuch"]);
        assert!(stderr_of(&inspect).contains(&sentence(&path)));
        let failure = failure(&path, &["--table", "nosuch"]);
        assert_eq!(failure["errorKind"], "empty-input");
    }
}

fn unavailable_only(dir: &Path) -> PathBuf {
    let path = database(dir, "ghost.db", "CREATE TABLE seed (x)");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(
        "PRAGMA writable_schema = ON; \
         INSERT INTO sqlite_master (type, name, tbl_name, rootpage, sql) \
         VALUES ('table', 'ghost', 'ghost', 0, \
                 'CREATE VIRTUAL TABLE ghost USING nosuchmod(a)'); \
         DELETE FROM sqlite_master WHERE name = 'seed'",
    )
    .unwrap();
    conn.close().unwrap();
    path
}

fn unavailable_sentence(path: &Path) -> String {
    format!(
        "'{}' contains no data to convert — the database has no tables Iqleb can read, and views \
         aren't converted ('ghost' needs the SQLite module 'nosuchmod', which this build of Iqleb \
         doesn't include).",
        path.display()
    )
}

#[test]
fn a_database_with_only_unavailable_tables_has_one_refusal_for_every_route() {
    let dir = tempfile::tempdir().unwrap();
    let path = unavailable_only(dir.path());
    for args in [
        vec![],
        vec!["--table", "0"],
        vec!["--table", "all"],
        vec!["--table", "other"],
        vec!["--table", "all", "--dry-run"],
    ] {
        let (code, stdout, stderr) = run(&path, &args);
        let text = format!("{stdout}{stderr}");
        assert_eq!(code, Some(1), "{text}");
        assert!(
            text.contains(&unavailable_sentence(&path)),
            "{args:?}: {text}"
        );
        assert!(!text.contains("0 table(s)"), "{text}");
    }
    for args in [vec![], vec!["--table", "0"], vec!["--table", "all"]] {
        let result = failure(&path, &args);
        assert_eq!(result["errorKind"], "empty-input");
        assert_eq!(result["error"], unavailable_sentence(&path));
    }
    let inspect = run_on(&["inspect"], &path);
    assert!(stderr_of(&inspect).contains(&unavailable_sentence(&path)));
}
