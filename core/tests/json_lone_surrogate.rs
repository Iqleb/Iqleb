use std::path::Path;

use iqleb_core::{inspect, IqlebError};

use crate::common::{error_fields::convert_error, write_file};

fn refusal_of(path: &Path) -> (IqlebError, IqlebError) {
    let converted = convert_error(path);
    let inspected = inspect(path, None).expect_err("inspect must refuse it too");
    (converted, inspected)
}

fn assert_named(path: &Path, escape: &str, line: usize, col: usize) {
    let (converted, inspected) = refusal_of(path);
    for error in [converted, inspected] {
        assert_eq!(error.kind(), "invalid-data", "{error}");
        let message = error.to_string();
        assert!(
            message.contains(&format!("unpaired UTF-16 surrogate escape `{escape}`")),
            "{message}"
        );
        assert!(
            message.contains(&format!("line {line}, col {col}")),
            "{message}"
        );
        assert!(message.contains("can't be stored as UTF-8"), "{message}");
        assert!(!message.contains("hex escape"), "{message}");
        assert!(!message.contains("leading"), "{message}");
    }
}

const CASES: &[(&str, &str)] = &[
    ("cut \\ud83d", "\\ud83d"),
    ("\\ud83dX", "\\ud83d"),
    ("\\ud83d\\u0041", "\\ud83d"),
    ("\\ude00 tail", "\\ude00"),
    ("\\ude00\\ud83d", "\\ude00"),
    ("\\uDE00", "\\uDE00"),
];

fn record(text: &str, place: &str) -> String {
    match place {
        "key" => format!("{{\"{text}\":\"v\"}}"),
        "nested" => format!("{{\"o\":{{\"s\":\"{text}\"}}}}"),
        _ => format!("{{\"s\":\"{text}\"}}"),
    }
}

#[test]
fn jsonl_names_an_unpaired_surrogate_escape() {
    let dir = tempfile::tempdir().unwrap();
    for place in ["val", "key", "nested"] {
        for (text, escape) in CASES {
            let record = record(text, place);
            let path = write_file(
                dir.path(),
                "lone.jsonl",
                format!("{{\"s\":\"ok\"}}\n{record}\n"),
            );
            assert_named(&path, escape, 2, record.find(escape).unwrap() + 1);
        }
    }
}

#[test]
fn json_array_names_an_unpaired_surrogate_escape() {
    let dir = tempfile::tempdir().unwrap();
    let head = "[{\"s\":\"ok\"},";
    for place in ["val", "key", "nested"] {
        for (text, escape) in CASES {
            let record = record(text, place);
            let path = write_file(dir.path(), "lone.json", format!("{head}{record}]"));
            let col = head.len() + record.find(escape).unwrap() + 1;
            assert_named(&path, escape, 1, col);
        }
    }
}

#[test]
fn a_valid_pair_beside_an_unpaired_escape_is_not_the_one_named() {
    let dir = tempfile::tempdir().unwrap();
    let record = "{\"s\":\"\\ud83d\\ude00 \\ud83d\"}";
    let path = write_file(dir.path(), "mixed.jsonl", format!("{record}\n"));
    assert_named(&path, "\\ud83d", 1, record.rfind("\\ud83d").unwrap() + 1);
}
