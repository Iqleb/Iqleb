use std::env;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use iqleb_core::convert;

use crate::text_parallel_e2e::support::*;

#[test]
fn a_dropped_parallel_range_fails_and_preserves_existing_output() {
    if is_child() {
        let (input, output) = child_paths();
        let result = convert(&input, &output, &child_options(&output), |_| {});
        let marker = PathBuf::from(env::var(MARKER_KEY).expect("marker path"));
        if result.is_ok() && !marker.exists() {
            std::process::exit(42);
        }
        let err = result.expect_err("a missing range must fail the conversion");
        assert_eq!(err.kind(), "read-failed");
        assert!(
            err.to_string().contains("parallel text worker"),
            "unexpected error: {err}"
        );
        assert_eq!(fs::read(output).unwrap(), b"old complete output");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("worker-exit.csv");
    {
        let mut w = fs::File::create(&input).unwrap();
        writeln!(w, "id,name").unwrap();
        for i in 0..1_000u64 {
            writeln!(w, "{i},row-{i}").unwrap();
        }
    }
    let output = dir.path().join("out.json");
    fs::write(&output, b"old complete output").unwrap();
    let mut child_env = FORCE_PARALLEL.to_vec();
    child_env.push((EXIT_RANGE_KEY, "1"));

    run_parallel_failure_child(
        "text_parallel_e2e_failures::a_dropped_parallel_range_fails_and_preserves_existing_output",
        &child_env,
        &input,
        &output,
        None,
    );
}

fn child_refuses() {
    let (input, output) = child_paths();
    let err = convert(&input, &output, &child_options(&output), |_| {})
        .expect_err("an unbalanced quote must refuse the file");
    assert_eq!(err.kind(), "invalid-data", "{err}");
    let detail = env::var(EXPECT_DETAIL_KEY).expect("child needs the expected detail");
    assert_eq!(
        err.to_string(),
        format!("'{}' isn't valid — expected CSV: {detail}", input.display())
    );
    assert_eq!(fs::read(output).unwrap(), b"old complete output");
    if !PathBuf::from(env::var(MARKER_KEY).expect("marker path")).exists() {
        std::process::exit(42);
    }
}

fn child_fails_reading() {
    let (input, output) = child_paths();
    let err = convert(&input, &output, &child_options(&output), |_| {})
        .expect_err("a malformed record must fail the conversion");
    assert_eq!(err.kind(), "read-failed", "{err}");
    let detail = env::var(EXPECT_DETAIL_KEY).expect("child needs the expected detail");
    assert_eq!(
        err.to_string(),
        format!("Failed while reading '{}': {detail}", input.display())
    );
    if !PathBuf::from(env::var(MARKER_KEY).expect("marker path")).exists() {
        std::process::exit(42);
    }
}

#[test]
fn a_malformed_record_in_a_later_range_of_a_large_file_names_its_file_line() {
    if is_child() {
        child_fails_reading();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bigbad.csv");
    let mut w = std::io::BufWriter::new(fs::File::create(&input).unwrap());
    writeln!(w, "id,name,val").unwrap();
    for i in 0..400_000u64 {
        if i == 299_999 {
            writeln!(w, "999999,only-two-fields").unwrap();
        } else {
            writeln!(w, "{i},name{i},{i}").unwrap();
        }
    }
    drop(w);
    assert!(fs::metadata(&input).unwrap().len() >= 8 * 1024 * 1024);

    run_parallel_failure_child(
        "text_parallel_e2e_failures::a_malformed_record_in_a_later_range_of_a_large_file_names_its_file_line",
        &[
            ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
            (
                EXPECT_DETAIL_KEY,
                "line 300001 has 2 fields where 3 expected; every row must have as many fields as the first row, so add the missing values to line 300001, or delete the line if it is a note such as a footer",
            ),
        ],
        &input,
        &dir.path().join("bigbad.json"),
        None,
    );
}

fn assert_parallel_refusal(test_name: &str, input: &Path, detail: &str) {
    let output = input.with_extension("json");
    fs::write(&output, b"old complete output").unwrap();
    let mut child_env = FORCE_PARALLEL.to_vec();
    child_env.push((EXPECT_DETAIL_KEY, detail));
    run_parallel_failure_child(test_name, &child_env, input, &output, None);
}

#[test]
fn a_stray_quote_in_the_final_parallel_range_names_the_line_it_opens_on() {
    if is_child() {
        child_refuses();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("stray-last.csv");
    let mut w = fs::File::create(&input).unwrap();
    writeln!(w, "id,note").unwrap();
    for i in 0..13_000u64 {
        writeln!(w, "{i},row-{i}").unwrap();
    }
    write!(w, "13000,\"stray").unwrap();
    drop(w);

    assert_parallel_refusal(
        "text_parallel_e2e_failures::a_stray_quote_in_the_final_parallel_range_names_the_line_it_opens_on",
        &input,
        "the quoted field starting on line 13002 is not closed before the end of the file, so add the closing quote where the value ends, or, if the quote is part of the text, double it and put quotes around the whole value",
    );
}

#[test]
fn text_after_a_closing_quote_in_a_middle_parallel_range_names_both_lines() {
    if is_child() {
        child_refuses();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("trailing-text.csv");
    let mut w = fs::File::create(&input).unwrap();
    writeln!(w, "id,note").unwrap();
    for i in 0..13_000u64 {
        if i == 12_000 {
            writeln!(w, "{i},\"first\nsecond\" tail").unwrap();
        } else {
            writeln!(w, "{i},row-{i}").unwrap();
        }
    }
    drop(w);

    assert_parallel_refusal(
        "text_parallel_e2e_failures::text_after_a_closing_quote_in_a_middle_parallel_range_names_both_lines",
        &input,
        "the quoted field starting on line 12002 has text after its closing quote on line 12003",
    );
}

#[test]
fn a_malformed_record_after_blank_lines_in_a_later_range_names_its_file_line() {
    if is_child() {
        child_fails_reading();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("blankbad.csv");
    let mut w = std::io::BufWriter::new(fs::File::create(&input).unwrap());
    writeln!(w, "id,name,val").unwrap();
    for i in 0..400_000u64 {
        if i == 299_999 {
            writeln!(w, "999999,only-two-fields").unwrap();
        } else {
            writeln!(w, "{i},name{i},{i}").unwrap();
        }
        if i % 100 == 0 && i < 299_999 {
            writeln!(w).unwrap();
        }
    }
    drop(w);
    assert!(fs::metadata(&input).unwrap().len() >= 8 * 1024 * 1024);

    run_parallel_failure_child(
        "text_parallel_e2e_failures::a_malformed_record_after_blank_lines_in_a_later_range_names_its_file_line",
        &[
            ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
            (
                EXPECT_DETAIL_KEY,
                "line 303001 has 2 fields where 3 expected; every row must have as many fields as the first row, so add the missing values to line 303001, or delete the line if it is a note such as a footer",
            ),
        ],
        &input,
        &dir.path().join("blankbad.json"),
        None,
    );
}

#[test]
fn a_sep_line_is_counted_once_in_a_parallel_quote_refusal() {
    if is_child() {
        child_refuses();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("stray-sep.csv");
    let mut w = fs::File::create(&input).unwrap();
    writeln!(w, "sep=,\nid,note").unwrap();
    for i in 0..13_000u64 {
        writeln!(w, "{i},row-{i}").unwrap();
    }
    write!(w, "13000,\"stray").unwrap();
    drop(w);

    assert_parallel_refusal(
        "text_parallel_e2e_failures::a_sep_line_is_counted_once_in_a_parallel_quote_refusal",
        &input,
        "the quoted field starting on line 13003 is not closed before the end of the file, so add the closing quote where the value ends, or, if the quote is part of the text, double it and put quotes around the whole value",
    );
}
