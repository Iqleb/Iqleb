use super::support::*;
use crate::common;
use crate::common::options::options_for;
use common::inspect;
use std::path::Path;

const CEILING_FLOOR: usize = 64 * 1024 * 1024;

fn repetitive_csv(pad: usize, rows: usize) -> String {
    let name = "A".repeat(pad);
    let row = format!("1,{name},87.5\n");
    let mut csv = String::with_capacity(row.len() * rows + 16);
    csv.push_str("id,name,score\n");
    for _ in 0..rows {
        csv.push_str(&row);
    }
    csv
}

fn repetitive_nested_jsonl(pad: usize, rows: usize) -> String {
    let padding = "A".repeat(pad);
    let nested = format!("{{\"id\":1,\"value\":{{\"nested\":true}},\"padding\":\"{padding}\"}}\n");
    let scalar = format!("{{\"id\":2,\"value\":\"flat\",\"padding\":\"{padding}\"}}\n");
    let mut jsonl = String::with_capacity(rows * nested.len());
    for i in 0..rows {
        jsonl.push_str(if i.is_multiple_of(2) {
            &nested
        } else {
            &scalar
        });
    }
    jsonl
}

fn convert_to_parquet(input: &Path, out: &Path) -> Result<(), iqleb_core::IqlebError> {
    let opts = options_for(iqleb_core::OutputFormat::Parquet);
    iqleb_core::convert(input, out, &opts, |_| {}).map(|_| ())
}

fn assert_rejected(err: &iqleb_core::IqlebError, name: &str, out: &Path) {
    assert_eq!(err.kind(), "decompression-bomb");
    let message = err.to_string();
    assert!(message.contains(name), "{message}");
    assert!(
        message.contains("above the 64.0 MiB safety limit"),
        "{message}"
    );
    assert!(!out.exists(), "no partial output may be left behind");
    assert!(
        !std::fs::read_dir(out.parent().unwrap())
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains(".iqleb-tmp")),
        "no temporary output may be left behind"
    );
}

#[test]
fn zstd_csv_past_the_ceiling_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let csv = repetitive_csv(4000, CEILING_FLOOR / 4008 + 800);
    assert!(csv.len() > CEILING_FLOOR);
    let zst = zstd_file(dir.path(), "bomb.csv.zst", csv.as_bytes());
    let out = dir.path().join("bomb.parquet");

    let on_disk = std::fs::metadata(&zst).unwrap().len();
    assert!(
        on_disk * 500 < CEILING_FLOOR as u64,
        "{on_disk} bytes on disk"
    );

    iqleb_core::inspect(&zst, None).expect("the bounded sample is under the ceiling");

    let err = convert_to_parquet(&zst, &out).expect_err("the ceiling must reject this");
    assert_rejected(&err, "bomb.csv.zst", &out);
}

#[test]
fn lzma_csv_past_the_ceiling_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let csv = repetitive_csv(8000, CEILING_FLOOR / 8008 + 400);
    assert!(csv.len() > CEILING_FLOOR);
    let input = lzma_file(dir.path(), "bomb.csv.lzma", csv.as_bytes());
    let out = dir.path().join("bomb.parquet");

    let on_disk = std::fs::metadata(&input).unwrap().len();
    assert!(
        on_disk * 500 < CEILING_FLOOR as u64,
        "{on_disk} bytes on disk"
    );

    let err = convert_to_parquet(&input, &out).expect_err("the ceiling must reject this");
    assert_rejected(&err, "bomb.csv.lzma", &out);
}

#[test]
fn lzma_dictionary_above_the_memory_cap_is_an_ordinary_read_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = lzma_file(dir.path(), "oversized.csv.lzma", CSV.as_bytes());
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[1..5].copy_from_slice(&u32::MAX.to_le_bytes());
    std::fs::write(&path, bytes).unwrap();
    let output = dir.path().join("oversized.parquet");

    let error = convert_to_parquet(&path, &output).expect_err("dictionary cap must reject");
    assert_ne!(error.kind(), "decompression-bomb");
    assert!(!output.exists());
}

#[test]
fn zstd_nested_jsonl_past_the_ceiling_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let jsonl = repetitive_nested_jsonl(4096, 17_000);
    assert!(jsonl.len() > CEILING_FLOOR);
    let sampled_bytes: usize = jsonl.lines().take(10_000).map(|line| line.len() + 1).sum();
    assert!(
        sampled_bytes < CEILING_FLOOR,
        "the inference sample must not be the rejection path"
    );
    let zstd = zstd_file(dir.path(), "nested-bomb.jsonl.zstd", jsonl.as_bytes());
    let out = dir.path().join("nested-bomb.parquet");

    let on_disk = std::fs::metadata(&zstd).unwrap().len();
    assert!(
        on_disk * 500 < CEILING_FLOOR as u64,
        "{on_disk} bytes on disk"
    );

    let err = convert_to_parquet(&zstd, &out).expect_err("the manual JSONL stream must reject");
    assert_rejected(&err, "nested-bomb.jsonl.zstd", &out);
}

#[test]
fn a_tiny_file_with_a_huge_ratio_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let csv = repetitive_csv(8000, 1_000);
    let gz = gzip(dir.path(), "repetitive.csv.gz", csv.as_bytes());
    let out = dir.path().join("repetitive.parquet");

    let on_disk = std::fs::metadata(&gz).unwrap().len();
    assert!(
        csv.len() as u64 > on_disk * 500,
        "fixture must beat the ratio limit: {} bytes from {on_disk}",
        csv.len()
    );

    convert_to_parquet(&gz, &out).expect("under the floor, so the ratio is moot");
    assert_eq!(inspect(&out).row_count, Some(1_000));
}

#[test]
fn a_json_bomb_hiding_after_the_arrays_close_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = br#"[{"id":1,"name":"Amina"}]"#.to_vec();
    doc.extend(std::iter::repeat_n(b' ', CEILING_FLOOR + 4096));
    let gz = gzip(dir.path(), "trailing.json.gz", &doc);
    assert!(
        std::fs::metadata(&gz).unwrap().len() < 512 * 1024,
        "the fixture must stay small on disk"
    );

    let out = dir.path().join("trailing.parquet");
    let err = convert_to_parquet(&gz, &out).expect_err("the filler crosses the ceiling");
    assert_rejected(&err, "trailing.json.gz", &out);
}

#[test]
fn trailing_whitespace_after_a_json_array_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = br#"[{"id":1,"name":"Amina"},{"id":2,"name":"Omar"}]"#.to_vec();
    doc.extend(std::iter::repeat_n(b'\n', 4096));
    let gz = gzip(dir.path(), "padded.json.gz", &doc);

    let info = inspect(&gz);
    assert_eq!(info.row_count, Some(2));

    let out = dir.path().join("padded.parquet");
    convert_to_parquet(&gz, &out).expect("trailing whitespace is not an error");
    assert!(out.exists());
}
