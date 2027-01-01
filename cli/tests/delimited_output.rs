use crate::common::{run_on, stderr_of, write_file};

#[test]
fn delimited_text_with_custom_delimiter_and_headerless() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.csv", "id,name\n1,Amina\n2,Omar\n");

    let output = run_on(
        &[
            "convert",
            "--to",
            "delimited-text",
            "--output-delimiter",
            ";",
            "--output-no-header",
        ],
        &input,
    );

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("records.txt")).unwrap(),
        "1;Amina\n2;Omar\n"
    );
}

#[test]
fn delimited_text_with_crlf_and_verify() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.csv", "id,name\n1,Amina\n2,Omar\n");

    let output = run_on(
        &[
            "convert",
            "--to",
            "delimited-text",
            "--output-delimiter",
            "|",
            "--line-ending",
            "crlf",
            "--verify",
        ],
        &input,
    );

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let bytes = std::fs::read(dir.path().join("records.txt")).unwrap();
    assert_eq!(bytes, b"id|name\r\n1|Amina\r\n2|Omar\r\n");
}

#[test]
fn delimited_text_defaults_to_comma() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.tsv", "id\tname\n1\tAmina\n");

    let output = run_on(&["convert", "--to", "delimited-text", "--verify"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("records.txt")).unwrap(),
        "id,name\n1,Amina\n"
    );
}

#[test]
fn fixed_targets_reject_custom_output_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.csv", "id,name\n1,Amina\n");

    let output = run_on(
        &["convert", "--to", "tsv", "--output-delimiter", ";"],
        &input,
    );

    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("unsupported") || stderr.contains("delimiter"),
        "stderr: {stderr}"
    );
}

#[test]
fn invalid_output_delimiter_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.csv", "id,name\n1,Amina\n");

    let output = run_on(
        &[
            "convert",
            "--to",
            "delimited-text",
            "--output-delimiter",
            "\"",
        ],
        &input,
    );

    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("delimiter") || stderr.contains("invalid"),
        "stderr: {stderr}"
    );
}
