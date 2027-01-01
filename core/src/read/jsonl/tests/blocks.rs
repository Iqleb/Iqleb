use std::path::{Path, PathBuf};

use crate::cancel::ConversionCancellation;
use crate::read::guard::Budget;
use crate::read::json::JsonColumns;
use crate::read::jsonl::discovery::{discover_blocks, discover_lines};
use crate::IqlebError;

const LINES: usize = 60_000;

fn written(dir: &tempfile::TempDir, line: impl Fn(usize) -> Vec<u8>) -> PathBuf {
    let path = dir.path().join("t.jsonl");
    let lines: Vec<Vec<u8>> = (1..=LINES).map(line).collect();
    std::fs::write(&path, lines.join(&b'\n')).unwrap();
    path
}

fn told(cols: JsonColumns) -> String {
    let ui_types = cols.ui_types_forcing(&[]);
    format!(
        "{:?} {} {:?}",
        cols.schema_with(&ui_types),
        cols.rows,
        cols.text_fallback_note()
    )
}

fn in_blocks(path: &Path) -> Option<String> {
    let cancellation = ConversionCancellation::default();
    let budget = Budget::for_conversion(path);
    discover_blocks(path, 4, &mut |_| {}, &cancellation, &budget)
        .unwrap()
        .map(told)
}

fn line_by_line(path: &Path) -> Result<String, IqlebError> {
    let cancellation = ConversionCancellation::default();
    let budget = Budget::for_conversion(path);
    discover_lines(path, &mut |_| {}, &cancellation, &budget).map(told)
}

#[test]
fn blocks_find_the_schema_the_single_pass_finds() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |n| {
        match n {
            7 => " \t".to_owned(),
            59_999 => r#"{"id":1.5,"late":{"x":[1]}}"#.to_owned(),
            n if n % 5_000 == 0 => r#"{"id":1e400}"#.to_owned(),
            n => format!("{{\"id\":{n},\"name\":\"row {n} \\n\",\"tag\":null}}\r"),
        }
        .into_bytes()
    });
    let blocks = in_blocks(&path);
    assert!(blocks.is_some());
    assert_eq!(blocks, Some(line_by_line(&path).unwrap()));
}

#[test]
fn a_damaged_line_is_left_to_the_single_pass() {
    let dir = tempfile::tempdir().unwrap();
    for damaged in [
        b"{\"id\":01}".as_slice(),
        b"{\"id\":1,\"id\":2}",
        b"{\"id\":1}{\"id\":2}",
        b"{\"id\":\"\xff\"}",
        b"[1]",
        b"{\"id\":",
    ] {
        let path = written(&dir, |n| match n {
            50_000 => damaged.to_vec(),
            n => format!(r#"{{"id":{n},"name":"a name to fill the blocks"}}"#).into_bytes(),
        });
        assert_eq!(in_blocks(&path), None);
        assert!(line_by_line(&path).is_err());
    }
}

#[test]
fn a_file_of_blank_lines_is_left_to_the_single_pass() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |_| b"  ".to_vec());
    assert_eq!(in_blocks(&path), None);
    assert!(matches!(
        line_by_line(&path),
        Err(IqlebError::EmptyInput { .. })
    ));
}

#[test]
fn a_cancelled_conversion_stops_in_the_schema_pass() {
    let dir = tempfile::tempdir().unwrap();
    let path = written(&dir, |n| format!(r#"{{"id":{n}}}"#).into_bytes());
    let cancellation = ConversionCancellation::default();
    cancellation.cancel();
    let budget = Budget::for_conversion(&path);
    let stopped = discover_blocks(&path, 4, &mut |_| {}, &cancellation, &budget);
    assert!(matches!(stopped, Err(IqlebError::Cancelled { .. })));
}
