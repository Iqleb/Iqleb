use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use super::rows::{csv_header, Row, Rows};

const BUFFER_BYTES: usize = 1 << 20;

fn stream(
    path: &Path,
    head: &str,
    tail: &str,
    rows: u64,
    seed: u64,
    each: impl Fn(&Row, u64, &mut String),
) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(BUFFER_BYTES, File::create(path)?);
    out.write_all(head.as_bytes())?;
    let mut line = String::new();
    for (index, row) in Rows::new(seed).take(rows as usize).enumerate() {
        line.clear();
        each(&row, index as u64, &mut line);
        out.write_all(line.as_bytes())?;
    }
    out.write_all(tail.as_bytes())?;
    out.flush()
}

pub(crate) fn csv(path: &Path, rows: u64, seed: u64) -> io::Result<()> {
    stream(path, &csv_header(), "", rows, seed, |row, _, out| {
        row.write_csv(out)
    })
}

pub(crate) fn jsonl(path: &Path, rows: u64, seed: u64) -> io::Result<()> {
    stream(path, "", "", rows, seed, |row, _, out| {
        row.write_json(out);
        out.push('\n');
    })
}

pub(crate) fn json_array(path: &Path, rows: u64, seed: u64) -> io::Result<()> {
    stream(path, "[\n", "\n]\n", rows, seed, |row, index, out| {
        if index > 0 {
            out.push_str(",\n");
        }
        row.write_json(out);
    })
}
