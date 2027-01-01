use std::path::Path;

use super::discovery::Discovery;
use super::infer::Shape;
use super::*;

const PATH: &str = "x.jsonl";

fn discovered(records: &[&str]) -> JsonColumns {
    let mut discovery = Discovery::new();
    for record in records {
        discovery
            .observe(
                Path::new(PATH),
                record.as_bytes(),
                Position::Line(1),
                || unreachable!("{record} is a record discovery accepts"),
            )
            .unwrap();
    }
    discovery.columns()
}

fn merged(parts: &[&[&str]]) -> Option<JsonColumns> {
    let mut cols = JsonColumns::default();
    for part in parts {
        cols.merge(Path::new(PATH), discovered(part))?;
    }
    Some(cols)
}

fn told(cols: &JsonColumns) -> String {
    let shapes: Vec<Option<_>> = cols
        .shapes
        .iter()
        .map(|shape| match shape {
            Shape::Flat => None,
            Shape::Known(known) => Some(Some(known.to_type())),
            Shape::Unrepresentable => Some(None),
        })
        .collect();
    let ui_types = cols.ui_types_forcing(&[]);
    format!(
        "{:?} {:?} {shapes:?} {} {:?} {:?} {:?}",
        cols.names,
        cols.kinds,
        cols.rows,
        cols.schema_with(&ui_types),
        cols.text_fallback_note(),
        cols.sparse_note(),
    )
}

const STREAMS: &[&[&str]] = &[
    &[
        r#"{"a":1,"b":"x"}"#,
        r#"{"b":null,"c":1.5}"#,
        r#"{"a":2.5,"c":9007199254740993}"#,
        r#"{"d":true}"#,
        r#"{"d":1}"#,
        r#"{}"#,
    ],
    &[
        r#"{"o":null}"#,
        r#"{"o":{"x":1}}"#,
        r#"{"o":{"x":9007199254740993,"y":[]}}"#,
        r#"{"o":{"y":[{"z":1}],"x":2}}"#,
        r#"{"o":{"y":[{"z":"t","w":null}]}}"#,
        r#"{"o":{}}"#,
    ],
    &[
        r#"{"m":[1,2]}"#,
        r#"{"m":"text"}"#,
        r#"{"m":{"a":1}}"#,
        r#"{"m":[1.5]}"#,
        r#"{"n":[{"a":1},{"b":2}]}"#,
        r#"{"n":[{"b":2,"a":1}]}"#,
    ],
    &[
        r#"{"s":{"a":1,"b":2}}"#,
        r#"{"s":{"b":3,"a":4}}"#,
        r#"{"s":null}"#,
        r#"{"s":{"a":true,"b":null}}"#,
        r#"{"s":{"a":[1],"b":null}}"#,
    ],
];

#[test]
fn parts_merge_to_the_schema_of_the_whole_for_every_cut() {
    for stream in STREAMS {
        let whole = told(&discovered(stream));
        for first in 0..=stream.len() {
            for second in first..=stream.len() {
                let parts = [&stream[..first], &stream[first..second], &stream[second..]];
                let merged = merged(&parts).expect("a small schema merges");
                assert_eq!(told(&merged), whole, "cut at {first} and {second}");
            }
        }
    }
}

fn wide(first: usize, count: usize) -> String {
    let members: Vec<String> = (first..first + count)
        .map(|n| format!("\"k{n}\":1"))
        .collect();
    format!("{{{}}}", members.join(","))
}

#[test]
fn a_merge_over_the_field_limit_is_left_to_the_line_by_line_pass() {
    let half = MAX_JSON_SCHEMA_FIELDS / 2;
    let (low, high) = (wide(0, half), wide(half, half));
    let extra = wide(2 * half, 1);
    assert!(merged(&[&[low.as_str()], &[high.as_str()]]).is_some());
    assert!(merged(&[&[low.as_str()], &[high.as_str()], &[extra.as_str()]]).is_none());
}

#[test]
fn a_merge_over_the_schema_byte_limit_is_left_to_the_line_by_line_pass() {
    let long = |name: &str| format!(r#"{{"{}":1}}"#, name.repeat(MAX_JSON_SCHEMA_BYTES / 2));
    let (a, b) = (long("a"), long("b"));
    let one_more = r#"{"c":1}"#;
    assert!(merged(&[&[a.as_str()], &[b.as_str()], &[a.as_str()]]).is_some());
    assert!(merged(&[&[a.as_str()], &[b.as_str()], &[one_more]]).is_none());
}

#[test]
fn bytes_of_a_column_turned_to_text_still_count_toward_the_limit() {
    let object = |name: &str| {
        format!(
            r#"{{"o":{{"{}":1}}}}"#,
            name.repeat(MAX_JSON_SCHEMA_BYTES * 2 / 5)
        )
    };
    let (a, b, c) = (object("a"), object("b"), object("c"));
    let text = r#"{"o":["list"]}"#;
    assert!(merged(&[&[a.as_str(), text], &[b.as_str()]]).is_some());
    assert!(merged(&[&[a.as_str(), text], &[b.as_str()], &[c.as_str()]]).is_none());
}
