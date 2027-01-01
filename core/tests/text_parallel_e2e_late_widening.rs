use crate::common::options::options_for;
use std::env;
use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

use iqleb_core::{convert, convert_to_writer, OutputFormat};

use crate::text_parallel_e2e::support::*;

#[test]
fn late_type_conflict_recovers_through_the_parallel_path() {
    if is_child() {
        let (input, output) = child_paths();
        let report = convert(&input, &output, &child_options(&output), |_| {})
            .expect("recovery should still succeed");
        assert_eq!(report.rows, 10_050);
        assert_eq!(report.notes.len(), 1, "exactly one recovery note expected");
        assert!(
            report.notes[0].contains("'code'"),
            "note should name the offending column: {}",
            report.notes[0]
        );
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("recovers.csv");
    {
        let mut w = fs::File::create(&input).unwrap();
        writeln!(w, "id,code").unwrap();
        for i in 0..10_050u64 {
            if i == 10_020 {
                writeln!(w, "{i},NA").unwrap();
            } else {
                writeln!(w, "{i},{}", i * 3).unwrap();
            }
        }
    }

    run_parallel_child(
        "text_parallel_e2e_late_widening::late_type_conflict_recovers_through_the_parallel_path",
        FORCE_PARALLEL,
        &input,
        &dir.path().join("out.json"),
        None,
    );
}

#[test]
fn a_late_timestamp_in_a_large_file_widens_and_names_its_line() {
    const ROWS: u64 = 330_000;
    if is_child() {
        let (input, output) = child_paths();
        let marker = PathBuf::from(env::var(MARKER_KEY).expect("marker path"));
        let read_in_parallel = || {
            if fs::remove_file(&marker).is_err() {
                std::process::exit(42);
            }
        };

        let report = convert(&input, &output, &child_options(&output), |_| {})
            .expect("a late timestamp widens its column");
        read_in_parallel();
        assert_eq!(report.rows, ROWS);
        assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
        assert!(report.notes[0].contains("'when'"), "{}", report.notes[0]);

        let info = iqleb_core::inspect(&input, None).expect("inspect widens it too");
        read_in_parallel();
        assert_eq!(info.columns[1].ui_type.to_string(), "string");
        assert_eq!(info.notes, report.notes);

        let options = options_for(OutputFormat::Jsonl);
        let err = convert_to_writer(&input, &options, std::io::sink(), |_| {})
            .expect_err("a stream can't widen a column it has started writing");
        read_in_parallel();
        assert_eq!(err.kind(), "value-out-of-range", "{err}");
        assert!(err.to_string().contains(" at line 10022"), "{err}");
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("late-ts.csv");
    let mut w = std::io::BufWriter::new(fs::File::create(&input).unwrap());
    writeln!(w, "id,when").unwrap();
    for i in 0..ROWS {
        if i == 10_020 {
            writeln!(w, "{i},not-a-date").unwrap();
        } else {
            writeln!(w, "{i},2024-01-01T00:00:{:02}", i % 60).unwrap();
        }
    }
    drop(w);
    assert!(fs::metadata(&input).unwrap().len() >= 8 * 1024 * 1024);

    run_parallel_failure_child(
        "text_parallel_e2e_late_widening::a_late_timestamp_in_a_large_file_widens_and_names_its_line",
        &[("IQLEB_TEXT_PARALLEL_JOBS", "4")],
        &input,
        &dir.path().join("late-ts.json"),
        None,
    );
}

fn assert_late_value_widens(
    test: &str,
    column: &str,
    late: &str,
    ordinary: impl Fn(i32) -> String,
    notes: &[(&str, &str)],
) {
    if is_child() {
        child_convert();
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("late.csv");
    let mut text = format!("id,{column}\n");
    for i in 0..10_050 {
        let value = if i == 10_020 {
            late.to_string()
        } else {
            ordinary(i)
        };
        text.push_str(&format!("{i},{value}\n"));
    }
    fs::write(&input, text).unwrap();

    let parallel = &[
        ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "1"),
        ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096"),
        ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
    ];
    let Some(parallel_out) = assert_parallel_parity(test, parallel, notes, &input, "jsonl", 10_050)
    else {
        return;
    };
    let text = fs::read_to_string(&parallel_out).unwrap();
    assert!(text.contains(&format!("{{\"id\":10020,\"{column}\":\"{late}\"}}")));
}

#[test]
fn csv_parallel_widens_a_date_column_with_a_late_time_of_day() {
    assert_late_value_widens(
        "text_parallel_e2e_late_widening::csv_parallel_widens_a_date_column_with_a_late_time_of_day",
        "day",
        "2024-03-05T17:45:30",
        |i| format!("2024-01-{:02}", i % 28 + 1),
        &[],
    );
}

#[test]
fn csv_parallel_widens_an_integer_column_with_a_late_zero_padded_code() {
    assert_late_value_widens(
        "text_parallel_e2e_late_widening::csv_parallel_widens_an_integer_column_with_a_late_zero_padded_code",
        "zip",
        "02134",
        |i| (10_000 + i % 80_000).to_string(),
        &[(EXPECT_NOTE_KEY, "'zip'")],
    );
}

#[test]
fn csv_parallel_widens_a_float_column_with_a_late_zero_padded_decimal_code() {
    assert_late_value_widens(
        "text_parallel_e2e_late_widening::csv_parallel_widens_a_float_column_with_a_late_zero_padded_decimal_code",
        "rate",
        "0101.21",
        |i| format!("{}.25", 10_000 + i % 80_000),
        &[(EXPECT_NOTE_KEY, "'rate'")],
    );
}
