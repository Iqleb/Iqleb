use super::support::*;
use crate::common;
use common::write_file;
use std::process::Command;

#[test]
fn nested_unsafe_integer_beside_a_real_in_one_list_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "a.jsonl", "{\"l\":[9007199254740993,1.5]}\n");
    assert_nested_exact(
        &input,
        &[serde_json::json!({"l": ["9007199254740993", "1.5"]})],
    );
}

#[test]
fn nested_unsafe_integer_in_a_list_split_across_records_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "c.jsonl",
        "{\"l\":[9007199254740993]}\n{\"l\":[1.5]}\n",
    );
    assert_nested_exact(
        &input,
        &[
            serde_json::json!({"l": ["9007199254740993"]}),
            serde_json::json!({"l": ["1.5"]}),
        ],
    );
}

#[test]
fn nested_unsafe_integer_in_an_object_field_across_records_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "b.json",
        r#"[{"o":{"a":9007199254740993}},{"o":{"a":1.5}}]"#,
    );
    assert_nested_exact(
        &input,
        &[
            serde_json::json!({"o": {"a": "9007199254740993"}}),
            serde_json::json!({"o": {"a": "1.5"}}),
        ],
    );
}

#[test]
fn nested_i64_max_beside_a_real_stays_exact() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "d.jsonl",
        "{\"l\":[9223372036854775807,0.5]}\n{\"l\":[-9223372036854775808]}\n",
    );
    assert_nested_exact(
        &input,
        &[
            serde_json::json!({"l": ["9223372036854775807", "0.5"]}),
            serde_json::json!({"l": ["-9223372036854775808"]}),
        ],
    );
}

#[test]
fn nested_small_integers_beside_reals_stay_float() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "small.jsonl",
        "{\"l\":[1,1.5],\"o\":{\"a\":9007199254740992}}\n{\"l\":[2],\"o\":{\"a\":0.5}}\n",
    );
    assert_nested_exact(
        &input,
        &[
            serde_json::json!({"l": [1.0, 1.5], "o": {"a": 9007199254740992.0}}),
            serde_json::json!({"l": [2.0], "o": {"a": 0.5}}),
        ],
    );
}

#[test]
fn nested_unsafe_integers_alone_stay_integers() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "ints.jsonl",
        "{\"l\":[9007199254740993,2],\"o\":{\"a\":9223372036854775807}}\n",
    );
    assert_nested_exact(
        &input,
        &[serde_json::json!({"l": [9007199254740993_i64, 2], "o": {"a": 9223372036854775807_i64}})],
    );
}

fn parsed_inputs(lines: &[&str]) -> Vec<serde_json::Value> {
    lines
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

const NEGATIVE_INTEGER_CASES: &[(&str, &[&str])] = &[
    ("l", &["{\"l\":[-9007199254740993,2]}"]),
    ("l", &["{\"l\":[9007199254740993,-2]}"]),
    ("l", &["{\"l\":[-9223372036854775808]}"]),
    (
        "l",
        &[
            "{\"l\":[-9007199254740993]}",
            "{\"l\":[-9223372036854775808,5]}",
        ],
    ),
    (
        "o",
        &[
            "{\"o\":{\"a\":-9007199254740993}}",
            "{\"o\":{\"a\":-9223372036854775808}}",
        ],
    ),
    ("o", &["{\"o\":{\"a\":-9223372036854775808}}"]),
    (
        "l",
        &["{\"l\":[{\"a\":-9007199254740993},{\"a\":-9223372036854775808}]}"],
    ),
    (
        "l",
        &["{\"l\":[[-9007199254740993,2],[-9223372036854775808]]}"],
    ),
];

#[test]
fn negative_nested_integers_beyond_two_to_the_53_alone_stay_int64() {
    let dir = tempfile::tempdir().unwrap();
    for (index, (column, lines)) in NEGATIVE_INTEGER_CASES.iter().enumerate() {
        for extension in ["json", "jsonl"] {
            let input = lines_input(dir.path(), &format!("neg{index}.{extension}"), lines);
            assert_nested_exact(&input, &parsed_inputs(lines));
            assert_leaves(&input, column, arrow::datatypes::DataType::Int64);
        }
    }
}

#[test]
fn negative_nested_integers_beside_a_real_become_exact_text() {
    let dir = tempfile::tempdir().unwrap();
    let cases: &[(&str, &[&str], serde_json::Value)] = &[
        (
            "l",
            &["{\"l\":[-9007199254740993,1.5]}"],
            serde_json::json!([{"l": ["-9007199254740993", "1.5"]}]),
        ),
        (
            "l",
            &["{\"l\":[-9223372036854775808]}", "{\"l\":[0.5]}"],
            serde_json::json!([{"l": ["-9223372036854775808"]}, {"l": ["0.5"]}]),
        ),
        (
            "o",
            &[
                "{\"o\":{\"a\":-9007199254740993}}",
                "{\"o\":{\"a\":1.5}}",
                "{\"o\":{\"a\":-9223372036854775808}}",
            ],
            serde_json::json!([
                {"o": {"a": "-9007199254740993"}},
                {"o": {"a": "1.5"}},
                {"o": {"a": "-9223372036854775808"}}
            ]),
        ),
        (
            "l",
            &["{\"l\":[[-9007199254740993],[1.5]]}"],
            serde_json::json!([{"l": [["-9007199254740993"], ["1.5"]]}]),
        ),
        (
            "l",
            &["{\"l\":[{\"a\":-9007199254740993},{\"a\":1.5}]}"],
            serde_json::json!([{"l": [{"a": "-9007199254740993"}, {"a": "1.5"}]}]),
        ),
    ];
    for (index, (column, lines, wanted)) in cases.iter().enumerate() {
        let wanted = wanted.as_array().unwrap();
        for extension in ["json", "jsonl"] {
            let input = lines_input(dir.path(), &format!("real{index}.{extension}"), lines);
            assert_nested_exact(&input, wanted);
            assert_leaves(&input, column, arrow::datatypes::DataType::Utf8);
        }
    }
}

#[test]
fn negative_nested_integers_survive_forced_parallel_chunk_planning() {
    let dir = tempfile::tempdir().unwrap();
    let mut body = String::new();
    for index in 0..400 {
        let line = match index % 3 {
            0 => "{\"l\":[-9007199254740993,2],\"o\":{\"a\":-9223372036854775808},\"pad\":\"padding-to-cross-the-parallel-threshold\"}",
            1 => "{\"l\":[7],\"o\":{\"a\":-5},\"pad\":\"padding-to-cross-the-parallel-threshold\"}",
            _ => "{\"l\":[-9223372036854775808],\"o\":{\"a\":9007199254740993},\"pad\":\"padding-to-cross-the-parallel-threshold\"}",
        };
        body.push_str(line);
        body.push('\n');
    }
    let input = write_file(dir.path(), "parallel.jsonl", body);
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "json_float_precision::forced_parallel_child_keeps_negative_nested_integers",
            "--ignored",
            "--nocapture",
        ])
        .env(PARALLEL_INPUT, &input)
        .env("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512")
        .env("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096")
        .env("IQLEB_TEXT_PARALLEL_JOBS", "4")
        .status()
        .unwrap();
    assert!(status.success(), "forced-parallel child failed");
}
