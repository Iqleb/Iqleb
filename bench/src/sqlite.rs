use crate::{SQLITE_NARROW_COLS, SQLITE_NARROW_ROWS, SQLITE_WIDE_COLS, SQLITE_WIDE_ROWS};
use std::path::{Path, PathBuf};

use rusqlite::{params_from_iter, Connection};

use crate::support::{ensure, Rng};

fn write_sqlite(path: &Path, cols: usize, rows: usize, seed: u64) {
    let mut conn = Connection::open(path).expect("create sqlite corpus");
    let columns = (0..cols)
        .map(|c| format!("c{c:04} INTEGER"))
        .collect::<Vec<_>>()
        .join(", ");
    conn.execute_batch(&format!("CREATE TABLE wide ({columns});"))
        .expect("create sqlite table");
    let placeholders = (0..cols).map(|_| "?").collect::<Vec<_>>().join(",");
    let insert = format!("INSERT INTO wide VALUES ({placeholders})");
    let mut rng = Rng::new(seed);
    let tx = conn.transaction().expect("start sqlite transaction");
    {
        let mut stmt = tx.prepare(&insert).expect("prepare sqlite insert");
        for _ in 0..rows {
            let values: Vec<i64> = (0..cols).map(|_| rng.below(1_000_000) as i64).collect();
            stmt.execute(params_from_iter(values.iter()))
                .expect("insert sqlite row");
        }
    }
    tx.commit().expect("commit sqlite rows");
}

pub fn sqlite_narrow() -> PathBuf {
    ensure("narrow.sqlite", |path| {
        write_sqlite(path, SQLITE_NARROW_COLS, SQLITE_NARROW_ROWS, 14)
    })
}

pub fn sqlite_wide() -> PathBuf {
    ensure("wide.sqlite", |path| {
        write_sqlite(path, SQLITE_WIDE_COLS, SQLITE_WIDE_ROWS, 15)
    })
}

pub fn sqlite_sweep(cols: usize) -> PathBuf {
    ensure(&format!("sweep-{cols:04}.sqlite"), |path| {
        write_sqlite(path, cols, SQLITE_WIDE_ROWS, 100 + cols as u64)
    })
}
