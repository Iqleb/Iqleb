use crate::common::{core_fixture, run_between, run_on, run_on_last, write_file};

const REFUSAL: &str = "it was compressed by pyarrow 0.17, before the Arrow format had a compression field, and Iqleb does not read that layout";

fn fixture(path: &str) -> Vec<u8> {
    std::fs::read(core_fixture(path)).unwrap()
}

#[test]
fn convert_and_inspect_refuse_a_pyarrow_0_17_lz4_file_with_the_same_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "v017.feather",
        fixture("arrow-experimental-compression/pyarrow_0_17_lz4.feather"),
    );
    let output = dir.path().join("out.csv");
    let convert = run_on_last(&["convert"], &input, &["--to", "csv", "-o"], &output);
    let inspect = run_on(&["inspect"], &input);
    for run in [convert, inspect] {
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert!(!run.status.success(), "{run:?}");
        assert!(stderr.contains(REFUSAL), "{stderr}");
    }
    assert!(!output.exists());
}

#[test]
fn a_dry_run_plans_the_legacy_file_like_a_damaged_one_because_it_reads_no_arrow_content() {
    let dir = tempfile::tempdir().unwrap();
    let legacy = write_file(
        dir.path(),
        "v017.feather",
        fixture("arrow-experimental-compression/pyarrow_0_17_lz4.feather"),
    );
    let damaged = write_file(
        dir.path(),
        "m1.arrow",
        fixture("arrow-damaged-body/m1.arrow"),
    );
    for input in [legacy, damaged] {
        let run = run_between(&["convert"], &input, &["--to", "csv", "--dry-run"]);
        assert!(run.status.success(), "{run:?}");
        assert!(
            String::from_utf8_lossy(&run.stdout).contains("would convert"),
            "{run:?}"
        );
    }
}
