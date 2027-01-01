use crate::common::dirs::names as entries;
use crate::common::options::options_for as options;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use iqleb_core::{convert, convert_to_writer, IqlebError, OutputFormat};
use serde_json::Value;

const OLD_DESTINATION: &[u8] = b"previous conversion output";
const PARALLEL_CHILD: &str = "IQLEB_JSON_DUPLICATE_KEYS_CHILD";
const INPUT_PATH: &str = "IQLEB_JSON_DUPLICATE_KEYS_INPUT";
const OUTPUT_PATH: &str = "IQLEB_JSON_DUPLICATE_KEYS_OUTPUT";
const FORCE_PARALLEL: &[(&str, &str)] = &[
    ("IQLEB_TEXT_PARALLEL_MIN_BYTES", "512"),
    ("IQLEB_TEXT_PARALLEL_CHUNK_BYTES", "4096"),
    ("IQLEB_TEXT_PARALLEL_JOBS", "4"),
];

fn refused(input_name: &str, content: &str, to: OutputFormat) -> IqlebError {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(input_name);
    std::fs::write(&input, content).expect("write duplicate-key fixture");
    let output_name = format!("out.{}", to.extension());
    let output = dir.path().join(&output_name);
    std::fs::write(&output, OLD_DESTINATION).expect("seed existing destination");

    let error = match convert(&input, &output, &options(to), |_| {}) {
        Err(error) => error,
        Ok(report) => panic!(
            "expected a duplicate key to be refused, but conversion succeeded with {} rows",
            report.rows
        ),
    };
    assert!(
        matches!(error, IqlebError::InvalidData { .. }),
        "expected InvalidData, got: {error:?}"
    );
    assert_eq!(
        std::fs::read(&output).expect("read existing destination"),
        OLD_DESTINATION,
        "refusal must preserve the existing destination"
    );
    assert_eq!(
        entries(dir.path()),
        vec![input_name.to_string(), output_name],
        "refusal must clean up its staging file"
    );
    error
}

#[test]
fn jsonl_top_level_duplicate_is_rejected_and_destination_is_untouched() {
    let error = refused("dup.jsonl", "{\"a\":1,\"a\":2}\n", OutputFormat::Json);
    assert!(error.to_string().contains("duplicate key 'a'"), "{error}");
}

#[test]
fn json_wrapped_array_nested_object_duplicate_is_rejected_with_a_dotted_path() {
    let error = refused(
        "dup.json",
        r#"{"data":[{"payload":{"x":1,"x":2}}]}"#,
        OutputFormat::Jsonl,
    );
    let message = error.to_string();
    assert!(
        message.contains("payload.x"),
        "missing dotted path in message: {message}"
    );
}

#[test]
fn jsonl_nested_object_duplicate_is_rejected_with_a_dotted_path() {
    let error = refused(
        "dup.jsonl",
        "{\"payload\":{\"x\":1,\"x\":2}}\n",
        OutputFormat::Json,
    );
    let message = error.to_string();
    assert!(
        message.contains("payload.x"),
        "missing dotted path in message: {message}"
    );
}

#[test]
fn duplicate_inside_array_of_objects_path_omits_the_index() {
    let error = refused(
        "dup.json",
        r#"[{"items":[{"a":1},{"x":1,"x":2}]}]"#,
        OutputFormat::Jsonl,
    );
    let message = error.to_string();
    assert!(
        message.contains("items.x"),
        "missing dotted path in message: {message}"
    );
    assert!(
        !message.contains("items[1]"),
        "path must not encode the array index: {message}"
    );
}

#[test]
fn duplicate_keys_with_identical_values_are_still_rejected() {
    let error = refused("dup.jsonl", "{\"a\":1,\"a\":1}\n", OutputFormat::Json);
    assert!(
        error.to_string().contains("duplicate key 'a'"),
        "identical-value duplicate must still be refused: {error}"
    );
}

#[test]
fn duplicate_key_after_escape_decoding_is_rejected() {
    let error = refused("dup.jsonl", "{\"a\":1,\"\\u0061\":2}\n", OutputFormat::Json);
    assert!(
        error.to_string().contains("duplicate key 'a'"),
        "escape-decoded duplicate must still be refused: {error}"
    );
}

#[test]
fn a_duplicate_in_a_later_record_is_still_caught() {
    let content = "{\"a\":1,\"b\":2}\n{\"a\":3,\"b\":4}\n{\"a\":5,\"a\":6}\n";
    let error = refused("dup.jsonl", content, OutputFormat::Json);
    let message = error.to_string();
    assert!(message.contains("duplicate key 'a'"), "{message}");
    assert!(
        message.contains("line 3"),
        "must name the record's own line: {message}"
    );
}

#[test]
fn a_duplicate_is_still_caught_under_forced_parallel_chunk_planning() {
    if std::env::var(PARALLEL_CHILD).as_deref() == Ok("1") {
        let input = PathBuf::from(std::env::var(INPUT_PATH).expect("child input path"));
        let output = PathBuf::from(std::env::var(OUTPUT_PATH).expect("child output path"));
        std::fs::write(&output, OLD_DESTINATION).expect("seed destination in child");
        let error = convert(&input, &output, &options(OutputFormat::Json), |_| {})
            .expect_err("forced-parallel planning must not hide the duplicate");
        assert!(error.to_string().contains("duplicate key 'a'"), "{error}");
        assert_eq!(
            std::fs::read(&output).expect("read destination in child"),
            OLD_DESTINATION,
            "refusal must preserve the destination under forced parallel planning"
        );
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let mut content = String::new();
    for index in 0..200 {
        content.push_str(&format!(
            "{{\"a\":{index},\"filler\":\"padding-to-cross-the-parallel-threshold\"}}\n"
        ));
    }
    content.push_str("{\"a\":1,\"a\":2}\n");
    let input = dir.path().join("dup-parallel.jsonl");
    std::fs::write(&input, &content).expect("write forced-parallel fixture");
    let output = dir.path().join("out.json");

    let test_name =
        "json_duplicate_keys::a_duplicate_is_still_caught_under_forced_parallel_chunk_planning";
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

#[test]
fn a_duplicate_in_compressed_jsonl_input_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dup.jsonl.gz");
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder
        .write_all(b"{\"a\":1,\"a\":2}\n")
        .expect("gzip the fixture");
    std::fs::write(&input, encoder.finish().expect("finish gzip")).expect("write gzip fixture");

    let output = dir.path().join("out.json");
    std::fs::write(&output, OLD_DESTINATION).expect("seed existing destination");
    let error = convert(&input, &output, &options(OutputFormat::Json), |_| {})
        .expect_err("a compressed duplicate must still be refused");
    assert!(error.to_string().contains("duplicate key 'a'"), "{error}");
    assert_eq!(
        std::fs::read(&output).expect("read existing destination"),
        OLD_DESTINATION,
        "refusal must preserve the destination for compressed input"
    );
}

#[test]
fn inspection_and_conversion_agree_a_duplicate_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dup.jsonl");
    std::fs::write(&input, "{\"a\":1,\"a\":2}\n").expect("write duplicate-key fixture");

    let inspect_error =
        iqleb_core::inspect(&input, None).expect_err("inspection must not hide the duplicate");
    assert!(
        inspect_error.to_string().contains("duplicate key 'a'"),
        "{inspect_error}"
    );

    let output = dir.path().join("out.json");
    let convert_error = convert(&input, &output, &options(OutputFormat::Json), |_| {})
        .expect_err("conversion must refuse the same duplicate");
    assert!(
        convert_error.to_string().contains("duplicate key 'a'"),
        "{convert_error}"
    );
}

#[test]
fn unique_keys_still_convert_with_exact_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("unique.jsonl");
    std::fs::write(
        &input,
        "{\"a\":1,\"payload\":{\"x\":1,\"y\":2},\"items\":[{\"z\":1},{\"z\":2}]}\n",
    )
    .expect("write unique-key fixture");
    let output = dir.path().join("out.json");
    let report = convert(&input, &output, &options(OutputFormat::Json), |_| {})
        .expect("unique keys must still convert");
    assert_eq!(report.rows, 1);

    let text = std::fs::read_to_string(&output).expect("read output");
    let rows: Vec<Value> = serde_json::from_str(&text).expect("output is valid JSON");
    assert_eq!(
        rows,
        vec![serde_json::json!({
            "a": 1,
            "payload": {"x": 1, "y": 2},
            "items": [{"z": 1}, {"z": 2}]
        })]
    );
}

#[test]
fn the_writer_api_rejects_a_duplicate_without_emitting_anything() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dup.jsonl");
    std::fs::write(&input, "{\"a\":1,\"a\":2}\n").expect("write duplicate-key fixture");

    let mut written: Vec<u8> = Vec::new();
    let error = convert_to_writer(&input, &options(OutputFormat::Json), &mut written, |_| {})
        .expect_err("discovery must refuse the duplicate before anything is emitted");
    assert!(error.to_string().contains("duplicate key 'a'"), "{error}");
    assert!(
        written.is_empty(),
        "no bytes should be emitted before a duplicate is refused, got {} bytes",
        written.len()
    );
}

#[test]
fn json_array_duplicate_position_names_its_own_line() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dup.json");
    std::fs::write(&input, "[\n{\"id\": 1},\n{\"id\": 2, \"id\": 3}\n]").expect("write fixture");
    let output = dir.path().join("out.jsonl");
    let error = convert(&input, &output, &options(OutputFormat::Jsonl), |_| {})
        .expect_err("duplicate key must be refused");
    let message = error.to_string();
    assert!(message.contains("at line 3,"), "{message}");
    assert!(!message.contains(" column "), "{message}");
    assert_eq!(message.matches(" at line ").count(), 1, "{message}");
}

#[test]
fn jsonl_duplicate_position_names_its_own_line() {
    let content = "{\"a\":1}\n{\"a\":2}\n{\"id\":2,\"id\":3}\n";
    let message = refused("dup.jsonl", content, OutputFormat::Json).to_string();
    assert!(message.contains("at line 3,"), "{message}");
    assert!(!message.contains(" column "), "{message}");
    assert_eq!(message.matches(" at line ").count(), 1, "{message}");
}

const WRAPPER_MEMBERS: u64 = 1_000_000;
#[cfg(target_os = "linux")]
const WRAPPER_MEMORY_GROWTH_LIMIT_KIB: u64 = 64 * 1024;
#[cfg(target_os = "linux")]
const MEMORY_CHILD: &str = "IQLEB_JSON_WRAPPER_MEMORY_CHILD";

fn write_wrapper(path: &Path, members: u64, repeated: Option<&str>) {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path).expect("create wrapper"));
    write!(out, r#"{{"meta":{{"k":1}},"data":[{{"a":1}},{{"a":2}}]"#).unwrap();
    for index in 0..members {
        write!(out, r#","s{index}":{index}"#).unwrap();
    }
    if let Some(key) = repeated {
        write!(out, r#","{key}":0"#).unwrap();
    }
    write!(out, "}}").unwrap();
    out.flush().expect("flush wrapper");
}

#[cfg(target_os = "linux")]
fn peak_resident_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .expect("read /proc/self/status")
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|kib| kib.parse().ok())
        .expect("VmHWM in /proc/self/status")
}

#[cfg(target_os = "linux")]
#[test]
fn a_million_wrapper_members_convert_in_flat_memory() {
    if std::env::var(MEMORY_CHILD).as_deref() == Ok("1") {
        let input = PathBuf::from(std::env::var(INPUT_PATH).expect("child input path"));
        let output = PathBuf::from(std::env::var(OUTPUT_PATH).expect("child output path"));
        let before = peak_resident_kib();
        let report = convert(&input, &output, &options(OutputFormat::Csv), |_| {})
            .expect("a wide wrapper converts");
        assert_eq!(report.rows, 2);
        let growth = peak_resident_kib() - before;
        assert!(
            growth < WRAPPER_MEMORY_GROWTH_LIMIT_KIB,
            "converting {WRAPPER_MEMBERS} wrapper members grew peak memory by {growth} KiB"
        );
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide.json");
    write_wrapper(&input, WRAPPER_MEMBERS, None);
    let output = dir.path().join("wide.csv");
    let child = Command::new(std::env::current_exe().expect("test binary path"))
        .args([
            "--exact",
            "json_duplicate_keys::a_million_wrapper_members_convert_in_flat_memory",
            "--nocapture",
        ])
        .env(MEMORY_CHILD, "1")
        .env(INPUT_PATH, &input)
        .env(OUTPUT_PATH, &output)
        .output()
        .expect("spawn memory child");
    assert!(crate::common::passed_one_test(&child), "{child:?}");
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "a\n1\n2\n");
}

#[test]
fn a_member_repeated_after_a_million_others_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide-dup.json");
    write_wrapper(&input, WRAPPER_MEMBERS, Some("s0"));
    let output = dir.path().join("wide-dup.csv");
    let error = convert(&input, &output, &options(OutputFormat::Csv), |_| {})
        .expect_err("the repeated member must be refused");
    assert!(
        error
            .to_string()
            .contains("duplicate key 's0' in wrapper object"),
        "{error}"
    );
    assert!(!output.exists(), "a refusal must not leave an output");
}
