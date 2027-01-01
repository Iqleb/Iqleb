use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::OutputFormat;

#[test]
fn a_number_stored_as_text_in_a_nested_value_keeps_its_written_form() {
    let dir = tempfile::tempdir().unwrap();
    let first = r#""c":[1.50,"x"],"d":[3.14159265358979323846,"y"],"e":{"k":1E+2},"f":[true,-0],"g":[[1.50,"x"],["a"]]"#;
    let second = r#""c":["z"],"d":["w"],"e":{"k":"s"},"f":[false],"g":[["q"]]"#;
    let wanted = serde_json::json!([
        {
            "c": ["1.50", "x"],
            "d": ["3.14159265358979323846", "y"],
            "e": {"k": "1E+2"},
            "f": ["true", "-0"],
            "g": [["1.50", "x"], ["a"]]
        },
        {
            "c": ["z"],
            "d": ["w"],
            "e": {"k": "s"},
            "f": ["false"],
            "g": [["q"]]
        }
    ]);
    for name in ["plain.json", "plain.jsonl", "mixed.json", "mixed.jsonl"] {
        let mixed = name.starts_with("mixed");
        let rows = [
            format!("{{{first}{}}}", if mixed { r#","m":1"# } else { "" }),
            format!("{{{second}{}}}", if mixed { r#","m":[1]"# } else { "" }),
        ];
        let input = lines_input(dir.path(), name, &[&rows[0], &rows[1]]);
        let direct = if name.ends_with(".json") {
            to_jsonl_lines(&input)
        } else {
            jsonl_lines_via_parquet(&input)
        };
        for lines in [
            direct,
            jsonl_lines_via_parquet(&input),
            to_jsonl_lines(&common::convert_to(&input, OutputFormat::Arrow)),
        ] {
            let got: Vec<serde_json::Value> = lines
                .iter()
                .map(|line| {
                    let mut row: serde_json::Value = serde_json::from_str(line).unwrap();
                    row.as_object_mut().unwrap().remove("m");
                    row
                })
                .collect();
            assert_eq!(serde_json::Value::Array(got), wanted, "{name}");
        }
    }
}

#[test]
fn a_nested_number_stored_as_text_after_the_sample_keeps_its_written_form() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = "{\"v\":[\"a\",0.5],\"m\":1}\n".repeat(300_000);
    body.push_str("{\"v\":[1.50,\"x\"],\"m\":[1]}\n");
    let input = write_file(dir.path(), "late.jsonl", body);
    let values = field_values(&jsonl_lines_via_parquet(&input));
    assert_eq!(values[300_000], serde_json::json!(["1.50", "x"]));
}

fn json_text_cells(input: &std::path::Path) -> Vec<String> {
    let lines = if input.extension().is_some_and(|e| e == "json") {
        to_jsonl_lines(input)
    } else {
        jsonl_lines_via_parquet(input)
    };
    lines
        .iter()
        .map(|line| {
            let value = serde_json::from_str::<serde_json::Value>(line).unwrap()["v"].clone();
            match value {
                serde_json::Value::String(text) => text,
                other => other.to_string(),
            }
        })
        .collect()
}

#[test]
fn an_overflowing_number_in_a_json_text_column_keeps_its_written_form() {
    let dir = tempfile::tempdir().unwrap();
    let array = write_file(
        dir.path(),
        "ovf.json",
        r#"[{"id":1,"v":{"b":1e400,"c":2.50,"d":1e-400,"e":[-1e999,7]}},{"id":2,"v":1}]"#,
    );
    let lines = write_file(
        dir.path(),
        "ovf.jsonl",
        "{\"id\":1,\"v\":{\"b\":1e400,\"c\":2.50,\"d\":1e-400,\"e\":[-1e999,7]}}\n{\"id\":2,\"v\":1}\n",
    );
    for input in [&array, &lines] {
        assert_eq!(
            json_text_cells(input),
            [r#"{"b":1e400,"c":2.50,"d":1e-400,"e":[-1e999,7]}"#, "1"]
        );
    }
}

#[test]
fn an_overflowing_number_in_a_struct_column_stays_a_text_field() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "st.json",
        r#"[{"id":1,"v":{"b":1e400}},{"id":2,"v":{"b":5}}]"#,
    );
    assert_eq!(
        to_jsonl_lines(&input),
        [r#"{"id":1,"v":{"b":"1e400"}}"#, r#"{"id":2,"v":{"b":"5"}}"#]
    );
}

#[test]
fn a_source_string_that_looks_like_an_overflow_number_stays_quoted_in_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let array = write_file(
        dir.path(),
        "mixed.json",
        r#"[{"v":{"s":"1e400","n":1e400}},{"v":1}]"#,
    );
    let lines = write_file(
        dir.path(),
        "mixed.jsonl",
        "{\"v\":{\"s\":\"1e400\",\"n\":1e400}}\n{\"v\":1}\n",
    );
    for input in [&array, &lines] {
        assert_eq!(json_text_cells(input), [r#"{"s":"1e400","n":1e400}"#, "1"]);
    }
}

#[test]
fn a_huge_integer_in_a_json_text_column_keeps_its_written_form() {
    let dir = tempfile::tempdir().unwrap();
    let integer = "7".repeat(400);
    let input = write_file(
        dir.path(),
        "huge.json",
        format!("[{{\"v\":{{\"b\":{integer},\"l\":[-{integer}]}}}},{{\"v\":1}}]"),
    );
    assert_eq!(
        json_text_cells(&input),
        [
            format!("{{\"b\":{integer},\"l\":[-{integer}]}}"),
            "1".into()
        ]
    );
}

#[test]
fn an_overflowing_number_after_the_inference_sample_keeps_its_written_form_in_json_text() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = "{\"v\":1}\n".repeat(10_005);
    body.push_str("{\"v\":{\"b\":1e400,\"s\":\"1e400\"}}\n");
    let input = write_file(dir.path(), "late.jsonl", body);
    let cells = json_text_cells(&input);
    assert_eq!(cells.len(), 10_006);
    assert_eq!(cells[10_005], r#"{"b":1e400,"s":"1e400"}"#);
}
