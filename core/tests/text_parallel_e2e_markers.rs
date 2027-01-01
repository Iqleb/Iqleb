use std::fs;

use crate::text_parallel_e2e::support::*;

#[test]
fn parallel_path_marker_distinguishes_fallback_and_parallel() {
    if is_child() {
        child_convert();
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.csv");
    write_csv_with_quoted_newlines(&input);
    let sequential = dir.path().join("sequential.json");
    let sequential_marker = dir.path().join("sequential.marker");
    let sequential_marker_text = sequential_marker.to_str().unwrap().to_owned();
    let sequential_env = [
        ("IQLEB_CPU_BUDGET", "1"),
        ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512"),
        (MARKER_KEY, sequential_marker_text.as_str()),
        (EXPECT_MARKER_KEY, "absent"),
    ];
    run_child(
        "text_parallel_e2e_markers::parallel_path_marker_distinguishes_fallback_and_parallel",
        &sequential_env,
        &input,
        &sequential,
        None,
    );

    let parallel = dir.path().join("parallel.json");
    if !run_parallel_child(
        "text_parallel_e2e_markers::parallel_path_marker_distinguishes_fallback_and_parallel",
        &[("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512")],
        &input,
        &parallel,
        None,
    ) {
        return;
    }
    assert_eq!(
        fs::read(sequential).unwrap(),
        fs::read(parallel).unwrap(),
        "resource fallback and parallel conversion must produce identical JSON bytes"
    );
}

#[test]
fn a_parallel_regression_fails_when_its_reader_stays_sequential() {
    if is_child() {
        child_convert();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("quoted.csv");
    write_csv_with_quoted_newlines(&input);
    let output = dir.path().join("parallel.json");
    let mut one_cpu = FORCE_PARALLEL.to_vec();
    one_cpu.push(("IQLEB_CPU_BUDGET", "1"));
    let outcome = std::panic::catch_unwind(|| {
        run_parallel_child(
            "text_parallel_e2e_markers::a_parallel_regression_fails_when_its_reader_stays_sequential",
            &one_cpu,
            &input,
            &output,
            None,
        )
    });
    assert_eq!(outcome.is_err(), has_four_logical_cpus());
}
