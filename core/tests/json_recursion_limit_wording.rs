use crate::common::error_fields::tag_text as tag;
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;

const SENTENCE: &str = "the JSON is nested deeper than the parser's recursion limit allows";

fn deep(depth: usize) -> String {
    format!("{{\"a\":{}1{}}}", "[".repeat(depth), "]".repeat(depth))
}

fn refusals(dir: &Path, name: &str, content: &str) -> Vec<IqlebError> {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let converted = convert(&path, &dir.join("out.csv"), &options, |_| {});
    let inspected = inspect(&path, None);
    converted.err().into_iter().chain(inspected.err()).collect()
}

#[test]
fn json_nested_past_the_recursion_limit_is_refused_as_nested_too_deeply() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [129, 200_000] {
        let found = refusals(dir.path(), "d.json", &format!("[{}]", deep(depth)));
        assert!(!found.is_empty());
        for error in found {
            let text = error.to_string();
            assert!(text.contains(SENTENCE), "{text}");
            assert!(!text.contains("damaged"), "{text}");
            assert_eq!(tag(&error), "json-nested-too-deep", "{text}");
        }
    }
}

#[test]
fn json_of_only_arrays_nested_past_the_recursion_limit_is_refused_as_nested_too_deeply() {
    let dir = tempfile::tempdir().unwrap();
    for depth in [129, 200_000] {
        let content = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        let found = refusals(dir.path(), "a.json", &content);
        assert_eq!(found.len(), 2);
        for error in found {
            let text = error.to_string();
            assert!(text.contains(SENTENCE), "{depth}: {text}");
            assert_eq!(tag(&error), "json-nested-too-deep", "{text}");
        }
    }
}

#[test]
fn jsonl_nested_past_the_recursion_limit_names_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let found = refusals(dir.path(), "d.jsonl", &format!("{}\n", deep(200_000)));
    assert!(!found.is_empty());
    for error in found {
        let text = error.to_string();
        assert!(text.contains(SENTENCE), "{text}");
        assert_eq!(tag(&error), "jsonl-line-not-json", "{text}");
    }
}

#[test]
fn json_nested_within_the_recursion_limit_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    assert!(refusals(dir.path(), "d.json", &format!("[{}]", deep(10))).is_empty());
}
