use crate::common;

use common::{inspect, schema_of, write_file};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use serde_json::Value;
use std::path::Path;

const WIDE: &str = "123456789012345678901234567890";

fn jsonl_rows(input: &Path) -> Vec<String> {
    let name = input.file_name().unwrap().to_string_lossy().into_owned();
    let to_json = name.ends_with(".jsonl");
    let output = input.with_file_name(format!(
        "{name}.out.{}",
        if to_json { "json" } else { "jsonl" }
    ));
    let options = ConvertOptions {
        to: if to_json {
            OutputFormat::Json
        } else {
            OutputFormat::Jsonl
        },
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).expect("conversion should succeed");
    let text = std::fs::read_to_string(output).expect("read output");
    if to_json {
        let Value::Array(records) = serde_json::from_str(&text).expect("output is JSON") else {
            panic!("output is an array");
        };
        records
            .iter()
            .map(|record| serde_json::to_string(record).unwrap())
            .collect()
    } else {
        text.lines().map(str::to_string).collect()
    }
}

fn ref_column(input: &Path) -> Vec<String> {
    jsonl_rows(input)
        .iter()
        .map(|row| {
            let value: Value = serde_json::from_str(row).unwrap();
            value["ref"].as_str().expect("ref is text").to_string()
        })
        .collect()
}

fn column_types(input: &Path) -> Vec<String> {
    schema_of(&inspect(input))
        .into_iter()
        .map(|(_, ty)| ty)
        .collect()
}

#[test]
fn text_columns_keep_the_number_literals_in_every_adapter() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = [
        (
            "refs.json",
            format!(r#"[{{"ref":"A-1"}},{{"ref":{WIDE}}},{{"ref":1e5}}]"#),
        ),
        (
            "refs.jsonl",
            format!("{{\"ref\":\"A-1\"}}\n{{\"ref\":{WIDE}}}\n{{\"ref\":1e5}}\n"),
        ),
        (
            "refs_mixed.jsonl",
            format!(
                "{{\"ref\":\"A-1\",\"meta\":1}}\n{{\"ref\":{WIDE},\"meta\":{{\"k\":1}}}}\n{{\"ref\":1e5,\"meta\":2}}\n"
            ),
        ),
        ("refs.csv", format!("ref\nA-1\n{WIDE}\n1e5\n")),
    ];
    for (name, content) in inputs {
        let path = write_file(dir.path(), name, content);
        assert_eq!(ref_column(&path), ["A-1", WIDE, "1e5"], "{name}");
    }
}

#[test]
fn an_integer_beyond_64_bits_makes_the_column_text_not_float() {
    let dir = tempfile::tempdir().unwrap();
    let json = write_file(
        dir.path(),
        "big.json",
        format!(r#"[{{"id":1,"v":{WIDE}}},{{"id":2,"v":1}}]"#),
    );
    let jsonl = write_file(
        dir.path(),
        "big.jsonl",
        format!("{{\"id\":1,\"v\":{WIDE}}}\n{{\"id\":2,\"v\":1}}\n"),
    );
    let expected = [
        format!(r#"{{"id":1,"v":"{WIDE}"}}"#),
        r#"{"id":2,"v":"1"}"#.to_string(),
    ];
    for (name, path) in [("json", json), ("jsonl", jsonl)] {
        assert_eq!(jsonl_rows(&path), expected, "{name}");
    }
}

#[test]
fn boundary_integers_classify_like_csv() {
    let dir = tempfile::tempdir().unwrap();
    for (literal, ty) in [
        ("9223372036854775808", "string"),
        ("18446744073709551615", "string"),
        ("18446744073709551616", "string"),
        ("-9223372036854775809", "string"),
        ("-9223372036854775808", "integer"),
        ("1.0", "float"),
        ("1e5", "float"),
    ] {
        let json = write_file(
            dir.path(),
            "edge.json",
            format!(r#"[{{"v":{literal}}},{{"v":1}}]"#),
        );
        assert_eq!(column_types(&json), [ty], "{literal}");
    }
}

#[test]
fn numbers_inside_json_text_cells_keep_their_literals() {
    let dir = tempfile::tempdir().unwrap();
    let json = write_file(
        dir.path(),
        "cells.json",
        format!(r#"[{{"m":"x"}},{{"m":{{"big":{WIDE},"exp":1e5,"frac":2.50}}}}]"#),
    );
    let rows = jsonl_rows(&json);
    let cell: Value = serde_json::from_str(&rows[1]).unwrap();
    assert_eq!(
        cell["m"].as_str().unwrap(),
        format!(r#"{{"big":{WIDE},"exp":1e5,"frac":2.50}}"#)
    );
}

#[test]
fn a_pure_float_column_stays_float64() {
    let dir = tempfile::tempdir().unwrap();
    let json = write_file(dir.path(), "floats.json", r#"[{"v":1e5},{"v":1.5}]"#);
    assert_eq!(column_types(&json), ["float"]);
    assert_eq!(jsonl_rows(&json), [r#"{"v":100000.0}"#, r#"{"v":1.5}"#]);
}
