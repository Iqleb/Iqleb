use crate::common::{iqleb, run_on, run_on_two, run_with_stdin, stderr_of, write_file};
use std::path::Path;

const GZIP: &[u8] = &[0x1f, 0x8b, 0x08, 0x00, 0x01, 0x02, 0x03, 0x04, 0x00, 0x03];
const ZSTD: &[u8] = &[0x28, 0xb5, 0x2f, 0xfd, 0x24, 0x08, 0x41, 0x00, 0x00];
const XZ: &[u8] = &[0xfd, b'7', b'z', b'X', b'Z', 0x00, 0x00, 0x04, 0xe6, 0xd6];
const BZIP2: &[u8] = b"BZh91AY&SY\x7f\xc3\xa4\x00\x00\x01\x80\x00";
const GZIP_OF_GZIP: &[u8] = &[
    0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x93, 0xef, 0xe6, 0x60, 0x48, 0x4c,
    0x4a, 0x4e, 0x49, 0x4d, 0x4b, 0xcf, 0x00, 0x00, 0xf4, 0xb3, 0x83, 0x89, 0x0c, 0x00, 0x00, 0x00,
];

const CODECS: [(&str, &str, &[u8]); 4] = [
    ("gzip", "gz", GZIP),
    ("zstd", "zst", ZSTD),
    ("bzip2", "bz2", BZIP2),
    ("xz", "xz", XZ),
];

const FORMATS: [&str; 4] = ["csv", "tsv", "json", "jsonl"];

fn convert(out: &Path, input: &Path) -> std::process::Output {
    run_on_two(&["convert", "--to", "parquet", "-o"], out, input)
}

#[test]
fn compressed_bytes_under_a_text_name_are_named_with_the_fix() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.parquet");
    for (name, suffix, body) in CODECS {
        for format in FORMATS {
            let input = write_file(dir.path(), &format!("lie.{format}"), body);
            let result = convert(&out, &input);
            assert!(!result.status.success());
            let message = stderr_of(&result);
            assert!(
                message.contains(&format!(
                    "expected a .{format} text file: it holds {name}-compressed data; give the file the suffix .{format}.{suffix}, or decompress it first"
                )),
                "{name} {format}: {message}"
            );
            assert!(!message.contains("windows-1252"), "{message}");
        }
    }
}

#[test]
fn a_file_no_suffix_can_rescue_is_only_told_to_be_decompressed() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.parquet");
    for format in ["fwf", "dat"] {
        let input = write_file(dir.path(), &format!("lie.{format}"), GZIP);
        let result = run_on_two(
            &["convert", "--fixed-widths", "3,4", "--to", "parquet", "-o"],
            &out,
            &input,
        );
        let message = stderr_of(&result);
        assert!(
            message.contains("it holds gzip-compressed data; decompress it first"),
            "{format}: {message}"
        );
    }
}

#[test]
fn inspect_names_unannounced_compression_too() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "lie.csv", GZIP);
    let result = run_on(&["inspect"], &input);
    assert!(!result.status.success());
    assert!(
        stderr_of(&result).contains("it holds gzip-compressed data"),
        "{}",
        stderr_of(&result)
    );
}

#[test]
fn compressed_standard_input_is_named_and_not_offered_a_rename() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.parquet");
    for (name, _, body) in CODECS {
        for format in FORMATS {
            let result = run_with_stdin(
                &[
                    "convert",
                    "-",
                    "--from",
                    format,
                    "--to",
                    "parquet",
                    "-o",
                    out.to_str().unwrap(),
                ],
                body,
            );
            assert!(!result.status.success());
            let message = stderr_of(&result);
            assert!(
                message.contains(&format!(
                    "standard input isn't valid — expected a .{format} text file: it holds {name}-compressed data; decompress it first"
                )),
                "{name} {format}: {message}"
            );
        }
    }
}

#[test]
fn a_wrapper_around_a_wrapper_says_the_content_is_compressed_again() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out.parquet");
    let input = write_file(dir.path(), "nest.csv.gz", GZIP_OF_GZIP);
    let result = convert(&out, &input);
    assert!(!result.status.success());
    let message = stderr_of(&result);
    assert!(
        message.contains("expected a .csv text file: the decompressed content holds gzip-compressed data again; decompress it once first"),
        "{message}"
    );
}

#[test]
fn the_json_report_keeps_the_invalid_data_kind() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "lie.jsonl", XZ);
    let result = run_on_two(
        &["convert", "--json", "--to", "parquet", "-o"],
        dir.path().join("out.parquet"),
        &input,
    );
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["results"][0]["errorKind"], "invalid-data");
    assert!(report["results"][0]["error"]
        .as_str()
        .unwrap()
        .contains("it holds xz-compressed data"));
}

#[test]
fn text_that_only_begins_like_bzip2_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "text.csv", "BZh91AY&SY,b\n1,x\n");
    let result = convert(&dir.path().join("out.parquet"), &input);
    assert!(result.status.success(), "{}", stderr_of(&result));
}

#[test]
fn a_declared_encoding_keeps_its_own_refusal() {
    let message = stderr_for(GZIP, &["--input-encoding", "windows-1252"]);
    assert!(!message.contains("-compressed"), "{message}");
}

fn stderr_for(body: &[u8], extra: &[&str]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "lie.csv", body);
    let result = iqleb()
        .arg("convert")
        .args(extra)
        .args(["--to", "parquet", "-o"])
        .arg(dir.path().join("out.parquet"))
        .arg(&input)
        .output()
        .unwrap();
    stderr_of(&result)
}

fn bzip2_with_binary_at(offset: usize) -> Vec<u8> {
    let mut body = b"BZh91AY&SY".to_vec();
    body.extend(std::iter::repeat_n(b'a', offset));
    body.extend_from_slice(b"\x01,b\n1,x\n");
    body
}

#[test]
fn bzip2_needs_binary_data_within_sixty_four_bytes_of_the_block_marker() {
    for (offset, named) in [(0, true), (63, true), (64, false), (65, false)] {
        let message = stderr_for(&bzip2_with_binary_at(offset), &[]);
        assert_eq!(
            message.contains("it holds bzip2-compressed data"),
            named,
            "{offset}: {message}"
        );
    }
}

#[test]
fn a_declared_utf8_encoding_still_gets_the_compression_wording() {
    let message = stderr_for(GZIP, &["--input-encoding", "utf-8"]);
    assert!(
        message.contains("it holds gzip-compressed data"),
        "{message}"
    );
}

#[test]
fn bzip2_has_no_level_zero() {
    let message = stderr_for(b"BZh01AY&SY\xff\x00\x01", &[]);
    assert!(!message.contains("-compressed"), "{message}");
}

#[test]
fn a_gzip_header_with_another_method_byte_keeps_the_encoding_refusal() {
    let message = stderr_for(&[0x1f, 0x8b, 0x07, 0x00, 0x01, 0x02], &[]);
    assert!(!message.contains("-compressed"), "{message}");
    assert!(message.contains("expected UTF-8 text"), "{message}");
}
