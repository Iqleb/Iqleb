use crate::common::{self, inspect_text, run_on_last, stderr_of, write_file};

fn inspect_json(name: &str, contents: &str) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    common::inspect_json(write_file(dir.path(), name, contents))
}

fn extremes(contents: &str) -> (String, String) {
    let stats = inspect_json("v.csv", contents)["columns"][0]["stats"].clone();
    let text = |key: &str| stats[key].as_str().unwrap().to_string();
    (text("min"), text("max"))
}

fn table(stdout: &str) -> String {
    let start = stdout.find("  name").unwrap();
    stdout[start..].to_string()
}

fn column_table(stdout: &str) -> String {
    let table = table(stdout);
    table.split("\n\nsample").next().unwrap().to_string()
}

#[test]
fn zero_extremes_do_not_depend_on_row_order() {
    for (first, second) in [
        ("v\n0.0\n-0.0\n", "v\n-0.0\n0.0\n"),
        ("v\n1.5\n0.0\n-0.0\n", "v\n1.5\n-0.0\n0.0\n"),
        ("v\n-1.5\n0.0\n-0.0\n", "v\n-1.5\n-0.0\n0.0\n"),
    ] {
        assert_eq!(extremes(first), extremes(second), "{first:?}");
        assert_eq!(
            column_table(&inspect_text("v.csv", first)),
            column_table(&inspect_text("v.csv", second))
        );
    }
    assert_eq!(extremes("v\n0.0\n-0.0\n"), ("0.0".into(), "0.0".into()));
    assert_eq!(extremes("v\n-0.0\n"), ("0.0".into(), "0.0".into()));
    assert_eq!(extremes("v\n0.0\n"), ("0.0".into(), "0.0".into()));
}

#[test]
fn a_large_float_prints_the_way_a_delimited_conversion_writes_it() {
    let contents = "v\n1e22\n1.7976931348623157e308\n5e-324\n1.5\n1e16\n0.0001\n1e-7\n-1e22\n";
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "f.csv", contents);
    let converted = dir.path().join("out.tsv");
    let status = run_on_last(&["convert"], &input, &["--to", "tsv", "-o"], &converted);
    assert!(status.status.success(), "stderr: {}", stderr_of(&status));
    let cells: Vec<String> = std::fs::read_to_string(&converted)
        .unwrap()
        .lines()
        .skip(1)
        .map(str::to_string)
        .collect();

    let json = inspect_json("f.csv", contents);
    let sample: Vec<String> = json["sample"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row[0].as_str().unwrap().to_string())
        .collect();
    assert_eq!(sample, cells);
    assert_eq!(sample[0], "1e22");
    assert_eq!(sample[1], "1.7976931348623157e308");

    let stats = &json["columns"][0]["stats"];
    assert_eq!(stats["min"], "-1e22");
    assert_eq!(stats["max"], "1.7976931348623157e308");

    let text = inspect_text("f.csv", contents);
    assert!(text.contains("-1e22  1.7976931348623157e308"), "{text}");
    assert!(!text.contains("e+"), "{text}");
}

#[test]
fn placeholders_in_the_data_are_quoted_in_the_text_report() {
    let contents = "a,b\n∅,—\n,x\n—,∅\n";
    let expected = "  name  type    nulls  distinct  min  max\n  \
                    ----  ------  -----  --------  ---  ---\n  \
                    a     string      1         2  \"—\"  \"∅\"\n  \
                    b     string      0         3  x    \"∅\"\n\n\
                    sample (3 rows):\n  \
                    \"∅\" | \"—\"\n  \
                    ∅ | x\n  \
                    \"—\" | \"∅\"\n";
    let report = inspect_text("markers.csv", contents);
    assert!(
        report.starts_with("format:  CSV\nrows:    3\ncolumns: 2\n"),
        "{report}"
    );
    assert_eq!(table(&report), expected);

    let json = inspect_json("markers.csv", contents);
    assert_eq!(
        json["sample"],
        serde_json::json!([["∅", "—"], [null, "x"], ["—", "∅"]])
    );
    assert_eq!(json["columns"][0]["stats"]["min"], "—");
}
