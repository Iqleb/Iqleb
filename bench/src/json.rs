use crate::{
    FLAT_WIDE_COLS, FLAT_WIDE_ROWS, JSON_ROWS, LONG_STRING_BYTES, LONG_STRING_ROWS, NESTED_DEPTH,
    NESTED_ROWS, SKEWED_ROWS, SPARSE_FIELDS, SPARSE_ROWS, WIDE_JSON_FIELDS, WIDE_JSON_ROWS,
};
use std::fs::File;
use std::io::{BufWriter, Write as _};
use std::path::PathBuf;

use iqleb_core::OutputFormat;

use crate::support::{convert_to, converted, create, date, ensure, scratch_dir, word, Rng};

fn json_array(
    name: &str,
    seed: u64,
    rows: usize,
    mut record: impl FnMut(&mut BufWriter<File>, &mut Rng, usize),
) -> PathBuf {
    ensure(name, |path| {
        let mut w = create(path);
        let mut rng = Rng::new(seed);
        for i in 0..rows {
            w.write_all(if i == 0 { b"[\n" } else { b",\n" }).unwrap();
            record(&mut w, &mut rng, i);
        }
        w.write_all(b"\n]\n").unwrap();
        w.flush().unwrap();
    })
}

pub fn json_records() -> PathBuf {
    json_array("records.json", 5, JSON_ROWS, |w, rng, i| {
        let score = rng.below(100_000) as f64 / 100.0;
        let note = if i % 7 == 0 {
            "null".to_string()
        } else {
            format!("\"{} {}\"", word(rng), word(rng))
        };
        write!(
            w,
            "{{\"id\":{i},\"name\":\"{}_{}\",\"score\":{score},\"active\":{},\"joined\":\"{}\",\"note\":{note}}}",
            word(rng),
            rng.below(10_000),
            i % 2 == 0,
            date(rng),
        )
        .unwrap();
    })
}

pub fn json_sparse() -> PathBuf {
    json_array("sparse.json", 8, SPARSE_ROWS, |w, rng, i| {
        write!(w, "{{\"id\":{i}").unwrap();
        for f in 0..SPARSE_FIELDS {
            if rng.below(100) < 15 {
                write!(w, ",\"opt{f}\":\"{}\"", word(rng)).unwrap();
            } else {
                write!(w, ",\"opt{f}\":null").unwrap();
            }
        }
        w.write_all(b"}").unwrap();
    })
}

pub fn json_wide() -> PathBuf {
    json_array("wide.json", 9, WIDE_JSON_ROWS, |w, rng, i| {
        write!(w, "{{\"id\":{i}").unwrap();
        for f in 0..WIDE_JSON_FIELDS {
            match f % 3 {
                0 => write!(w, ",\"f{f}\":{}", rng.below(1_000_000)).unwrap(),
                1 => write!(w, ",\"f{f}\":\"{}\"", word(rng)).unwrap(),
                _ => write!(w, ",\"f{f}\":{}", f % 2 == 0).unwrap(),
            }
        }
        w.write_all(b"}").unwrap();
    })
}

fn write_nested_chain(w: &mut impl std::io::Write, remaining: u32, rng: &mut Rng) {
    write!(w, "{{\"value\":\"{}\"", word(rng)).unwrap();
    if remaining > 0 {
        w.write_all(b",\"child\":").unwrap();
        write_nested_chain(w, remaining - 1, rng);
    }
    w.write_all(b"}").unwrap();
}

pub fn json_nested() -> PathBuf {
    json_array("nested.json", 10, NESTED_ROWS, |w, rng, i| {
        write!(w, "{{\"id\":{i},\"root\":").unwrap();
        write_nested_chain(w, NESTED_DEPTH, rng);
        w.write_all(b"}").unwrap();
    })
}

pub fn json_skewed() -> PathBuf {
    json_array("skewed.json", 11, SKEWED_ROWS, |w, rng, i| {
        let tag_count = if rng.below(100) < 92 {
            rng.below(3)
        } else {
            50 + rng.below(250)
        };
        write!(w, "{{\"id\":{i},\"name\":\"{}\",\"tags\":[", word(rng)).unwrap();
        for t in 0..tag_count {
            if t > 0 {
                w.write_all(b",").unwrap();
            }
            write!(w, "\"{}\"", word(rng)).unwrap();
        }
        w.write_all(b"]}").unwrap();
    })
}

pub fn json_records_gz() -> PathBuf {
    ensure("records.json.gz", |path| {
        let staged = scratch_dir().join("records-gz-source.jsonl");
        convert_to(&json_records(), &staged, OutputFormat::Jsonl);
        convert_to(&staged, path, OutputFormat::Json);
    })
}

pub fn json_records_jsonl_zst() -> PathBuf {
    converted("records.jsonl.zst", json_records(), OutputFormat::Jsonl)
}

pub fn json_flat_wide() -> PathBuf {
    json_array("flat-wide.json", 17, FLAT_WIDE_ROWS, |w, rng, i| {
        write!(w, "{{\"id\":{i}").unwrap();
        for f in 0..FLAT_WIDE_COLS {
            match f % 4 {
                0 => write!(w, ",\"f{f}\":{}", rng.below(1_000_000)).unwrap(),
                1 => write!(w, ",\"f{f}\":\"{}\"", word(rng)).unwrap(),
                2 => write!(w, ",\"f{f}\":{}", rng.below(100_000) as f64 / 100.0).unwrap(),
                _ => write!(w, ",\"f{f}\":{}", rng.below(2) == 0).unwrap(),
            }
        }
        w.write_all(b"}").unwrap();
    })
}

pub fn json_long_strings() -> PathBuf {
    json_array("long-strings.json", 18, LONG_STRING_ROWS, |w, rng, i| {
        let mut text = String::with_capacity(LONG_STRING_BYTES + 16);
        while text.len() < LONG_STRING_BYTES {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(word(rng));
        }
        write!(w, "{{\"id\":{i},\"body\":\"{text}\"}}").unwrap();
    })
}
