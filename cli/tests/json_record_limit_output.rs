use crate::common::{run_on_two, stderr_of, write_file};

const READ_LIMIT: usize = 16 * 1024 * 1024;

fn assert_refused_with_verify(name: &str, contents: String, phrases: [&str; 2]) {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, contents);
    let output = dir.path().join("out.jsonl");
    let result = run_on_two(&["convert", "--verify", "-o"], &output, &input);
    let message = stderr_of(&result);
    assert_eq!(result.status.code(), Some(1), "{message}");
    for phrase in phrases {
        assert!(message.contains(phrase), "{message}");
    }
    assert!(!message.contains("crafted"), "{message}");
    assert!(!message.contains("Verification failed"), "{message}");
    assert!(!output.exists());
}

#[test]
fn an_oversize_record_is_refused_for_jsonl_with_verify_and_never_called_crafted() {
    assert_refused_with_verify(
        "big.csv",
        format!("s,i\n{},1\ny,2\n", "x".repeat(READ_LIMIT)),
        ["Record 1 encodes to", "Parquet, Arrow or CSV"],
    );
}

#[test]
fn wide_names_are_refused_for_jsonl_with_verify_and_never_called_crafted() {
    let header = (0..100)
        .map(|i| format!("c{i:03}{}", "n".repeat(20_000)))
        .collect::<Vec<_>>()
        .join(",");
    let row = vec!["1"; 100].join(",");
    assert_refused_with_verify(
        "names.csv",
        format!("{header}\n{row}\n"),
        ["column names total", "1.0 MiB"],
    );
}
