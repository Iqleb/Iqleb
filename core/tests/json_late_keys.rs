#[path = "json_late_keys/late_keys.rs"]
mod late_keys;
#[path = "json_late_keys/support.rs"]
mod support;
#[path = "json_late_keys/writer_and_preview.rs"]
mod writer_and_preview;

use iqleb_core::OutputFormat;
use std::path::PathBuf;
use std::process::Command;
use support::*;

const PARALLEL_CHILD: &str = "IQLEB_JSON_LATE_KEYS_CHILD";

const INPUT_PATH: &str = "IQLEB_JSON_LATE_KEYS_INPUT";

const OUTPUT_PATH: &str = "IQLEB_JSON_LATE_KEYS_OUTPUT";

const FORCE_PARALLEL: &[(&str, &str)] = &[
    ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512"),
    ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096"),
    ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
];

fn nested_row(index: usize) -> String {
    if index == SAMPLE_ROWS {
        format!(r#"{{"a":{index},"meta":{{"known":{index},"b":"{LATE_VALUE}"}}}}"#)
    } else {
        format!(r#"{{"a":{index},"meta":{{"known":{index}}}}}"#)
    }
}

#[test]
fn nested_jsonl_key_first_seen_in_row_10_001_is_not_silently_lost_in_parallel_mode() {
    if std::env::var(PARALLEL_CHILD).as_deref() == Ok("1") {
        let input = PathBuf::from(std::env::var(INPUT_PATH).expect("child input path"));
        let output = PathBuf::from(std::env::var(OUTPUT_PATH).expect("child output path"));
        assert_late_key_survives(
            &input,
            JsonFixtureKind::Lines,
            &["meta", "b"],
            &output_options(OutputFormat::Json),
            &output,
        );
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = write_fixture(
        dir.path(),
        "nested-late-key.jsonl",
        JsonFixtureKind::Lines,
        nested_row,
    );
    let output = dir.path().join("output.json");
    let test_name =
        "json_late_keys::nested_jsonl_key_first_seen_in_row_10_001_is_not_silently_lost_in_parallel_mode";
    let mut command = Command::new(std::env::current_exe().expect("test binary path"));
    command
        .args(["--exact", test_name, "--nocapture"])
        .env(PARALLEL_CHILD, "1")
        .env(INPUT_PATH, &input)
        .env(OUTPUT_PATH, &output);
    for (key, value) in FORCE_PARALLEL {
        command.env(key, value);
    }
    let child = command.output().expect("spawn forced-parallel child");
    assert!(crate::common::passed_one_test(&child), "{child:?}");
}
