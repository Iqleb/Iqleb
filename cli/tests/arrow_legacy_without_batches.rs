use crate::common::{run_on, run_on_last, write_file};

const LEGACY_WITHOUT_BATCHES: &[u8] = &[
    65, 82, 82, 79, 87, 49, 0, 0, 116, 0, 0, 0, 16, 0, 0, 0, 0, 0, 10, 0, 12, 0, 10, 0, 9, 0, 4, 0,
    10, 0, 0, 0, 16, 0, 0, 0, 0, 1, 3, 0, 8, 0, 8, 0, 0, 0, 4, 0, 8, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0,
    0, 20, 0, 0, 0, 16, 0, 22, 0, 16, 0, 0, 0, 15, 0, 4, 0, 0, 0, 8, 0, 16, 0, 0, 0, 24, 0, 0, 0,
    28, 0, 0, 0, 0, 0, 0, 3, 24, 0, 0, 0, 0, 0, 6, 0, 8, 0, 6, 0, 6, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0,
    0, 1, 0, 0, 0, 102, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 12, 0, 20, 0, 18, 0, 12, 0, 8, 0, 4, 0,
    12, 0, 0, 0, 104, 0, 0, 0, 108, 0, 0, 0, 16, 0, 0, 0, 0, 0, 3, 0, 8, 0, 8, 0, 0, 0, 4, 0, 8, 0,
    0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 20, 0, 0, 0, 16, 0, 22, 0, 16, 0, 0, 0, 15, 0, 4, 0, 0, 0, 8, 0,
    16, 0, 0, 0, 24, 0, 0, 0, 28, 0, 0, 0, 0, 0, 0, 3, 24, 0, 0, 0, 0, 0, 6, 0, 8, 0, 6, 0, 6, 0,
    0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 102, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    136, 0, 0, 0, 65, 82, 82, 79, 87, 49,
];

#[test]
fn a_legacy_arrow_file_without_batches_converts_and_inspects() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "legacy.arrow", LEGACY_WITHOUT_BATCHES);
    let output = dir.path().join("out.csv");
    let converted = run_on_last(&["convert"], &input, &["--to", "csv", "-o"], &output);
    assert!(converted.status.success(), "{converted:?}");
    assert_eq!(std::fs::read_to_string(&output).unwrap().trim_end(), "f");
    let inspected = run_on(&["inspect"], &input);
    assert!(inspected.status.success(), "{inspected:?}");
    assert!(String::from_utf8_lossy(&inspected.stdout).contains("rows:    0"));
}
