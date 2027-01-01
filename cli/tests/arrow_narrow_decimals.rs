use crate::common::{core_fixture, run_in as run, stdout_of};
use serde_json::Value;
use std::path::Path;

fn copied_fixture(dir: &Path) {
    let source = core_fixture("arrow-narrow-decimals/dec3264.arrow");
    std::fs::copy(source, dir.join("dec3264.arrow")).unwrap();
}

#[test]
fn a_dry_run_and_the_real_run_both_convert_a_narrow_decimal_file() {
    let dir = tempfile::tempdir().unwrap();
    copied_fixture(dir.path());
    let dry = run(
        dir.path(),
        &[
            "convert",
            "dec3264.arrow",
            "--to",
            "csv",
            "--dry-run",
            "--json",
        ],
    );
    let plan: Value = serde_json::from_str(&stdout_of(&dry)).unwrap();
    assert_eq!(plan["would_convert"], 1);
    assert_eq!(plan["refused"], 0);
    let real = run(
        dir.path(),
        &["convert", "dec3264.arrow", "--to", "csv", "-o", "out.csv"],
    );
    assert_eq!(real.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("out.csv")).unwrap(),
        "d32,d64\n1.25,1234567.89\n,0.01\n-9.99,\n"
    );
    let inspected = run(dir.path(), &["inspect", "dec3264.arrow"]);
    assert_eq!(inspected.status.code(), Some(0));
}

#[test]
fn verify_accepts_a_narrow_decimal_conversion() {
    let dir = tempfile::tempdir().unwrap();
    copied_fixture(dir.path());
    for target in ["csv", "jsonl", "parquet", "xlsx"] {
        let out = format!("out.{target}");
        let real = run(
            dir.path(),
            &[
                "convert",
                "dec3264.arrow",
                "--to",
                target,
                "-o",
                &out,
                "--verify",
            ],
        );
        assert_eq!(real.status.code(), Some(0), "{target}");
    }
}
