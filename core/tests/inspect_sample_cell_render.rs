use crate::common;
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, OutputFormat};
use serde_json::Value;

const SAMPLE_CELL_MAX_CHARS: usize = 256;

fn capped(text: String) -> String {
    match text.char_indices().nth(SAMPLE_CELL_MAX_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

fn expected_cell(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(capped(text.clone())),
        Value::Number(number) if number.is_f64() => {
            Some(capped(number.to_string().replace("e+", "e")))
        }
        other => Some(capped(other.to_string())),
    }
}

fn rows() -> String {
    let long: Vec<String> = (0..120)
        .map(|i| format!("{{\"z\":{i},\"a\":[{i}.5,null]}}"))
        .collect();
    let lines = [
        r#"{"n":{"z":1,"a":[0.1,1e300,-2.5e-7,100000.0],"m":{"k":null,"b":"x"}},"s":"plain"}"#
            .to_string(),
        r#"{"n":{"z":2,"a":[],"m":{}},"s":null}"#.to_string(),
        format!(
            "{{\"n\":{{\"z\":3,\"a\":[[1,2],[3,[4,5]]],\"m\":{{\"k\":[{}]}}}},\"s\":\"é\"}}",
            long.join(",")
        ),
        r#"{"n":null,"s":"tail"}"#.to_string(),
    ];
    lines.join("\n") + "\n"
}

#[test]
fn sample_cells_of_files_that_fit_match_the_full_render() {
    let dir = tempfile::tempdir().unwrap();
    let input = common::write_file(dir.path(), "rows.jsonl", rows());
    let source = common::write_file(
        dir.path(),
        "rows.json",
        format!("[{}]", rows().trim_end().replace('\n', ",")),
    );
    let output = dir.path().join("rows.out.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    convert(&source, &output, &options, |_| {}).unwrap();
    let rendered: Vec<Value> = std::fs::read_to_string(&output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let inspection = inspect(&input, None).unwrap();
    assert_eq!(inspection.sample.len(), rendered.len());
    for (cells, record) in inspection.sample.iter().zip(&rendered) {
        for (cell, column) in cells.iter().zip(&inspection.columns) {
            assert_eq!(
                *cell,
                expected_cell(&record[&column.name]),
                "{}",
                column.name
            );
        }
    }
    assert!(inspection.sample[2][0].as_deref().unwrap().ends_with('…'));
}
