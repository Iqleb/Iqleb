use crate::common::{core_fixture, run_between, run_on, run_on_last, write_file};

const REFUSAL: &str =
    "Column 'u' uses an Arrow type (Union(Dense, 0: (\"0\": non-null Int64), 1: (\"1\": non-null Utf8))) that Iqleb can't convert yet.";

fn union_file(dir: &std::path::Path) -> std::path::PathBuf {
    write_file(
        dir,
        "union.arrow",
        std::fs::read(core_fixture("arrow-union/union.arrow")).unwrap(),
    )
}

#[test]
fn a_dry_run_plans_an_arrow_union_file_as_would_convert() {
    let dir = tempfile::tempdir().unwrap();
    let input = union_file(dir.path());
    let dry_run = run_between(
        &["convert"],
        &input,
        &["--to", "csv", "--dry-run", "--json"],
    );
    assert_eq!(dry_run.status.code(), Some(0), "{dry_run:?}");
    let plan: serde_json::Value = serde_json::from_slice(&dry_run.stdout).unwrap();
    assert_eq!(plan["would_convert"], 1, "{plan}");
    assert_eq!(plan["refused"], 0, "{plan}");
    assert_eq!(plan["results"][0]["status"], "would_convert", "{plan}");
}

#[test]
fn convert_refuses_an_arrow_union_file_with_the_unsupported_type_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = union_file(dir.path());
    let output = dir.path().join("out.csv");
    let convert = run_on_last(&["convert"], &input, &["--to", "csv", "-o"], &output);
    assert_eq!(convert.status.code(), Some(1), "{convert:?}");
    assert!(
        String::from_utf8_lossy(&convert.stderr).contains(REFUSAL),
        "{convert:?}"
    );
    assert!(!output.exists());
}

#[test]
fn inspect_refuses_an_arrow_union_file_with_the_unsupported_type_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = union_file(dir.path());
    let inspect = run_on(&["inspect"], &input);
    assert_eq!(inspect.status.code(), Some(1), "{inspect:?}");
    assert!(
        String::from_utf8_lossy(&inspect.stderr).contains(REFUSAL),
        "{inspect:?}"
    );
}
