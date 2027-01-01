use crate::common::{run_on, stderr_of, write_file};

const SENTENCE: &str = "--verify=values can only check Parquet and Arrow IPC output, so nothing was converted. Convert to Parquet or Arrow IPC, or use --verify to check row and column counts.";

#[test]
fn values_verification_of_another_target_is_refused_with_the_whole_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "c1.csv", "a,b\n1,x\n");
    for target in ["xlsx", "tsv", "jsonl"] {
        let output = run_on(&["convert", "--verify=values", "--to", target], &input);
        assert_eq!(output.status.code(), Some(1), "{target}");
        assert!(
            stderr_of(&output).contains(SENTENCE),
            "{target}: {}",
            stderr_of(&output)
        );
        assert!(
            !dir.path().join(format!("c1.{target}")).exists(),
            "{target}"
        );
    }
}
