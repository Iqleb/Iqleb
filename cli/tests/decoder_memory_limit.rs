use crate::common::{iqleb, run_on, run_on_two, stderr_of, write_file};
use std::path::{Path, PathBuf};

const MIB: u64 = 1 << 20;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (!(crc & 1)).wrapping_add(1));
        }
    }
    !crc
}

fn xz_with_dictionary_property(property: u8) -> Vec<u8> {
    let mut bytes = vec![0xFD, b'7', b'z', b'X', b'Z', 0, 0, 1];
    bytes.extend(crc32(&[0, 1]).to_le_bytes());
    let block = [2, 0, 0x21, 1, property, 0, 0, 0];
    bytes.extend(block);
    bytes.extend(crc32(&block).to_le_bytes());
    bytes.extend([0; 32]);
    bytes
}

fn lzma_with_dictionary(bytes: u32) -> Vec<u8> {
    let mut out = vec![0x5D];
    out.extend(bytes.to_le_bytes());
    out.extend(u64::MAX.to_le_bytes());
    out.extend([0; 32]);
    out
}

fn zstd_with_window_descriptor(descriptor: u8) -> Vec<u8> {
    let mut out = vec![0x28, 0xB5, 0x2F, 0xFD, 0x00, descriptor];
    out.extend([0x09, 0x00, 0x00, b'a', b',']);
    out
}

fn zstd_single_segment(content_size: u64) -> Vec<u8> {
    let mut out = vec![0x28, 0xB5, 0x2F, 0xFD, 0xE0];
    out.extend(content_size.to_le_bytes());
    out.extend([0x09, 0x00, 0x00, b'a', b',']);
    out
}

struct Case {
    name: &'static str,
    bytes: Vec<u8>,
    codec: &'static str,
    declared: &'static str,
    limit: &'static str,
    advice: &'static str,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "dict128.csv.xz",
            bytes: xz_with_dictionary_property(30),
            codec: "xz",
            declared: "128 MiB",
            limit: "96 MiB",
            advice: "xz --lzma2=dict=64MiB",
        },
        Case {
            name: "lzma128.csv.lzma",
            bytes: lzma_with_dictionary((128 * MIB) as u32),
            codec: "lzma",
            declared: "128 MiB",
            limit: "96 MiB",
            advice: "--lzma1=dict=64MiB",
        },
        Case {
            name: "win28.csv.zst",
            bytes: zstd_with_window_descriptor(0x90),
            codec: "zstd",
            declared: "256 MiB",
            limit: "128 MiB",
            advice: "zstd --long=27",
        },
        Case {
            name: "single.csv.zst",
            bytes: zstd_single_segment(300 * MIB),
            codec: "zstd",
            declared: "300 MiB",
            limit: "128 MiB",
            advice: "zstd --long=27",
        },
    ]
}

fn assert_wording(case: &Case, message: &str) {
    assert!(message.contains(case.name), "{message}");
    assert!(message.contains(case.limit), "{message}");
    assert!(message.contains(case.advice), "{message}");
    assert!(message.contains(case.declared), "{message}");
    assert!(message.contains("decompress it first"), "{message}");
    assert!(message.contains("only Iqleb's"), "{message}");
    assert!(!message.contains("memory limit reached"), "{message}");
    assert!(!message.contains("too much memory"), "{message}");
}

fn write_cases(dir: &Path) -> Vec<(Case, PathBuf)> {
    cases()
        .into_iter()
        .map(|case| {
            let path = write_file(dir, case.name, &case.bytes);
            (case, path)
        })
        .collect()
}

#[test]
fn convert_names_the_declared_size_the_limit_and_a_way_forward() {
    let dir = tempfile::tempdir().unwrap();
    for (case, path) in write_cases(dir.path()) {
        let output = dir.path().join(format!("{}.jsonl", case.name));
        let result = run_on_two(&["convert", "--to", "jsonl", "-o"], &output, &path);
        assert!(!result.status.success());
        assert_wording(&case, &stderr_of(&result));
        assert!(!output.exists());
    }
}

#[test]
fn inspect_gives_the_same_wording() {
    let dir = tempfile::tempdir().unwrap();
    for (case, path) in write_cases(dir.path()) {
        let result = run_on(&["inspect"], &path);
        assert!(!result.status.success());
        assert_wording(&case, &stderr_of(&result));
    }
}

#[test]
fn json_carries_a_machine_readable_kind_and_fields() {
    let dir = tempfile::tempdir().unwrap();
    for (case, path) in write_cases(dir.path()) {
        let result = run_on_two(
            &["convert", "--json", "--to", "jsonl", "-o"],
            dir.path().join(format!("{}.jsonl", case.name)),
            &path,
        );
        let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        let entry = &summary["results"][0];
        assert_eq!(entry["errorKind"], "needs-memory");
        let fields = &entry["errorFields"];
        assert_eq!(fields["detailTag"], "decoder-memory-limit");
        assert_eq!(fields["codec"], case.codec);
        assert_eq!(fields["declared"], case.declared);
        assert_eq!(fields["limit"], case.limit);
    }
}

#[test]
fn a_batch_reports_each_refusal_with_the_same_wording() {
    let dir = tempfile::tempdir().unwrap();
    let written = write_cases(dir.path());
    let out_dir = dir.path().join("out");
    std::fs::create_dir(&out_dir).unwrap();
    let mut command = iqleb();
    command
        .args(["convert", "--to", "jsonl", "--output-dir"])
        .arg(&out_dir);
    for (_, path) in &written {
        command.arg(path);
    }
    let result = command.output().unwrap();
    assert!(!result.status.success());
    let message = stderr_of(&result);
    for (case, _) in &written {
        assert_wording(case, &message);
    }
}

#[test]
fn every_text_reader_gets_the_message() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "d.json.xz",
        "d.jsonl.xz",
        "d.tsv.xz",
        "d.psv.xz",
        "d.csv.xz",
    ] {
        let path = write_file(dir.path(), name, xz_with_dictionary_property(30));
        let result = run_on_two(
            &["convert", "--to", "parquet", "-o"],
            dir.path().join(format!("{name}.out.parquet")),
            &path,
        );
        let message = stderr_of(&result);
        assert!(!result.status.success(), "{name}");
        assert!(message.contains("128 MiB"), "{name}: {message}");
        assert!(message.contains("96 MiB"), "{name}: {message}");
    }
}
