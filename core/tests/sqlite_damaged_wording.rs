use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

const LIBRARY_TEXT: [&str; 5] = [
    "database disk image",
    "malformed",
    "invalid utf-8 sequence",
    "SQL logic error",
    "unexpected end",
];

fn write_database(path: &Path) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute_batch("create table t(i integer, s text, f real)")
        .unwrap();
    for k in 0..30 {
        conn.execute(
            "insert into t values(?1, ?2, ?3)",
            (k, format!("s{k}"), k as f64 / 3.0),
        )
        .unwrap();
    }
}

fn assert_in_our_words(error: &IqlebError, mutant: &str) {
    let text = error.to_string();
    let fields = format!("{:?}", error.fields());
    for banned in LIBRARY_TEXT {
        assert!(
            !text.contains(banned) && !fields.contains(banned),
            "{mutant}: {text} {fields}"
        );
    }
    assert!(!fields.contains("\"foreign\""), "{mutant}: {text} {fields}");
}

fn sweep(dir: &Path, mutants: impl Iterator<Item = (String, Vec<u8>)>) -> usize {
    let mut damaged = 0;
    for (label, bytes) in mutants {
        let path = dir.join("m.sqlite");
        std::fs::write(&path, &bytes).unwrap();
        let output = dir.join("m.csv");
        let _ = std::fs::remove_file(&output);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        if let Err(error) = convert(&path, &output, &options, |_| {}) {
            assert_in_our_words(&error, &label);
            damaged += usize::from(error.kind() == "invalid-data");
        }
        if let Err(error) = iqleb_core::inspect(&path, None) {
            assert_in_our_words(&error, &label);
        }
    }
    damaged
}

#[test]
fn every_flipped_byte_is_refused_in_our_words_or_converts() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("ok.sqlite");
    write_database(&original);
    let bytes = std::fs::read(&original).unwrap();
    let damaged = sweep(
        dir.path(),
        (0..bytes.len()).map(|position| {
            let mut mutant = bytes.clone();
            mutant[position] ^= 0xFF;
            (format!("flip {position}"), mutant)
        }),
    );
    assert!(damaged > 50, "{damaged}");
}

#[test]
fn every_truncation_is_refused_in_our_words() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("ok.sqlite");
    write_database(&original);
    let bytes = std::fs::read(&original).unwrap();
    let damaged = sweep(
        dir.path(),
        (0..bytes.len()).map(|cut| (format!("cut {cut}"), bytes[..cut].to_vec())),
    );
    assert_eq!(
        damaged,
        bytes.len() - 1,
        "every cut but the empty file is damage"
    );
}

#[test]
fn a_locked_database_keeps_the_lock_wording() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("locked.sqlite");
    write_database(&database);
    let holder = rusqlite::Connection::open(&database).unwrap();
    holder.execute_batch("begin exclusive").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(&database, &dir.path().join("out.csv"), &options, |_| {}).unwrap_err();
    assert_ne!(error.kind(), "invalid-data", "{error}");
    assert!(error.to_string().contains("locked"), "{error}");
}
