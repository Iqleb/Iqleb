use std::path::Path;

use super::super::{open, BatchSource, SchemaScope};
use crate::cancel::ConversionCancellation;
use crate::IqlebError;

pub(super) fn open_complete(path: &Path) -> Result<BatchSource, IqlebError> {
    open(
        path,
        &[],
        SchemaScope::Complete(&mut |_| {}),
        &ConversionCancellation::new(),
    )
}

fn open_sample(path: &Path) -> Result<BatchSource, IqlebError> {
    open(
        path,
        &[],
        SchemaScope::Sample,
        &ConversionCancellation::new(),
    )
}

#[test]
fn a_line_of_non_json_whitespace_is_refused_with_its_line_number_on_every_path() {
    let dir = tempfile::tempdir().unwrap();
    for (name, blank) in [("ff", "\u{c}"), ("nbsp", "\u{a0}"), ("bom", "\u{feff}")] {
        for (kind, extra) in [("flat", ""), ("mixed", "\"m\":1")] {
            let path = dir.path().join(format!("{name}_{kind}.jsonl"));
            let first = if extra.is_empty() {
                "{\"a\":1}".to_string()
            } else {
                format!("{{\"a\":1,{extra}}}")
            };
            let second = if extra.is_empty() {
                "{\"a\":2}".to_string()
            } else {
                "{\"a\":2,\"m\":\"x\"}".to_string()
            };
            std::fs::write(&path, format!("{first}\n{blank}\n{second}\n")).unwrap();
            let message = open_complete(&path).err().unwrap().to_string();
            assert!(message.contains("line 2"), "{name} {kind}: {message}");
            let message = open_sample(&path).err().unwrap().to_string();
            assert!(message.contains("line 2"), "{name} {kind}: {message}");
        }
    }
}

#[test]
fn only_one_leading_bom_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("double_bom.jsonl");
    std::fs::write(&path, "\u{feff}\u{feff}{\"a\":1}\n{\"a\":2}\n").unwrap();
    let message = open_complete(&path).err().unwrap().to_string();
    assert!(message.contains("line 1"), "{message}");
}

#[test]
fn json_whitespace_only_lines_are_still_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("blank.jsonl");
    std::fs::write(&path, "{\"a\":1}\n \t\n\r\n\n{\"a\":2}\n").unwrap();
    for source in [open_complete(&path).unwrap(), open_sample(&path).unwrap()] {
        let rows: usize = source.batches.map(|b| b.unwrap().num_rows()).sum();
        assert_eq!(rows, 2);
    }
}
