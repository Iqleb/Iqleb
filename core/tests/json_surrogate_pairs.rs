use std::path::Path;
use std::process::Command;

use iqleb_core::{convert, ConvertOptions, OutputFormat};
use serde_json::Value;

const CHILD: &str = "IQLEB_SURROGATE_PAIRS_CHILD";
const FORCE_PARALLEL: &[(&str, &str)] = &[
    ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512"),
    ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096"),
    ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
];

fn code_points() -> Vec<u32> {
    let mut points = vec![
        0x10000, 0x1F600, 0x20BB7, 0x3FFFF, 0xE0067, 0xE007F, 0x10FFFD,
    ];
    for plane in 1..=16u32 {
        points.push(plane << 16);
        points.push((plane << 16) | 0xFFFF);
    }
    points.sort_unstable();
    points.dedup();
    points
}

fn pair(code_point: u32, upper: bool) -> String {
    let offset = code_point - 0x10000;
    let (high, low) = (0xD800 + (offset >> 10), 0xDC00 + (offset & 0x3FF));
    if upper {
        format!("\\u{high:04X}\\u{low:04X}")
    } else {
        format!("\\u{high:04x}\\u{low:04x}")
    }
}

fn record(code_point: u32, upper: bool, mixed: Option<usize>) -> String {
    let p = pair(code_point, upper);
    let mut text = format!(
        r#"{{"id":{code_point},"s":"a{p}b","l":["{p}","x{p}"],"o":{{"k":"{p}{p}","{p}":"v"}},"{p}":"top""#
    );
    if let Some(row) = mixed {
        let value = if row % 2 == 0 { "1" } else { "[1]" };
        text.push_str(&format!(r#","m":{value}"#));
    }
    text.push('}');
    text
}

fn converted(input: &Path, output: &Path) -> Vec<Value> {
    let lines = input.extension().is_some_and(|ext| ext == "json");
    let options = ConvertOptions {
        to: if lines {
            OutputFormat::Jsonl
        } else {
            OutputFormat::Json
        },
        ..Default::default()
    };
    if let Err(error) = convert(input, output, &options, |_| {}) {
        panic!("{error:?}");
    }
    let text = std::fs::read_to_string(output).unwrap();
    if lines {
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    } else {
        serde_json::from_str(&text).unwrap()
    }
}

fn without_mixed(mut row: Value) -> Value {
    row.as_object_mut().unwrap().remove("m");
    row
}

fn expected_rows(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|line| without_mixed(serde_json::from_str(line).unwrap()))
        .collect()
}

fn assert_round_trip(dir: &Path, name: &str, lines: &[String], json_array: bool) {
    let input = dir.join(name);
    let body = if json_array {
        format!("[{}]", lines.join(","))
    } else {
        lines.join("\n") + "\n"
    };
    std::fs::write(&input, body).unwrap();
    let actual: Vec<Value> = converted(&input, &dir.join(format!("{name}.out.json")))
        .into_iter()
        .map(without_mixed)
        .collect();
    assert_eq!(actual, expected_rows(lines), "{name}");
}

#[test]
fn every_plane_decodes_in_values_lists_members_and_keys() {
    let dir = tempfile::tempdir().unwrap();
    for upper in [false, true] {
        for mixed in [false, true] {
            let lines: Vec<String> = code_points()
                .into_iter()
                .enumerate()
                .map(|(row, cp)| record(cp, upper, mixed.then_some(row)))
                .collect();
            for (index, line) in lines.iter().enumerate() {
                let name = format!("plane-{upper}-{mixed}-{index}.jsonl");
                assert_round_trip(dir.path(), &name, std::slice::from_ref(line), false);
            }
        }
    }
    let lines: Vec<String> = code_points()
        .into_iter()
        .map(|cp| record(cp, false, None))
        .collect();
    for (index, line) in lines.iter().enumerate() {
        let name = format!("plane-{index}.json");
        assert_round_trip(dir.path(), &name, std::slice::from_ref(line), true);
    }
}

#[test]
fn a_pair_decodes_wherever_it_falls_in_the_read_buffers() {
    let dir = tempfile::tempdir().unwrap();
    let lines: Vec<String> = (0..4000)
        .map(|row| {
            let cp = code_points()[row % code_points().len()];
            let p = pair(cp, row % 2 == 0);
            format!(
                r#"{{"s":"{}{p}{p}{}"}}"#,
                "z".repeat(row % 53),
                "y".repeat(row % 7)
            )
        })
        .collect();
    assert_round_trip(dir.path(), "buffers.jsonl", &lines, false);
}

#[test]
fn a_pair_decodes_in_every_parallel_chunk() {
    if std::env::var(CHILD).as_deref() == Ok("1") {
        let dir = tempfile::tempdir().unwrap();
        let lines: Vec<String> = (0..4000)
            .map(|row| {
                let p = pair(code_points()[row % code_points().len()], false);
                let key = pair(0x20BB7, false);
                format!(r#"{{"s":"{}{p}","{key}":"{p}"}}"#, "z".repeat(row % 31))
            })
            .collect();
        assert_round_trip(dir.path(), "chunks.jsonl", &lines, false);
        return;
    }
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--include-ignored",
            "--exact",
            "json_surrogate_pairs::a_pair_decodes_in_every_parallel_chunk",
        ])
        .env(CHILD, "1");
    for (key, value) in FORCE_PARALLEL {
        command.env(key, value);
    }
    assert!(command.status().unwrap().success());
}

#[test]
fn an_escaped_backslash_before_a_pair_is_not_part_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let p = pair(0x20BB7, false);
    let lines = vec![
        format!(r#"{{"s":"\\{p}"}}"#),
        format!(r#"{{"s":"\\\\{p}"}}"#),
        r#"{"s":"\\ud842"}"#.to_string(),
        format!(r#"{{"s":"\\ud842{p}"}}"#),
        format!(r#"{{"s":"{p}A{p}"}}"#),
    ];
    assert_round_trip(dir.path(), "backslashes.jsonl", &lines, false);
}
