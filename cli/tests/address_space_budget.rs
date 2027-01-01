#![cfg(target_os = "linux")]

use crate::common::{iqleb, stderr_of, write_file};
use std::path::Path;
use std::process::{Command, Output};

const BUDGET_MB: &str = "4096";
const ELEMENTS: usize = 4_000_000;
const LIMITED_KILOBYTES: u64 = 400_000;
const ROOMY_KILOBYTES: u64 = 2_097_152;

fn nested_list_json() -> String {
    format!("[{{\"a\":[{}]}}]", vec!["1"; ELEMENTS].join(","))
}

pub(crate) fn iqleb_under(kilobytes: Option<u64>) -> Command {
    let limit = kilobytes.map_or_else(|| "unlimited".to_string(), |kb| kb.to_string());
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(format!("ulimit -v {limit}; exec \"$0\" \"$@\""))
        .arg(iqleb().get_program());
    command
}

fn run_under(kilobytes: Option<u64>, args: &[&Path], verb: &[&str]) -> Output {
    iqleb_under(kilobytes)
        .args(verb)
        .args(args)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB)
        .output()
        .unwrap()
}

fn convert_under(kilobytes: Option<u64>, input: &Path) -> Output {
    let output = input.with_extension("csv");
    run_under(
        kilobytes,
        &[&output, input],
        &["convert", "--overwrite", "-o"],
    )
}

fn inspect_under(kilobytes: Option<u64>, input: &Path) -> Output {
    run_under(kilobytes, &[input], &["inspect"])
}

fn assert_refused_by_address_space(output: &Output) {
    let message = stderr_of(output);
    assert_eq!(output.status.code(), Some(1), "{message}");
    assert!(message.contains("address-space limit"), "{message}");
    assert!(message.contains("ulimit -v"), "{message}");
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");
}

#[test]
fn a_charge_the_address_space_cannot_hold_is_refused_not_aborted() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "nested.json", nested_list_json());
    assert_refused_by_address_space(&convert_under(Some(LIMITED_KILOBYTES), &input));
    assert_refused_by_address_space(&inspect_under(Some(LIMITED_KILOBYTES), &input));
    for kilobytes in [None, Some(ROOMY_KILOBYTES)] {
        let converted = convert_under(kilobytes, &input);
        assert!(converted.status.success(), "{}", stderr_of(&converted));
        let inspected = inspect_under(kilobytes, &input);
        assert!(inspected.status.success(), "{}", stderr_of(&inspected));
    }
}

pub(crate) fn rows_csv() -> String {
    let mut csv = String::from("id,name,score\n");
    for id in 0..2000 {
        csv.push_str(&format!("{id},name {id},{}.5\n", id % 97));
    }
    csv
}

pub(crate) fn json_rows() -> String {
    format!(
        "[{}]",
        (0..2000)
            .map(|id| format!("{{\"id\":{id},\"name\":\"name {id}\"}}"))
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn converted_bytes(kilobytes: Option<u64>, input: &Path, to: &str) -> Vec<u8> {
    let stem = input.extension().unwrap().to_string_lossy();
    let output = input.with_file_name(format!("out-{stem}.{to}"));
    let _ = std::fs::remove_file(&output);
    let converted = run_under(
        kilobytes,
        &[&output, input],
        &["convert", "--overwrite", "-o"],
    );
    assert!(converted.status.success(), "{}", stderr_of(&converted));
    std::fs::read(output).unwrap()
}

#[test]
fn ordinary_files_convert_byte_identically_under_512_mib_and_without_a_limit() {
    let dir = tempfile::tempdir().unwrap();
    let csv = write_file(dir.path(), "rows.csv", rows_csv());
    let json = write_file(dir.path(), "rows.json", json_rows());
    let mut inputs = vec![csv.clone(), json];
    inputs.push(write_file(
        dir.path(),
        "rows.orc",
        &include_bytes!("../../core/tests/fixtures/orc-invalid-text/char.orc")[..],
    ));
    inputs.push(write_file(
        dir.path(),
        "rows.avro",
        &include_bytes!("../../core/fuzz/corpus/avro_read/record.avro")[..],
    ));
    for extension in ["parquet", "xlsx"] {
        let made = converted_bytes(None, &csv, extension);
        inputs.push(write_file(dir.path(), &format!("rows.{extension}"), made));
    }
    for input in inputs {
        let to = if input.extension().unwrap() == "csv" {
            "jsonl"
        } else {
            "csv"
        };
        let unlimited = converted_bytes(None, &input, to);
        let limited = converted_bytes(Some(512 * 1024), &input, to);
        assert_eq!(unlimited, limited, "{}", input.display());
    }
}
