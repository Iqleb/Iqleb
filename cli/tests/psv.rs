use crate::common::{inspect_json, run_on, stderr_of, write_file};

#[test]
fn psv_token_writes_a_pipe_delimited_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.csv", "id,name\n1,Amina\n2,Omar\n");

    let output = run_on(&["convert", "--to", "psv"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("records.psv")).unwrap(),
        "id|name\n1|Amina\n2|Omar\n"
    );
}

#[test]
fn psv_input_converts_to_csv() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.psv", "id|city\n10|Berlin\n20|Cairo\n");

    let output = run_on(&["convert", "--to", "csv"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("data.csv")).unwrap(),
        "id,city\n10,Berlin\n20,Cairo\n"
    );
}

#[test]
fn psv_inspect_json_reports_psv_format() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "items.psv", "sku|qty\nA1|5\nB2|12\n");

    let parsed = inspect_json(&input);

    assert_eq!(parsed["format"], "psv");
    assert_eq!(parsed["columns"].as_array().unwrap().len(), 2);
}
