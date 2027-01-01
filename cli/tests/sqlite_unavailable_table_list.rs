use crate::common::{iqleb, stderr_of, stdout_of};
use std::path::{Path, PathBuf};

fn ghost_database(dir: &Path, tables: usize) -> PathBuf {
    let path = dir.join(format!("ghost{tables}.db"));
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE seed (x); PRAGMA writable_schema = ON")
        .unwrap();
    for i in 1..=tables {
        conn.execute_batch(&format!(
            "INSERT INTO sqlite_master (type, name, tbl_name, rootpage, sql) \
             VALUES ('table', 'g{i}', 'g{i}', 0, 'CREATE VIRTUAL TABLE g{i} USING nosuchmod{i}(a)')"
        ))
        .unwrap();
    }
    conn.execute_batch("DROP TABLE seed").unwrap();
    conn.close().unwrap();
    path
}

fn reason(i: usize) -> String {
    format!(
        "'g{i}' needs the SQLite module 'nosuchmod{i}', which this build of Iqleb doesn't include"
    )
}

fn refusal(path: &Path, tables: usize, tail: &str) -> String {
    let listed = (1..=tables.min(3))
        .map(reason)
        .collect::<Vec<_>>()
        .join("; ");
    format!(
        "'{}' contains no data to convert — the database has no tables Iqleb can read, and views \
         aren't converted ({listed}{tail}).",
        path.display()
    )
}

fn refused(path: &Path, extra: &[&str]) -> String {
    let out = iqleb()
        .args(["convert", "--to", "csv", "--output-dir"])
        .arg(path.parent().unwrap().join("out"))
        .arg(path)
        .args(extra)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    format!("{}{}", stdout_of(&out), stderr_of(&out))
}

#[test]
fn unavailable_tables_past_the_listed_three_end_with_the_count_of_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    for (tables, tail) in [(3, ""), (4, "; and 1 more"), (5, "; and 2 more")] {
        let path = ghost_database(dir.path(), tables);
        let text = refused(&path, &[]);
        assert!(
            text.contains(&refusal(&path, tables, tail)),
            "{tables}: {text}"
        );
    }
}

#[test]
fn table_all_names_every_unavailable_table_up_to_the_listed_three() {
    let dir = tempfile::tempdir().unwrap();
    for tables in [1, 2, 3] {
        let path = ghost_database(dir.path(), tables);
        let text = refused(&path, &["--table", "all"]);
        assert!(
            text.contains(&refusal(&path, tables, "")),
            "{tables}: {text}"
        );
    }
    let path = ghost_database(dir.path(), 4);
    let text = refused(&path, &["--table", "all"]);
    assert!(text.contains(&refusal(&path, 4, "; and 1 more")), "{text}");
}
