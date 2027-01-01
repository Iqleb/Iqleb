use std::path::{Path, PathBuf};

const BUDGET_MIB: usize = 100;
const COLUMN_LIMIT: usize = 20_480;

fn with_small_budget() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| std::env::set_var("IQLEB_MEMORY_BUDGET_MB", BUDGET_MIB.to_string()));
}

fn csv_with_header_fields(dir: &Path, fields: usize) -> PathBuf {
    let delimiters = ",".repeat(fields - 1);
    let path = dir.join(format!("w{fields}.csv"));
    std::fs::write(&path, format!("{delimiters}\n{delimiters}\n")).unwrap();
    path
}

#[test]
fn a_header_that_fits_a_small_memory_budget_is_read() {
    with_small_budget();
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_header_fields(dir.path(), COLUMN_LIMIT);
    let inspected = iqleb_core::inspect(&input, None).expect("fits the budget");
    assert_eq!(inspected.columns.len(), COLUMN_LIMIT);
}

#[test]
fn a_header_one_column_over_a_small_memory_budget_is_refused() {
    with_small_budget();
    let dir = tempfile::tempdir().unwrap();
    let input = csv_with_header_fields(dir.path(), COLUMN_LIMIT + 1);
    let error = iqleb_core::inspect(&input, None).expect_err("over the budget");
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(
        error.to_string().contains("20,481 delimited-text columns"),
        "{error}"
    );
    assert!(error.to_string().contains("limit is 100 MiB"), "{error}");
}

#[test]
fn the_header_after_a_sep_line_is_held_to_the_memory_budget() {
    with_small_budget();
    let dir = tempfile::tempdir().unwrap();
    let header = ";".repeat(COLUMN_LIMIT);
    let input = dir.path().join("sep.csv");
    std::fs::write(&input, format!("sep=;\n{header}\n{header}\n")).unwrap();
    let error = iqleb_core::inspect(&input, None).expect_err("over the budget");
    assert!(
        error.to_string().contains("20,481 delimited-text columns"),
        "{error}"
    );
}
