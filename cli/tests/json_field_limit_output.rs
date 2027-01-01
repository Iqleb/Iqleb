use crate::common::{
    listing as directory_entries, run_between, run_on_two, stderr_of, stdout_of, write_file,
};
use std::path::{Path, PathBuf};

fn wide_csv(dir: &Path, name: &str, width: usize) -> PathBuf {
    let header = (0..width)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let record = (0..width)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",");
    write_file(dir, name, format!("{header}\n{record}\n"))
}

#[test]
fn a_wide_table_is_refused_for_json_and_jsonl_with_or_without_verify() {
    for extension in ["json", "jsonl"] {
        for verify in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let input = wide_csv(dir.path(), "wide.csv", 4_097);
            let output = dir.path().join(format!("wide.{extension}"));
            let args: &[&str] = if verify {
                &["convert", "--verify", "-o"]
            } else {
                &["convert", "-o"]
            };
            let result = run_on_two(args, &output, &input);
            let message = stderr_of(&result);
            assert_eq!(
                result.status.code(),
                Some(1),
                "{extension} {verify}: {message}"
            );
            assert!(
                message.contains("supports up to 4,096 columns")
                    && message.contains("this file has 4,097 columns")
                    && message.contains("CSV, Parquet, or Arrow"),
                "{message}"
            );
            assert!(!message.contains("crafted"), "{message}");
            assert!(!message.contains("Verification failed"), "{message}");
            assert_eq!(directory_entries(dir.path()), ["wide.csv"]);
        }
    }
}

#[test]
fn exactly_the_reader_limit_converts_and_verifies() {
    for extension in ["json", "jsonl"] {
        let dir = tempfile::tempdir().unwrap();
        let input = wide_csv(dir.path(), "fits.csv", 4_096);
        let output = dir.path().join(format!("fits.{extension}"));
        let result = run_on_two(&["convert", "--verify", "-o"], &output, &input);
        assert!(result.status.success(), "{}", stderr_of(&result));
        assert!(output.exists());
    }
}

#[test]
fn standard_output_refuses_a_wide_table_without_writing() {
    for extension in ["json", "jsonl"] {
        let dir = tempfile::tempdir().unwrap();
        let input = wide_csv(dir.path(), "wide.csv", 4_097);
        let result = run_between(&["convert"], &input, &["--to", extension]);
        assert_eq!(result.status.code(), Some(1), "{}", stderr_of(&result));
        assert!(stdout_of(&result).is_empty());
        assert!(stderr_of(&result).contains("this file has 4,097 columns"));
    }
}
