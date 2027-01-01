#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::common::write_file as write;
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const CHILD_PATH: &str = "IQLEB_NESTED_LIST_CHILD_PATH";
const CHILD_TARGET: &str = "IQLEB_NESTED_LIST_CHILD_TARGET";
const ADDRESS_SPACE_KIB: u64 = 768 * 1024;
const BUDGET_MB: &str = "256";

fn nested_item(depth: usize) -> String {
    format!("{}{}", "[".repeat(depth), "]".repeat(depth))
}

fn nested_record(depth: usize, items: usize) -> String {
    format!("{{\"a\":[{}]}}", vec![nested_item(depth); items].join(","))
}

fn run_child(path: &Path, target: &str) -> std::process::Output {
    Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -v {ADDRESS_SPACE_KIB}; exec \"$0\" --exact json_nested_list_memory::refusal_child --nocapture"
        ))
        .arg(std::env::current_exe().unwrap())
        .env(CHILD_PATH, path)
        .env(CHILD_TARGET, target)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn assert_refused_cleanly(path: &Path, target: &str) {
    let output = run_child(path, target);
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        crate::common::passed_one_test(&output),
        "{target} of {} must be refused under a {ADDRESS_SPACE_KIB} KiB address-space cap, got {:?}:\n{log}",
        path.display(),
        output.status
    );
}

#[test]
fn refusal_child() {
    let (Ok(path), Ok(target)) = (std::env::var(CHILD_PATH), std::env::var(CHILD_TARGET)) else {
        return;
    };
    let path = PathBuf::from(path);
    let error = if target == "inspect" {
        inspect(&path, None).unwrap_err()
    } else {
        let to = OutputFormat::from_extension(&target).unwrap();
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        convert(&path, &path.with_extension(&target), &options, |_| {}).unwrap_err()
    };
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    assert!(
        message.contains("JSON nested-list state requires"),
        "{message}"
    );
    if target == "parquet" {
        assert!(!message.contains("limit is 256 MiB"), "{message}");
    } else {
        assert!(message.contains("limit is 256 MiB"), "{message}");
    }
}

fn many_nested_lists() -> String {
    nested_record(10, 700_000)
}

#[test]
fn a_json_record_of_many_nested_lists_is_refused_before_the_batch_is_built() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "nested.json",
        format!("[{}]", many_nested_lists()),
    );
    for target in ["parquet", "arrow", "csv"] {
        assert_refused_cleanly(&path, target);
    }
}

#[test]
fn inspect_refuses_a_json_record_of_many_nested_lists_under_the_same_bound() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "nested.json",
        format!("[{}]", many_nested_lists()),
    );
    assert_refused_cleanly(&path, "inspect");
}

#[test]
fn inspect_refuses_a_json_lines_record_of_many_nested_lists_under_the_same_bound() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "nested.jsonl",
        format!("{}\n", many_nested_lists()),
    );
    assert_refused_cleanly(&path, "inspect");
}

fn many_flat_list_elements() -> String {
    format!("{{\"a\":[{}0]}}", "0,".repeat(7_000_000))
}

#[test]
fn a_json_lines_record_of_many_list_elements_is_refused_before_the_batch_is_built() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "flat.jsonl",
        format!("{}\n", many_flat_list_elements()),
    );
    for target in ["parquet", "arrow", "csv"] {
        assert_refused_cleanly(&path, target);
    }
}

#[test]
fn a_json_record_of_many_list_elements_is_refused_before_the_batch_is_built() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "flat.json",
        format!("[{}]", many_flat_list_elements()),
    );
    for target in ["parquet", "arrow", "csv"] {
        assert_refused_cleanly(&path, target);
    }
}

const GRID_PATH: &str = "IQLEB_NESTED_OBJECT_CHILD_PATH";
const GRID_EXPECT: &str = "IQLEB_NESTED_OBJECT_CHILD_EXPECT";
const GRID_BUDGET_MB: &str = "200";
const SMALL: usize = 500;

fn members(size: usize) -> Vec<String> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    (0..size)
        .map(|index| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            format!("{{\"k{index}x{}\":1}}", state % 1000)
        })
        .collect()
}

fn nested_object_family(size: usize) -> Vec<(&'static str, String)> {
    let rows: Vec<String> = members(size)
        .iter()
        .map(|member| format!("{{\"v\":{member}}}"))
        .collect();
    let mixed: Vec<String> = members(size)
        .iter()
        .enumerate()
        .map(|(index, member)| {
            let other = if index == 0 { "{}" } else { "1" };
            format!("{{\"v\":{member},\"m\":{other}}}")
        })
        .collect();
    let elements = format!("{{\"v\":[{}]}}", members(size).join(","));
    vec![
        ("rows.json", format!("[{}]", rows.join(","))),
        ("rows.jsonl", rows.join("\n")),
        ("mixed.jsonl", mixed.join("\n")),
        ("elements.json", format!("[{elements}]")),
        ("elements.jsonl", format!("{elements}\n")),
        (
            "escaped.jsonl",
            elements.replacen("\"v\"", "\"\\u0076\"", 1),
        ),
    ]
}

#[test]
fn nested_object_child() {
    let (Ok(path), Ok(expect)) = (std::env::var(GRID_PATH), std::env::var(GRID_EXPECT)) else {
        return;
    };
    let path = PathBuf::from(path);
    for target in ["arrow", "csv"] {
        let options = ConvertOptions {
            to: OutputFormat::from_extension(target).unwrap(),
            ..Default::default()
        };
        let result = convert(&path, &path.with_extension(target), &options, |_| {});
        if expect == "converts" {
            result.unwrap_or_else(|error| panic!("{target}: {error}"));
        } else {
            let error = result.unwrap_err();
            assert_eq!(error.kind(), "needs-memory", "{target}: {error}");
            let message = error.to_string();
            assert!(
                message.contains("JSON nested-object batch requires"),
                "{target}: {message}"
            );
        }
    }
}

fn assert_nested_objects(size: usize, expect: &str) {
    assert_files(nested_object_family(size), expect);
}

fn assert_files(files: Vec<(&'static str, String)>, expect: &str) {
    for (name, content) in files {
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), name, &content);
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "json_nested_list_memory::nested_object_child",
                "--nocapture",
            ])
            .env(GRID_PATH, &path)
            .env(GRID_EXPECT, expect)
            .env("IQLEB_MEMORY_BUDGET_MB", GRID_BUDGET_MB)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            crate::common::passed_one_test(&output),
            "{name} expected {expect}:\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn a_nested_object_batch_is_charged_before_it_is_built() {
    assert_nested_objects(SMALL, "converts");
    assert_nested_objects(SMALL * 8, "refused");
}

fn lists_of_different_widths() -> Vec<(&'static str, String)> {
    let wide = format!(
        "[{{{}}}]",
        (0..50)
            .map(|index| format!("\"k{index}\":1"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let long = format!("[{}]", vec!["1"; 1536].join(","));
    let apart = format!("{{\"events\":{wide},\"embedding\":{long}}}");
    let together = format!("{{\"d\":{apart}}}");
    let rows = |record: &str| vec![record; 200].join(",\n");
    vec![
        ("apart.jsonl", vec![apart.as_str(); 200].join("\n")),
        ("apart.json", format!("[{}]", rows(&apart))),
        ("together.jsonl", vec![together.as_str(); 200].join("\n")),
        ("together.json", format!("[{}]", rows(&together))),
    ]
}

#[test]
fn a_scalar_list_is_not_charged_as_a_list_of_objects() {
    assert_files(lists_of_different_widths(), "converts");
}
