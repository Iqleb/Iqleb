use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common::write_file as write;
use iqleb_core::{
    convert, delimiter_in_use, inspect_with, ConvertOptions, CsvOptions, FixedWidths, InputFormat,
    OutputFormat,
};

const CHILD: &str = "IQLEB_DETECTED_DELIMITER_CHILD";
const INPUT_KEY: &str = "IQLEB_DETECTED_DELIMITER_INPUT";
const OUTPUT_KEY: &str = "IQLEB_DETECTED_DELIMITER_OUTPUT";
const MARKER_KEY: &str = "IQLEB_TEXT_PARALLEL_TEST_MARKER";

fn jsonl(input: &Path, csv: CsvOptions) -> String {
    let output = input.with_extension(format!("{}.jsonl", csv.delimiter.map_or(0, u32::from)));
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv,
        ..Default::default()
    };
    convert(input, &output, &options, |_| {}).expect("conversion succeeds");
    fs::read_to_string(&output).unwrap()
}

fn detecting() -> CsvOptions {
    CsvOptions {
        detect_delimiter: true,
        ..Default::default()
    }
}

fn with_delimiter(delimiter: u8) -> CsvOptions {
    CsvOptions {
        delimiter: Some(delimiter),
        ..detecting()
    }
}

fn in_use(path: &Path) -> Option<u8> {
    in_use_with(path, &detecting())
}

fn in_use_with(path: &Path, csv: &CsvOptions) -> Option<u8> {
    let format = InputFormat::from_path(path).unwrap();
    delimiter_in_use(path, format, csv).unwrap()
}

#[test]
fn a_semicolon_csv_converts_like_the_same_file_with_the_semicolon_declared() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(
        dir.path(),
        "export.csv",
        "name;amount;city\nAnna;1,5;Berlin\nBo;2,25;Paris\n",
    );
    let detected = jsonl(&input, detecting());
    assert_eq!(detected, jsonl(&input, with_delimiter(b';')));
    assert!(detected.starts_with("{\"name\":\"Anna\",\"amount\":\"1,5\",\"city\":\"Berlin\"}"));
    assert_eq!(in_use(&input), Some(b';'));
}

#[test]
fn a_comma_csv_whose_text_cells_hold_semicolons_stays_comma() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "notes.csv", "name,note\nAnna,a;b;c\nBo,c;d;e\n");
    let read = jsonl(&input, detecting());
    assert_eq!(read, jsonl(&input, with_delimiter(b',')));
    assert!(read.starts_with("{\"name\":\"Anna\",\"note\":\"a;b;c\"}"));
    assert_eq!(in_use(&input), Some(b','));
}

#[test]
fn a_quoted_semicolon_does_not_count_toward_detection() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "quoted.csv", "a,b\n\"1;2\",3\n\"4;5\",6\n");
    assert_eq!(in_use(&input), Some(b','));
    let semicolons = write(dir.path(), "semis.csv", "a;b\n\"x;y\";2\n");
    assert_eq!(in_use(&semicolons), Some(b';'));
    assert_eq!(jsonl(&semicolons, detecting()), "{\"a\":\"x;y\",\"b\":2}\n");
}

#[test]
fn an_explicit_delimiter_turns_detection_off() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "export.csv", "a;b\n1;2\n");
    assert_eq!(jsonl(&input, with_delimiter(b',')), "{\"a;b\":\"1;2\"}\n");
    assert_eq!(in_use_with(&input, &with_delimiter(b',')), Some(b','));
}

#[test]
fn a_sep_line_turns_detection_off() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "export.csv", "sep=,\na;b\n1;2\n");
    assert_eq!(jsonl(&input, detecting()), "{\"a;b\":\"1;2\"}\n");
    assert_eq!(in_use(&input), Some(b','));
}

#[test]
fn without_detection_the_extension_sets_the_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "standard-input.csv", "a;b\n1;2\n");
    let named = CsvOptions::default();
    assert_eq!(jsonl(&input, named.clone()), "{\"a;b\":\"1;2\"}\n");
    assert_eq!(in_use_with(&input, &named), Some(b','));
}

#[test]
fn tsv_and_psv_switch_to_the_delimiter_their_content_uses() {
    let dir = tempfile::tempdir().unwrap();
    let tsv = write(dir.path(), "comma.tsv", "a,b\n1,2\n");
    assert_eq!(in_use(&tsv), Some(b','));
    assert_eq!(jsonl(&tsv, detecting()), "{\"a\":1,\"b\":2}\n");
    let psv = write(dir.path(), "semi.psv", "a;b\n1;2\n");
    assert_eq!(in_use(&psv), Some(b';'));
    assert_eq!(jsonl(&psv, detecting()), "{\"a\":1,\"b\":2}\n");
    let pipe_csv = write(dir.path(), "pipe.csv", "a|b\n1|2\n");
    assert_eq!(in_use(&pipe_csv), Some(b'|'));
}

#[test]
fn files_matching_their_extension_keep_its_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        in_use(&write(dir.path(), "a.csv", "a,b\n1,2\n")),
        Some(b',')
    );
    assert_eq!(
        in_use(&write(dir.path(), "a.tsv", "a\tb\n1\t2\n")),
        Some(b'\t')
    );
    assert_eq!(
        in_use(&write(dir.path(), "a.psv", "a|b\n1|2\n")),
        Some(b'|')
    );
    assert_eq!(in_use(&write(dir.path(), "one.csv", "a\n1\n")), Some(b','));
    assert_eq!(in_use(&write(dir.path(), "empty.csv", "")), Some(b','));
}

#[test]
fn a_comma_missing_from_one_sampled_record_lets_a_recurring_semicolon_win() {
    let dir = tempfile::tempdir().unwrap();
    let mut ten = String::from("a;b,c\n");
    for i in 0..8 {
        ten.push_str(&format!("{i};x,y\n"));
    }
    ten.push_str("9;z\n");
    assert_eq!(in_use(&write(dir.path(), "ten.csv", &ten)), Some(b';'));
    let mut eleven = String::from("a;b,c\n");
    for i in 0..9 {
        eleven.push_str(&format!("{i};x,y\n"));
    }
    eleven.push_str("10;z\n");
    assert_eq!(
        in_use(&write(dir.path(), "eleven.csv", &eleven)),
        Some(b',')
    );
}

#[test]
fn txt_reports_its_sniffed_delimiter_and_other_inputs_report_none() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        in_use(&write(dir.path(), "a.txt", "a;b\n1;2\n")),
        Some(b';')
    );
    assert_eq!(in_use(&write(dir.path(), "a.json", "[{\"a\":1}]")), None);
    let fixed = write(dir.path(), "fixed.txt", "ab12\ncd34\n");
    let layout = CsvOptions {
        fixed_widths: Some(std::sync::Arc::new(FixedWidths::parse("2,2").unwrap())),
        ..Default::default()
    };
    assert_eq!(in_use_with(&fixed, &layout), None);
}

#[test]
fn inspect_reads_the_detected_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "export.csv", "a;b;c\n1;2;3\n");
    let info = inspect_with(&input, None, &detecting()).unwrap();
    let names: Vec<&str> = info.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert_eq!(info.suggested_delimiter.as_deref(), Some(";"));
}

#[test]
fn a_damaged_semicolon_csv_keeps_its_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bad.csv");
    fs::write(&input, b"a;b\n1;caf\xE9\n").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: detecting(),
        ..Default::default()
    };
    let error = convert(&input, &dir.path().join("bad.jsonl"), &options, |_| {})
        .expect_err("invalid UTF-8 is refused");
    assert!(error.to_string().contains("line 2"), "{error}");
}

fn child_convert() {
    let input = PathBuf::from(std::env::var(INPUT_KEY).unwrap());
    let output = PathBuf::from(std::env::var(OUTPUT_KEY).unwrap());
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: detecting(),
        ..Default::default()
    };
    convert(&input, &output, &options, |_| {}).expect("child conversion succeeds");
}

fn run_child(test: &str, input: &Path, output: &Path, env: &[(&str, &str)]) {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test, "--include-ignored", "--nocapture"])
        .env(CHILD, "1")
        .env(INPUT_KEY, input)
        .env(OUTPUT_KEY, output)
        .env("IQLEB_CPU_BUDGET", "4")
        .env("IQLEB_MEMORY_BUDGET_MB", "2048");
    for (key, value) in env {
        command.env(key, value);
    }
    let result = command.output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&result.stdout).contains("1 passed"),
        "child ran no test: {}",
        String::from_utf8_lossy(&result.stdout)
    );
}

#[test]
fn the_parallel_reader_uses_the_detected_delimiter() {
    if std::env::var(CHILD).as_deref() == Ok("1") {
        child_convert();
        return;
    }
    let test = concat!(
        module_path!(),
        "::the_parallel_reader_uses_the_detected_delimiter"
    )
    .split_once("::")
    .unwrap()
    .1;
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("id;note;value\n");
    for i in 0..4_000 {
        text.push_str(&format!("{i};\"n,{i}\";{i}.5\n"));
    }
    let input = write(dir.path(), "big.csv", &text);
    let sequential = dir.path().join("sequential.jsonl");
    run_child(
        test,
        &input,
        &sequential,
        &[("IQLEB_TEXT_PARALLEL_MIN_BYTES", "999999999999")],
    );
    let parallel = dir.path().join("parallel.jsonl");
    let marker = dir.path().join("parallel.marker");
    run_child(
        test,
        &input,
        &parallel,
        &[
            ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512"),
            ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096"),
            ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
            (MARKER_KEY, marker.to_str().unwrap()),
        ],
    );
    let sequential = fs::read_to_string(&sequential).unwrap();
    assert!(sequential.starts_with("{\"id\":0,\"note\":\"n,0\",\"value\":0.5}\n"));
    assert_eq!(sequential, fs::read_to_string(&parallel).unwrap());
    if std::thread::available_parallelism().is_ok_and(|cpus| cpus.get() >= 4) {
        assert!(marker.exists(), "the parallel reader did not run");
    }
}

#[test]
fn the_extension_delimiter_wins_over_a_more_frequent_candidate_in_every_record() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "dense.csv", "a,b;c;d\n1,2;3;4\n");
    assert_eq!(in_use(&input), Some(b','));
    assert_eq!(
        jsonl(&input, detecting()),
        "{\"a\":1,\"b;c;d\":\"2;3;4\"}\n"
    );
}
