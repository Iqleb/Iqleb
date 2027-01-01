use super::convert_to;
use iqleb_core::OutputFormat;
use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub fn write_db(dir: &Path, name: &str, sql: &str) -> PathBuf {
    let path = dir.join(name);
    let conn = Connection::open(&path).expect("create test database");
    conn.execute_batch(sql).expect("populate test database");
    conn.close().expect("close test database");
    path
}

pub fn jsonl_rows(path: &Path) -> Vec<serde_json::Value> {
    let jsonl = convert_to(path, OutputFormat::Jsonl);
    std::fs::read_to_string(&jsonl)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

pub const PEOPLE: &str = "
    CREATE TABLE people (id INTEGER, name TEXT, height REAL, note TEXT);
    INSERT INTO people VALUES (1, 'Amina', 1.62, NULL);
    INSERT INTO people VALUES (2, 'Omar', 1.81, 'left-handed');
";
