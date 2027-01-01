use crate::common::{run_on, stderr_of, write_file};

#[test]
fn default_conversion_of_a_column_of_empty_objects_writes_parquet_and_names_the_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "events.json",
        r#"[{"id": 1, "meta": {}}, {"id": 2, "meta": {}}]"#,
    );

    let output = run_on(&["convert"], &input);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(dir.path().join("events.parquet").is_file());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("note: Wrote empty objects ({}) in column 'meta' as JSON text"),
        "{stderr}"
    );

    let output = run_on(&["convert", "--json", "--overwrite"], &input);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let note = value["results"][0]["notes"][0].as_str().unwrap_or_default();
    assert!(note.contains("column 'meta'"), "{value}");
}
