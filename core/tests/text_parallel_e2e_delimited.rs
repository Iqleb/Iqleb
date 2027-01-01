use std::fs;
use std::io::Write as _;
use std::path::Path;

use crate::text_parallel_e2e::support::*;

fn write_custom_dialect_csv(path: &Path) -> u64 {
    let mut w = fs::File::create(path).unwrap();
    writeln!(w, "# source comment").unwrap();
    writeln!(w, "'id','note'").unwrap();
    let rows = 500u64;
    for i in 0..rows {
        if i % 3 == 0 {
            writeln!(w, "'{i}','line one\nline two with \\'quote\\''").unwrap();
        } else {
            writeln!(w, "'{i}','plain-note-{i}'").unwrap();
        }
    }
    rows
}

#[test]
fn csv_parallel_matches_sequential_with_quoted_newlines() {
    if is_child() {
        child_convert();
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("quoted.csv");
    let rows = write_csv_with_quoted_newlines(&input);

    assert_parallel_parity(
        "text_parallel_e2e_delimited::csv_parallel_matches_sequential_with_quoted_newlines",
        FORCE_PARALLEL,
        &[],
        &input,
        "json",
        rows,
    );
}

fn assert_delimited_parallel_matches_sequential(test_name: &str, extension: &str, delimiter: char) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("quoted.{extension}"));
    let rows = write_delimited_with_quoted_newlines(&input, delimiter);

    assert_parallel_parity(test_name, FORCE_PARALLEL, &[], &input, "json", rows);
}

#[test]
fn tsv_parallel_matches_sequential_with_quoted_newlines() {
    if is_child() {
        child_convert();
        return;
    }
    assert_delimited_parallel_matches_sequential(
        "text_parallel_e2e_delimited::tsv_parallel_matches_sequential_with_quoted_newlines",
        "tsv",
        '\t',
    );
}

#[test]
fn psv_parallel_matches_sequential_with_quoted_newlines() {
    if is_child() {
        child_convert();
        return;
    }
    assert_delimited_parallel_matches_sequential(
        "text_parallel_e2e_delimited::psv_parallel_matches_sequential_with_quoted_newlines",
        "psv",
        '|',
    );
}

#[test]
fn semicolon_txt_parallel_matches_sequential_with_quoted_newlines() {
    if is_child() {
        child_convert();
        return;
    }
    assert_delimited_parallel_matches_sequential(
        "text_parallel_e2e_delimited::semicolon_txt_parallel_matches_sequential_with_quoted_newlines",
        "txt",
        ';',
    );
}

#[test]
fn custom_csv_dialect_forces_sequential_reading_above_the_parallel_threshold() {
    if is_child() {
        child_convert();
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("custom.csv");
    let rows = write_custom_dialect_csv(&input);
    let mut sequential_env = FORCE_SEQUENTIAL.to_vec();
    sequential_env.push((DIALECT_KEY, "single-quote"));
    let sequential_out = dir.path().join("sequential.json");
    run_child(
        "text_parallel_e2e_delimited::custom_csv_dialect_forces_sequential_reading_above_the_parallel_threshold",
        &sequential_env,
        &input,
        &sequential_out,
        Some(rows),
    );

    let fallback_marker = dir.path().join("fallback.marker");
    let mut above_threshold_env = FORCE_PARALLEL.to_vec();
    above_threshold_env.push((DIALECT_KEY, "single-quote"));
    above_threshold_env.push((MARKER_KEY, fallback_marker.to_str().unwrap()));
    above_threshold_env.push((EXPECT_MARKER_KEY, "absent"));
    let fallback_out = dir.path().join("fallback.json");
    run_child(
        "text_parallel_e2e_delimited::custom_csv_dialect_forces_sequential_reading_above_the_parallel_threshold",
        &above_threshold_env,
        &input,
        &fallback_out,
        Some(rows),
    );

    assert_eq!(
        fs::read(&sequential_out).unwrap(),
        fs::read(&fallback_out).unwrap(),
        "custom record markers must not reach the default-dialect splitter"
    );
}

#[test]
fn csv_to_parquet_stays_sequential_above_the_parallel_threshold() {
    if is_child() {
        child_convert();
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.csv");
    let rows = write_csv_with_quoted_newlines(&input);
    let marker = dir.path().join("parquet.marker");
    let mut env = FORCE_PARALLEL.to_vec();
    env.push((MARKER_KEY, marker.to_str().unwrap()));
    env.push((EXPECT_MARKER_KEY, "absent"));
    run_child(
        "text_parallel_e2e_delimited::csv_to_parquet_stays_sequential_above_the_parallel_threshold",
        &env,
        &input,
        &dir.path().join("output.parquet"),
        Some(rows),
    );
}

#[test]
fn a_quoted_newline_at_the_exact_split_point_is_not_a_boundary() {
    if is_child() {
        child_convert();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("boundary.csv");
    let mut w = fs::File::create(&input).unwrap();
    writeln!(w, "id,note").unwrap();
    writeln!(w, "0,{}", "x".repeat(43)).unwrap();
    writeln!(w, "1,\"before\nafter\"").unwrap();
    for i in 2..300u64 {
        writeln!(w, "{i},row-{i}").unwrap();
    }
    drop(w);
    let rows = 300u64;

    assert_parallel_parity(
        "text_parallel_e2e_delimited::a_quoted_newline_at_the_exact_split_point_is_not_a_boundary",
        FORCE_PARALLEL,
        &[],
        &input,
        "json",
        rows,
    );
}

#[test]
fn blank_header_cells_keep_their_names_on_the_parallel_path() {
    if is_child() {
        child_convert();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("by_region.csv");
    let mut w = fs::File::create(&input).unwrap();
    writeln!(w, ",,sales").unwrap();
    for i in 0..300u64 {
        writeln!(w, "north,{i},{}", i * 10).unwrap();
    }
    drop(w);
    let rows = 300u64;

    assert_parallel_parity(
        "text_parallel_e2e_delimited::blank_header_cells_keep_their_names_on_the_parallel_path",
        FORCE_PARALLEL,
        &[],
        &input,
        "json",
        rows,
    );
    let names: Vec<String> = iqleb_core::inspect(&dir.path().join("sequential.json"), None)
        .unwrap()
        .columns
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["column_1", "column_2", "sales"]);
}
