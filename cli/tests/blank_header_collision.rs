use crate::common::{run_on, run_on_two, stderr_of, stdout_of, write_file};

const FLAT: [&str; 5] = ["csv", "tsv", "psv", "txt", "xlsx"];

#[test]
fn verify_confirms_a_blank_name_beside_its_generated_name_and_the_file_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.jsonl", "{\"column_2\":1,\"\":2,\"x\":3}\n");
    for extension in FLAT {
        let output = dir.path().join(format!("out.{extension}"));
        let converted = run_on_two(
            &["convert", "--verify", "--overwrite", "-o"],
            &output,
            &input,
        );
        assert!(
            converted.status.success(),
            "{extension}: {}",
            stderr_of(&converted)
        );
        assert!(stdout_of(&converted).contains("✓ verified"), "{extension}");
        assert!(
            stderr_of(&converted).contains("column_3"),
            "{extension}: {}",
            stderr_of(&converted)
        );

        let inspected = run_on(&["inspect"], &output);
        assert!(
            inspected.status.success(),
            "{extension}: {}",
            stderr_of(&inspected)
        );
        assert!(stdout_of(&inspected).contains("columns: 3"), "{extension}");

        let again = dir.path().join(format!("again-{extension}.jsonl"));
        let reread = run_on_two(&["convert", "--overwrite", "-o"], &again, &output);
        assert!(
            reread.status.success(),
            "{extension}: {}",
            stderr_of(&reread)
        );
    }
}

#[test]
fn the_json_report_carries_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.jsonl", "{\"column_2\":1,\"\":2,\"x\":3}\n");
    let output = run_on(&["convert", "--json", "--to", "csv"], &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let notes = value["results"][0]["notes"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{value}");
    assert!(notes[0].as_str().unwrap().contains("column_3"), "{value}");
}

#[test]
fn output_without_a_header_row_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.jsonl", "{\"column_2\":1,\"\":2,\"x\":3}\n");
    let output = run_on(
        &["convert", "--verify", "--output-no-header", "--to", "csv"],
        &input,
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        !stderr_of(&output).contains("note:"),
        "{}",
        stderr_of(&output)
    );
}
