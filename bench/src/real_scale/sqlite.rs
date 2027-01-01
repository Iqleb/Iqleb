use std::io;
use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection};

use super::rows::{day, iso_date};
use crate::support::{word, Rng};

pub(crate) const TABLES: [&str; 5] = ["accounts", "audit_log", "events", "orders", "products"];
pub(crate) const SCHEMA: [(&str, &str); 8] = [
    ("id", "int64"),
    ("ref_id", "int64"),
    ("amount", "float64"),
    ("label", "utf8"),
    ("note", "utf8"),
    ("payload", "blob"),
    ("flag", "int64"),
    ("created", "utf8"),
];
pub(crate) const COLUMNS: u64 = SCHEMA.len() as u64;

const DEFINITION: &str = "id INTEGER PRIMARY KEY, ref_id INTEGER, amount REAL, label TEXT, \
     note TEXT, payload BLOB, flag INTEGER, created TEXT";

fn values(rng: &mut Rng, id: u64) -> [Value; 8] {
    let payload: Vec<u8> = (0..8 + rng.below(24)).map(|_| rng.next() as u8).collect();
    [
        Value::Integer(id as i64),
        Value::Integer(rng.below(1_000_000) as i64),
        match rng.below(20) {
            0 => Value::Null,
            _ => Value::Real(rng.below(10_000_000) as f64 / 100.0),
        },
        Value::Text(format!("{}-{}", word(rng), rng.below(1_000))),
        match rng.below(10) {
            0 => Value::Null,
            _ => Value::Text(format!("{} {}", word(rng), word(rng))),
        },
        match rng.below(5) {
            0 => Value::Null,
            _ => Value::Blob(payload),
        },
        Value::Integer(rng.below(2) as i64),
        Value::Text(iso_date(day(rng) as i64)),
    ]
}

fn build(path: &Path, rows_per_table: u64, seed: u64) -> rusqlite::Result<()> {
    let mut connection = Connection::open(path)?;
    for (index, table) in TABLES.iter().enumerate() {
        connection.execute_batch(&format!("CREATE TABLE {table} ({DEFINITION});"))?;
        let mut rng = Rng::new(seed.wrapping_add(index as u64));
        let transaction = connection.transaction()?;
        {
            let mut insert = transaction.prepare(&format!(
                "INSERT INTO {table} VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
            ))?;
            for id in 1..=rows_per_table {
                insert.execute(params_from_iter(values(&mut rng, id)))?;
            }
        }
        transaction.commit()?;
    }
    connection.close().map_err(|(_, error)| error)
}

pub(crate) fn sqlite(path: &Path, rows_per_table: u64, seed: u64) -> io::Result<()> {
    build(path, rows_per_table, seed).map_err(io::Error::other)
}
