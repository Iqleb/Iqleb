use std::fs;
use std::path::Path;

use crate::text_parallel_e2e::support::*;

fn csv(path: &Path, rows: usize, columns: usize, cell: &str) {
    let header = (0..columns)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",");
    let record = if cell.is_empty() {
        format!("1{}\n", ",".repeat(columns - 1))
    } else {
        format!("{}\n", vec![cell; columns].join(","))
    };
    fs::write(path, format!("{header}\n{}", record.repeat(rows))).unwrap();
}

#[test]
fn a_sparse_wide_csv_over_the_parallel_threshold_converts_like_the_sequential_reader() {
    let test_name =
        "text_parallel_e2e_sparse_wide::a_sparse_wide_csv_over_the_parallel_threshold_converts_like_the_sequential_reader";
    if is_child() {
        child_convert();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (rows, columns) in [
        (700, 16_384),
        (3_000, 4_096),
        (2_000, 8_192),
        (3_000, 2_600),
    ] {
        let input = dir.path().join(format!("sparse-{columns}.csv"));
        csv(&input, rows, columns, "");
        let sequential = dir.path().join(format!("sequential-{columns}.arrow"));
        run_child(
            test_name,
            FORCE_SEQUENTIAL,
            &input,
            &sequential,
            Some(rows as u64),
        );
        let default = dir.path().join(format!("default-{columns}.arrow"));
        let marker = default.with_extension("parallel-workers");
        let result = run_child_output(
            test_name,
            &[(MARKER_KEY, marker.to_str().unwrap())],
            &input,
            &default,
            Some(rows as u64),
        );
        assert!(
            crate::common::passed_one_test(&result),
            "{columns} columns: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(!marker.exists(), "{columns} columns: the pool was planned");
        assert_eq!(
            fs::read(&default).unwrap(),
            fs::read(&sequential).unwrap(),
            "{columns} columns"
        );
    }
}

#[test]
fn a_sparse_csv_that_decodes_inside_the_limit_and_a_dense_wide_csv_still_use_the_pool() {
    let test_name =
        "text_parallel_e2e_sparse_wide::a_sparse_csv_that_decodes_inside_the_limit_and_a_dense_wide_csv_still_use_the_pool";
    if is_child() {
        child_convert();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (rows, columns, cell) in [(5_000, 2_000, ""), (700, 16_384, "1")] {
        let input = dir.path().join(format!("kept-{columns}.csv"));
        csv(&input, rows, columns, cell);
        let output = dir.path().join(format!("kept-{columns}.arrow"));
        if !run_parallel_child(test_name, &[], &input, &output, Some(rows as u64)) {
            return;
        }
    }
}
