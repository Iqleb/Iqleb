use crate::common::{run_on_two, run_with_stdin, stderr_of, write_file};

fn convert_json(name: &str, content: &[u8]) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    let result = run_on_two(
        &["convert", "--json", "--to", "parquet", "-o"],
        dir.path().join("out.parquet"),
        &input,
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn the_json_report_keeps_the_invalid_data_kind_with_the_new_text() {
    for (name, content, detail) in [
        (
            "plain.csv.gz",
            &b"a,b\n1,x\n"[..],
            "it is not compressed; drop the .gz suffix (plain.csv)",
        ),
        (
            "pretty.jsonl",
            &b"[\n  {\"a\":1}\n]\n"[..],
            "the line is damaged or not valid JSON at line 1, col 1; if this is a complete JSON array, name it .json to read it",
        ),
        (
            "as_csv.json",
            &b"a,b\n1,x\n"[..],
            "the JSON is damaged or not valid at line 1, col 1. If this is delimited text, name it .csv, .tsv or .psv",
        ),
    ] {
        let report = convert_json(name, content);
        assert_eq!(report["results"][0]["errorKind"], "invalid-data", "{name}");
        assert_eq!(
            report["results"][0]["errorFields"]["detail"], detail,
            "{name}"
        );
    }
}

#[test]
fn standard_input_is_told_which_flag_to_pass() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.parquet");
    for (from, content, expected) in [
        (
            "jsonl",
            &b"[\n  {\"a\":1}\n]\n"[..],
            "standard input isn't valid — expected JSONL: the line is damaged or not valid JSON at line 1, col 1; if this is a complete JSON array, pass --from json to read it",
        ),
        (
            "json",
            &b"a,b\n1,x\n"[..],
            "If this is delimited text, pass --from csv, tsv or psv",
        ),
    ] {
        let result = run_with_stdin(
            &[
                "convert",
                "-",
                "--from",
                from,
                "--to",
                "parquet",
                "-o",
                out.to_str().unwrap(),
            ],
            content,
        );
        assert!(!result.status.success());
        let message = stderr_of(&result);
        assert!(message.contains(expected), "{from}: {message}");
    }
}
