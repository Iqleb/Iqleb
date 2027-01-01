use crate::common;

use common::{iqleb, run_with_stdin, stderr_of, stdout_of, write_file};
use std::path::Path;

const CSV: &str = "id,qty\n001,2\n002,3\n";
const SCHEMA: &str = r#"{"version": 1, "columns": {"id": "text"}}"#;

fn assert_schema_kept(dir: &Path, args: &[&str]) {
    let output = iqleb()
        .current_dir(dir)
        .args(["convert", "--schema-file", "orders.json"])
        .args(args)
        .output()
        .unwrap();
    let text = format!("{}{}", stderr_of(&output), stdout_of(&output));
    assert_eq!(output.status.code(), Some(1), "{args:?}: {text}");
    assert!(
        text.contains("it is the file given to --schema-file"),
        "{args:?}: {text}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("orders.json")).unwrap(),
        SCHEMA,
        "{args:?}"
    );
}

#[test]
fn an_output_that_would_replace_the_schema_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "orders.csv", CSV);
    write_file(dir.path(), "more.csv", CSV);
    write_file(dir.path(), "orders.json", SCHEMA);
    for args in [
        &["orders.csv", "--to", "json"][..],
        &["orders.csv", "-o", "orders.json"],
        &["orders.csv", "-o", "./orders.json", "--overwrite"],
        &["orders.csv", "--to", "json", "--skip-existing"],
        &["orders.csv", "--to", "json", "--json"],
        &["orders.csv", "--to", "json", "--dry-run"],
        &["orders.csv", "more.csv", "--to", "json"],
        &["orders.csv", "more.csv", "--to", "json", "--dry-run"],
    ] {
        assert_schema_kept(dir.path(), args);
    }
    assert!(!dir.path().join("more.json").exists());
}

#[test]
fn piped_input_cannot_replace_the_schema_file() {
    let dir = tempfile::tempdir().unwrap();
    let schema = write_file(dir.path(), "orders.json", SCHEMA);
    let schema = schema.to_str().unwrap();
    let output = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--schema-file",
            schema,
            "-o",
            schema,
        ],
        CSV,
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr_of(&output));
    assert!(stderr_of(&output).contains("--schema-file"));
    assert_eq!(std::fs::read_to_string(schema).unwrap(), SCHEMA);
}

#[test]
fn another_output_name_still_converts_with_the_schema() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "orders.csv", CSV);
    write_file(dir.path(), "orders.json", SCHEMA);
    let output = iqleb()
        .current_dir(dir.path())
        .args(["convert", "orders.csv", "--schema-file", "orders.json"])
        .args(["-o", "rows.json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
}
