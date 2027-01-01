use crate::common::{run_on, run_with_stdin, stderr_of, stdout_of, write_file};

#[test]
fn tsv_token_writes_a_tab_delimited_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "records.csv", "id,name\n1,Amina\n2,Omar\n");

    let output = run_on(&["convert", "--to", "tsv"], &input);

    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("records.tsv")).unwrap(),
        "id\tname\n1\tAmina\n2\tOmar\n"
    );
}

#[test]
fn verify_confirms_a_tsv_written_from_a_file_or_from_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let csv = "id,name\n1,Amina\n2,Omar\n";
    let input = write_file(dir.path(), "records.csv", csv);
    let piped = dir.path().join("piped.tsv");

    let from_file = run_on(&["convert", "--to", "tsv", "--verify"], &input);
    let from_stdin = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            "csv",
            "--verify",
            "-o",
            piped.to_str().unwrap(),
        ],
        csv,
    );

    for output in [from_file, from_stdin] {
        assert!(output.status.success(), "stderr: {}", stderr_of(&output));
        assert!(
            stdout_of(&output).contains("(2 rows) ✓ verified"),
            "stdout: {}",
            stdout_of(&output)
        );
    }
}
