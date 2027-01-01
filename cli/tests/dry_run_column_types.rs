use crate::common::{iqleb, run_in, stderr_of, stdout_of, write_file};
use serde_json::Value;
use std::path::Path;
use std::process::Output;

const CSV: &str = "id,qty\n001,9007199254740993\n002,2\n";
const FLAGS: [&str; 4] = ["--column-type", "id=TEXT", "--column-type", "qty=Int64"];

fn run(dir: &Path, args: &[&str]) -> Output {
    iqleb()
        .current_dir(dir)
        .arg("convert")
        .args(args)
        .args(FLAGS)
        .output()
        .unwrap()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stdout_of(output)))
}

#[test]
fn plan_names_the_requested_types_a_real_run_reports_and_reads_no_rows() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", CSV);
    write_file(dir.path(), "bad.csv", "id,qty\n001,x\n");
    write_file(dir.path(), "table.json", "[{\"id\":1}]");

    let real = run(dir.path(), &["data.csv", "--json"]);
    assert!(real.status.success(), "{}", stderr_of(&real));
    let requested = json(&real)["results"][0]["columnTypes"]["requested"].clone();
    assert_eq!(requested.as_array().unwrap().len(), 2);
    std::fs::remove_file(dir.path().join("data.parquet")).unwrap();

    let dry = run(dir.path(), &["data.csv", "bad.csv", "--dry-run", "--json"]);
    assert!(dry.status.success(), "{}", stderr_of(&dry));
    let plan = json(&dry);
    assert_eq!(plan["plan"], 1);
    for entry in plan["results"].as_array().unwrap() {
        assert_eq!(entry["columnTypes"]["requested"], requested);
        assert!(entry["columnTypes"].get("fallbacks").is_none());
    }
    assert!(!dir.path().join("data.parquet").exists());
    assert!(!dir.path().join("bad.parquet").exists());

    let text = run(dir.path(), &["data.csv", "--dry-run"]);
    assert!(
        stdout_of(&text).contains("  schema: id=text, qty=int64\n"),
        "{}",
        stdout_of(&text)
    );

    let plain = run_in(dir.path(), &["convert", "data.csv", "--dry-run", "--json"]);
    assert!(json(&plain)["results"][0].get("columnTypes").is_none());
}
