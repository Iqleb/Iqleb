use crate::common::{iqleb, write_file};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

fn failed_entry(dir: &Path, args: &[&str]) -> serde_json::Map<String, Value> {
    let output = iqleb()
        .current_dir(dir)
        .arg("convert")
        .args(args)
        .arg("--json")
        .output()
        .expect("run iqleb");
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    let summary: Value = serde_json::from_slice(&output.stdout).expect("json summary");
    let entry = summary["results"][0].as_object().expect("entry").clone();
    assert_eq!(entry["status"], "failed", "{args:?}");
    entry
}

fn keys(entry: &serde_json::Map<String, Value>) -> BTreeSet<&str> {
    entry.keys().map(String::as_str).collect()
}

fn set(names: &[&'static str]) -> BTreeSet<&'static str> {
    names.iter().copied().collect()
}

#[test]
fn failures_without_a_structured_kind_carry_neither_output_nor_error_kind() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    write_file(dir.path(), "notes.md", "# title\n");
    write_file(dir.path(), "notes.html", "<p>title</p>");
    write_file(dir.path(), "x.unknown", "x");
    for args in [
        &["x.unknown"][..],
        &["notes.html", "--to", "docx", "--verify"],
        &["data.csv", "--to", "parquet", "--sheet", "nope"],
        &[
            "data.csv",
            "--to",
            "parquet",
            "--output-compression",
            "gzip",
        ],
    ] {
        let entry = failed_entry(dir.path(), args);
        assert_eq!(keys(&entry), set(&["input", "status", "error"]), "{args:?}");
    }
}

#[test]
fn an_unsupported_conversion_found_before_planning_has_a_kind_but_no_output() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    let entry = failed_entry(dir.path(), &["data.csv", "--to", "bmp"]);
    assert_eq!(
        keys(&entry),
        set(&["input", "status", "error", "errorKind", "errorFields"])
    );
    assert_eq!(entry["errorKind"], "unsupported-conversion");
    let fields: BTreeSet<&str> = entry["errorFields"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        fields,
        set(&["from", "fromFamily", "reason", "to", "toFamily"])
    );
    assert_eq!(entry["errorFields"]["reason"], "cross-family");
}

#[test]
fn a_compression_wrapper_input_is_refused_with_a_kind_and_no_output() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "source.parquet.gz", "x");
    let entry = failed_entry(dir.path(), &["source.parquet.gz", "--to", "csv"]);
    assert_eq!(
        keys(&entry),
        set(&["input", "status", "error", "errorKind", "errorFields"])
    );
    assert_eq!(entry["errorKind"], "unsupported-compressed-input");
}

#[test]
fn failures_after_the_destination_is_planned_keep_output_and_the_kind() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    for (args, kind) in [
        (&["missing.csv", "--to", "parquet"][..], "io"),
        (
            &["data.csv", "--to", "csv", "-o", "out.csv"][..],
            "unsupported-conversion",
        ),
    ] {
        let entry = failed_entry(dir.path(), args);
        assert_eq!(
            keys(&entry),
            set(&[
                "input",
                "output",
                "status",
                "error",
                "errorKind",
                "errorFields"
            ]),
            "{args:?}"
        );
        assert_eq!(entry["errorKind"], kind, "{args:?}");
    }
}
