use crate::{HUGE_ROWS, LONG_ROWS, NUMERIC_ROWS, STRING_ROWS, WIDE_COLS, WIDE_ROWS};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::support::{create, date, ensure, word, Rng, WORDS};

pub(super) fn write_mixed_csv(path: &Path, rows: usize, seed: u64) {
    let mut w = create(path);
    writeln!(w, "id,name,score,active,joined,note").unwrap();
    let mut rng = Rng::new(seed);
    for i in 0..rows {
        let score = rng.below(100_000) as f64 / 100.0;
        writeln!(
            w,
            "{i},{}_{},{score:.2},{},{},{} {} {}",
            word(&mut rng),
            rng.below(10_000),
            i % 2 == 0,
            date(&mut rng),
            word(&mut rng),
            word(&mut rng),
            word(&mut rng),
        )
        .unwrap();
    }
    w.flush().unwrap();
}

pub fn long_csv() -> PathBuf {
    ensure("long.csv", |path| write_mixed_csv(path, LONG_ROWS, 1))
}

pub fn huge_csv() -> PathBuf {
    ensure("huge.csv", |path| write_mixed_csv(path, HUGE_ROWS, 7))
}

pub fn wide_csv() -> PathBuf {
    ensure("wide.csv", |path| {
        let mut w = create(path);
        let header = (0..WIDE_COLS)
            .map(|c| format!("c{c:03}"))
            .collect::<Vec<_>>()
            .join(",");
        writeln!(w, "{header}").unwrap();
        let mut rng = Rng::new(2);
        let mut line = String::with_capacity(WIDE_COLS * 8);
        for _ in 0..WIDE_ROWS {
            line.clear();
            for c in 0..WIDE_COLS {
                if c > 0 {
                    line.push(',');
                }
                match c % 3 {
                    0 => write!(line, "{}", rng.below(1_000_000)).unwrap(),
                    1 => write!(line, "{:.3}", rng.below(1_000_000) as f64 / 1000.0).unwrap(),
                    _ => write!(line, "{}{}", word(&mut rng), rng.below(100)).unwrap(),
                }
            }
            writeln!(w, "{line}").unwrap();
        }
        w.flush().unwrap();
    })
}

pub fn numeric_csv() -> PathBuf {
    ensure("numeric.csv", |path| {
        let mut w = create(path);
        writeln!(w, "id,batch,sensor,reading,ratio,price,count,total").unwrap();
        let mut rng = Rng::new(3);
        for i in 0..NUMERIC_ROWS {
            writeln!(
                w,
                "{i},{},{},{:.3},{:.4},{:.2},{},{}",
                i / 1000,
                rng.below(32),
                rng.below(1_000_000) as f64 / 1000.0,
                rng.below(10_000) as f64 / 10_000.0,
                rng.below(100_000) as f64 / 100.0,
                rng.below(1_000),
                rng.below(1_000_000_000),
            )
            .unwrap();
        }
        w.flush().unwrap();
    })
}

pub fn string_csv() -> PathBuf {
    ensure("string.csv", |path| {
        let mut w = create(path);
        writeln!(w, "id,category,city,email,code,phrase,tag,comment").unwrap();
        let mut rng = Rng::new(4);
        for i in 0..STRING_ROWS {
            writeln!(
                w,
                "{:016x},{},{},user{i}@example.com,{}-{:04},{} {} {},{}{},{} {} {} {} {} {}",
                rng.next(),
                WORDS[i % 8],
                word(&mut rng),
                word(&mut rng),
                rng.below(10_000),
                word(&mut rng),
                word(&mut rng),
                word(&mut rng),
                word(&mut rng),
                rng.below(1_000),
                word(&mut rng),
                word(&mut rng),
                word(&mut rng),
                word(&mut rng),
                word(&mut rng),
                word(&mut rng),
            )
            .unwrap();
        }
        w.flush().unwrap();
    })
}
