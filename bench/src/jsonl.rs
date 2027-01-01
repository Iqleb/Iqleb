use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::json::{
    json_flat_wide, json_long_strings, json_nested, json_records, json_skewed, json_sparse,
};
use crate::support::{create, ensure};

fn unframe_array(source: &Path, destination: &Path) {
    let reader = std::io::BufReader::new(fs::File::open(source).expect("open array corpus file"));
    let mut w = create(destination);
    for line in std::io::BufRead::lines(reader) {
        let line = line.expect("read array corpus line");
        let record = line.strip_suffix(',').unwrap_or(&line);
        if record == "[" || record == "]" {
            continue;
        }
        w.write_all(record.as_bytes()).unwrap();
        w.write_all(b"\n").unwrap();
    }
    w.flush().unwrap();
}

fn jsonl_twin(name: &str, source: impl Fn() -> PathBuf) -> PathBuf {
    ensure(name, |path| unframe_array(&source(), path))
}

pub fn jsonl_records() -> PathBuf {
    jsonl_twin("records.jsonl", json_records)
}

pub fn jsonl_sparse() -> PathBuf {
    jsonl_twin("sparse.jsonl", json_sparse)
}

pub fn jsonl_nested() -> PathBuf {
    jsonl_twin("nested.jsonl", json_nested)
}

pub fn jsonl_skewed() -> PathBuf {
    jsonl_twin("skewed.jsonl", json_skewed)
}

pub fn jsonl_flat_wide() -> PathBuf {
    jsonl_twin("flat-wide.jsonl", json_flat_wide)
}

pub fn jsonl_long_strings() -> PathBuf {
    jsonl_twin("long-strings.jsonl", json_long_strings)
}
