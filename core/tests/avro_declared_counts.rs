use super::avro_support::{append_avro_long, write_raw_ocf};
use crate::common::cut_file::tag;
use crate::common::options::options_for;
use iqleb_core::OutputFormat;
use std::path::Path;
use std::process::Command;

const CHILD_ENV: &str = "IQLEB_DECLARED_COUNTS_CHILD";
const ATTEMPT_ENV: &str = "IQLEB_DECLARED_COUNTS_ATTEMPT";
const ATTEMPT_TEST: &str = "avro_declared_counts::attempt_child";

pub(super) fn in_child_with_budget(budget_mb: u64) -> bool {
    if std::env::var(CHILD_ENV).is_ok() {
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "child with a {budget_mb} MiB budget failed ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

pub(super) fn row_schema(fields: &str) -> String {
    format!(r#"{{"type":"record","name":"Row","fields":[{fields}]}}"#)
}

pub(super) fn nested_schema(inner: &str) -> String {
    row_schema(&format!(
        r#"{{"name":"v","type":{{"type":"array","items":{{"type":"array","items":{inner}}}}}}}"#
    ))
}

pub(super) fn nested_payload(outer: u64, inner: u64, entry_bytes: &[u8]) -> Vec<u8> {
    let mut row = Vec::new();
    append_avro_long(&mut row, outer);
    for _ in 0..outer {
        append_avro_long(&mut row, inner);
        for _ in 0..inner {
            row.extend(entry_bytes);
        }
        append_avro_long(&mut row, 0);
    }
    append_avro_long(&mut row, 0);
    row
}

pub(super) fn convert_jsonl(path: &Path) -> Result<String, iqleb_core::IqlebError> {
    let output = path.with_extension("jsonl");
    iqleb_core::convert(path, &output, &options_for(OutputFormat::Jsonl), |_| {})?;
    Ok(std::fs::read_to_string(output).unwrap())
}

fn assert_refused(path: &Path, label: &str) {
    let error = convert_jsonl(path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{label}: {error}");
    assert!(
        error.to_string().contains("IQLEB_MEMORY_BUDGET_MB"),
        "{label}: {error}"
    );
}

#[test]
fn declared_counts_of_items_without_bytes_are_refused_under_the_budget() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (name, items) in [
        ("null", r#""null""#),
        ("fixed", r#"{"type":"fixed","name":"Empty","size":0}"#),
        (
            "empty-record",
            r#"{"type":"record","name":"Unit","fields":[]}"#,
        ),
        (
            "unit-record",
            r#"{"type":"record","name":"Unit","fields":[{"name":"a","type":"null"}]}"#,
        ),
    ] {
        let path = dir.path().join(format!("{name}.avro"));
        write_raw_ocf(
            &path,
            &nested_schema(items),
            1,
            &nested_payload(1500, 2000, &[]),
        );
        assert_refused(&path, name);
    }
}

#[test]
fn declared_counts_of_map_values_without_bytes_are_refused_under_the_budget() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.avro");
    let schema = row_schema(
        r#"{"name":"v","type":{"type":"array","items":{"type":"map","values":"null"}}}"#,
    );
    write_raw_ocf(&path, &schema, 1, &nested_payload(1500, 1500, &[0]));
    assert_refused(&path, "map");
}

#[test]
fn declared_counts_under_a_union_are_refused_under_the_budget() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("union.avro");
    let schema = row_schema(
        r#"{"name":"v","type":["null",{"type":"array","items":{"type":"array","items":"null"}}]}"#,
    );
    let mut payload = vec![2];
    payload.extend(nested_payload(1500, 2000, &[]));
    write_raw_ocf(&path, &schema, 1, &payload);
    assert_refused(&path, "union");
}

#[test]
fn declared_counts_of_a_named_item_type_are_refused_under_the_budget() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("named.avro");
    let schema = row_schema(
        r#"{"name":"d","type":{"type":"fixed","name":"Empty","size":0}},{"name":"v","type":{"type":"array","items":{"type":"array","items":"Empty"}}}"#,
    );
    write_raw_ocf(&path, &schema, 1, &nested_payload(1500, 2000, &[]));
    assert_refused(&path, "named");
}

#[test]
fn the_fields_of_each_counted_item_are_charged() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.avro");
    let fields = (0..20)
        .map(|index| format!(r#"{{"name":"f{index}","type":"null"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    let item = format!(r#"{{"type":"record","name":"Wide","fields":[{fields}]}}"#);
    write_raw_ocf(
        &path,
        &nested_schema(&item),
        1,
        &nested_payload(600, 500, &[]),
    );
    assert_refused(&path, "wide");
}

#[test]
fn a_total_item_count_past_the_cap_is_refused_whatever_the_budget() {
    if !in_child_with_budget(1 << 20) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.avro");
    write_raw_ocf(
        &path,
        &nested_schema(r#""null""#),
        1,
        &nested_payload(100, 700_000, &[]),
    );
    let error = convert_jsonl(&path).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(tag(&error), "avro-refused", "{error}");
    assert!(error.to_string().contains("more than Iqleb reads at once"));
}

#[test]
fn the_charge_is_found_in_a_late_row_and_a_late_block() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let schema = nested_schema(r#""null""#);
    let empty_rows = 4_200_000u64;

    let late_row = dir.path().join("late-row.avro");
    let mut payload = vec![0; empty_rows as usize];
    payload.extend(nested_payload(1500, 2000, &[]));
    write_raw_ocf(&late_row, &schema, empty_rows + 1, &payload);
    assert_refused(&late_row, "late row");

    let late_block = dir.path().join("late-block.avro");
    write_raw_ocf(
        &late_block,
        &schema,
        empty_rows,
        &vec![0; empty_rows as usize],
    );
    let heavy = nested_payload(1500, 2000, &[]);
    let mut bytes = std::fs::read(&late_block).unwrap();
    append_avro_long(&mut bytes, 1);
    append_avro_long(&mut bytes, heavy.len() as u64);
    bytes.extend(heavy);
    bytes.extend([0xa5; 16]);
    std::fs::write(&late_block, bytes).unwrap();
    assert_refused(&late_block, "late block");
}

#[test]
fn the_heaviest_batch_of_rows_decides() {
    if !in_child_with_budget(256) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("early.avro");
    let mut payload = nested_payload(1500, 2000, &[]);
    payload.extend(vec![0; 20_000]);
    write_raw_ocf(&path, &nested_schema(r#""null""#), 20_001, &payload);
    assert_refused(&path, "early");
}

#[test]
fn attempt_child() {
    let Some(path) = std::env::var_os(ATTEMPT_ENV) else {
        return;
    };
    match convert_jsonl(Path::new(&path)) {
        Ok(_) => println!("RESULT:ok"),
        Err(error) => println!("RESULT:{error}"),
    }
}

fn attempt_with(input: &Path, budget_mb: u64) -> String {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", ATTEMPT_TEST, "--nocapture"])
        .env(ATTEMPT_ENV, input)
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .find_map(|line| line.strip_prefix("RESULT:"))
        .unwrap_or_else(|| panic!("no result from the attempt: {output:?}"))
        .to_string()
}

#[test]
fn the_refusal_advises_a_budget_that_converts_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("advice.avro");
    write_raw_ocf(
        &path,
        &nested_schema(r#""null""#),
        1,
        &nested_payload(1500, 1000, &[]),
    );
    let refused = attempt_with(&path, 128);
    let advice: u64 = refused
        .split("IQLEB_MEMORY_BUDGET_MB to ")
        .nth(1)
        .and_then(|rest| rest.split(' ').next())
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| panic!("no budget advice in: {refused}"));
    assert_eq!(attempt_with(&path, advice), "ok", "{refused}");
}
