use crate::common::{run_in, stderr_of, write_file};
use std::path::Path;

fn first_line(dir: &Path, flag: &str, value: &str) -> (Option<i32>, String) {
    let option = format!("{flag}={value}");
    let mut args = vec![
        "convert",
        "data.csv",
        "-o",
        "out.parquet",
        "--overwrite",
        option.as_str(),
    ];
    if flag == "--margin" {
        args.extend(["--to", "pdf"]);
    }
    let output = run_in(dir, &args);
    let stderr = stderr_of(&output);
    (
        output.status.code(),
        stderr.lines().next().unwrap_or_default().to_string(),
    )
}

fn assert_sentence(flag: &str, placeholder: &str, sentence: &str, values: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    for value in values {
        let expected = format!(
            "error: invalid value '{value}' for '{flag} <{placeholder}>': {sentence} (got '{value}')."
        );
        let (code, line) = first_line(dir.path(), flag, value);
        assert_eq!((code, line), (Some(2), expected), "{flag}={value}");
    }
}

#[test]
fn quality_refusals_name_the_range_and_value() {
    assert_sentence(
        "--quality",
        "QUALITY",
        "--quality must be a whole number from 1 to 100",
        &[
            "abc", "x1", "1x", " ", "1.5", "50.0", ".5", "1e2", "", "1,000", "1_0", "-", "--5",
            "+-5", "-x",
        ],
    );
}

#[test]
fn row_group_size_refusals_name_the_range_and_value() {
    assert_sentence(
        "--row-group-size",
        "ROW_GROUP_SIZE",
        "--row-group-size must be a whole number from 1,024 to 10,000,000",
        &[
            "abc", "10k", "1.5", "2048.5", "1e4", "", "10,000", "1_024", "-", "-x",
        ],
    );
}

#[test]
fn jobs_refusals_name_the_minimum_and_value() {
    assert_sentence(
        "--jobs",
        "JOBS",
        "--jobs must be a whole number of at least 1",
        &[
            "abc",
            "4x",
            "1.5",
            "2.0",
            "",
            "1,000",
            "-",
            "-5x",
            "--5",
            "99999999999999999999",
            "340282366920938463463374607431768211456",
            "0",
            "-5",
            "000",
        ],
    );
}

#[test]
fn margin_refusals_name_the_range_and_value() {
    assert_sentence(
        "--margin",
        "MM",
        "--margin must be a whole number of millimetres from 0 to 50",
        &["abc", "5mm", "5.5", "0.0", "", "1,0", "-", "-x", "--5"],
    );
}

#[test]
fn margin_out_of_range_uses_the_sentence_form_of_the_other_options() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    for (value, got) in [
        ("51", "51"),
        ("100000", "100000"),
        ("-5", "-5"),
        ("0051", "51"),
        ("18446744073709551616", "18446744073709551616"),
    ] {
        let expected = format!(
            "error: invalid value '{value}' for '--margin <MM>': --margin must be between 0 and 50 (got {got})."
        );
        let (code, line) = first_line(dir.path(), "--margin", value);
        assert_eq!((code, line), (Some(2), expected), "--margin={value}");
    }
}

#[test]
fn flac_level_refusals_name_the_range_and_value() {
    assert_sentence(
        "--flac-level",
        "LEVEL",
        "--flac-level must be a whole number from 0 to 8",
        &["9", "-1", "abc", "1.5", "", "99999999999999999999"],
    );
}

#[test]
fn sample_rate_refusals_name_the_range_and_value() {
    assert_sentence(
        "--sample-rate",
        "HZ",
        "--sample-rate must be a whole number of Hz from 1,000 to 768,000",
        &["999", "768001", "abc", "44.1", "", "99999999999999999999"],
    );
}

#[test]
fn channels_refusals_name_the_range_and_value() {
    assert_sentence(
        "--channels",
        "N",
        "--channels must be a whole number from 1 to 32",
        &["0", "33", "abc", "1.5", "", "99999999999999999999"],
    );
}

#[test]
fn archive_level_refusals_name_the_range_and_value() {
    assert_sentence(
        "--archive-level",
        "LEVEL",
        "--archive-level must be a whole number from 0 to 19",
        &["20", "-1", "abc", "1.5", "", "99999999999999999999"],
    );
}

#[test]
fn a_separate_negative_value_is_refused_as_a_value() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    for (flag, sentence) in [
        (
            "--flac-level <LEVEL>",
            Some("--flac-level must be a whole number from 0 to 8"),
        ),
        (
            "--sample-rate <HZ>",
            Some("--sample-rate must be a whole number of Hz from 1,000 to 768,000"),
        ),
        (
            "--channels <N>",
            Some("--channels must be a whole number from 1 to 32"),
        ),
        (
            "--archive-level <LEVEL>",
            Some("--archive-level must be a whole number from 0 to 19"),
        ),
        ("--dpi <DPI>", None),
        ("--bitrate <KBPS>", None),
        ("--video-stream <N>", None),
        ("--audio-stream <N>", None),
        ("--frame-rate <FPS>", None),
    ] {
        let name = flag.split(' ').next().unwrap();
        let output = run_in(dir.path(), &["convert", "data.csv", name, "-5"]);
        let stderr = stderr_of(&output);
        let line = stderr.lines().next().unwrap_or_default();
        let start = format!("error: invalid value '-5' for '{flag}': ");
        assert_eq!(output.status.code(), Some(2), "{flag}");
        assert!(line.starts_with(&start), "{flag}: {line}");
        assert!(!stderr.contains("unexpected argument"), "{flag}: {stderr}");
        if let Some(sentence) = sentence {
            assert_eq!(line, format!("{start}{sentence} (got '-5')."));
        }
    }
}

#[test]
fn boundary_and_signed_values_are_still_accepted() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "data.csv", "a,b\n1,2\n");
    for (flag, value) in [
        ("--quality", "1"),
        ("--quality", "100"),
        ("--quality", "+50"),
        ("--row-group-size", "1024"),
        ("--row-group-size", "10000000"),
        ("--row-group-size", "+2048"),
        ("--jobs", "1"),
        ("--jobs", "+4"),
        ("--jobs", "300"),
        ("--margin", "0"),
        ("--margin", "50"),
        ("--margin", "007"),
        ("--flac-level", "0"),
        ("--flac-level", "8"),
        ("--sample-rate", "1000"),
        ("--sample-rate", "768000"),
        ("--channels", "1"),
        ("--channels", "32"),
        ("--archive-level", "0"),
        ("--archive-level", "19"),
    ] {
        let (code, line) = first_line(dir.path(), flag, value);
        assert_ne!(code, Some(2), "{flag}={value}: {line}");
        assert!(!line.contains("internal error"), "{flag}={value}: {line}");
    }
}
