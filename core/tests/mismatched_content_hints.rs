use crate::common;

use common::write_file;
use iqleb_core::{convert, ConvertOptions};
use std::io::Write;
use std::path::Path;

const CSV: &str = "a,b\n1,x\n2,y\n";

fn bzip2_bytes(content: &[u8]) -> Vec<u8> {
    let mut enc = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
    enc.write_all(content).unwrap();
    enc.finish().unwrap()
}

fn gzip_bytes(content: &[u8]) -> Vec<u8> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(content).unwrap();
    enc.finish().unwrap()
}

fn refusals(path: &Path) -> (String, String) {
    let output = path.with_file_name("out.parquet");
    let from_convert = convert(path, &output, &ConvertOptions::default(), |_| {})
        .expect_err("convert must refuse")
        .to_string();
    let from_inspect = iqleb_core::inspect(path, None)
        .expect_err("inspect must refuse")
        .to_string();
    (from_convert, from_inspect)
}

fn refusal(name: &str, content: impl AsRef<[u8]>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), name, content);
    let (from_convert, from_inspect) = refusals(&input);
    assert_eq!(from_convert, from_inspect);
    from_convert
}

#[test]
fn plain_text_under_each_compression_suffix_says_it_is_not_compressed() {
    for (suffix, codec) in [
        ("gz", "gzip"),
        ("bz2", "bzip2"),
        ("xz", "xz"),
        ("zst", "zstd"),
    ] {
        let name = format!("plain.csv.{suffix}");
        let message = refusal(&name, CSV);
        assert!(
            message.contains(&format!(
                "isn't valid — expected {codec}-compressed data: it is not compressed; drop the .{suffix} suffix (plain.csv)"
            )),
            "{suffix}: {message}"
        );
    }
}

#[test]
fn another_codec_under_a_compression_suffix_names_the_real_codec() {
    let message = refusal("bz2_named.csv.gz", bzip2_bytes(CSV.as_bytes()));
    assert!(
        message.contains("expected gzip-compressed data: it holds bzip2-compressed data; rename it to bz2_named.csv.bz2"),
        "{message}"
    );
    let message = refusal("gz_named.csv.bz2", gzip_bytes(CSV.as_bytes()));
    assert!(
        message.contains("expected bzip2-compressed data: it holds gzip-compressed data; rename it to gz_named.csv.gz"),
        "{message}"
    );
}

#[test]
fn plain_jsonl_under_a_gz_suffix_is_named_too() {
    let message = refusal("plain.jsonl.gz", "{\"a\":1}\n{\"a\":2}\n");
    assert!(
        message.contains("it is not compressed; drop the .gz suffix (plain.jsonl)"),
        "{message}"
    );
}

#[test]
fn lzma_has_no_signature_and_keeps_the_decoder_wording() {
    let message = refusal("plain.csv.lzma", CSV);
    assert!(!message.contains("it is not compressed"), "{message}");
}

#[test]
fn a_damaged_file_with_the_right_signature_keeps_the_codec_message() {
    let mut bytes = gzip_bytes(CSV.as_bytes());
    bytes.truncate(bytes.len() - 12);
    let message = refusal("cut.csv.gz", bytes);
    assert!(!message.contains("it is not compressed"), "{message}");
    assert!(!message.contains("it holds"), "{message}");
}

#[test]
fn a_json_array_in_a_jsonl_file_says_to_name_it_json() {
    for (name, content) in [
        (
            "oneline.jsonl",
            "[{\"a\":1,\"b\":\"x\"},{\"a\":2,\"b\":\"y\"}]\n",
        ),
        (
            "pretty.jsonl",
            "[\n  {\"a\":1,\"b\":\"x\"},\n  {\"a\":2,\"b\":\"y\"}\n]\n",
        ),
        ("pretty.ndjson", "[\n  {\"a\":1}\n]\n"),
    ] {
        let message = refusal(name, content);
        assert!(
            message.ends_with("; if this is a complete JSON array, name it .json to read it"),
            "{name}: {message}"
        );
        assert!(message.contains("isn't valid"), "{name}: {message}");
    }
}

#[test]
fn a_compressed_jsonl_holding_a_json_array_keeps_the_wrapper_in_the_hint() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "pretty.jsonl.gz",
        gzip_bytes(b"[\n  {\"a\":1}\n]\n"),
    );
    let (message, _) = refusals(&input);
    assert!(message.contains("name it .json.gz to read it"), "{message}");
    assert!(
        message.contains("the line is damaged or not valid JSON"),
        "{message}"
    );
}

#[test]
fn jsonl_that_is_broken_but_not_an_array_keeps_the_parser_message() {
    let message = refusal("broken.jsonl", "{\"a\":1}\n[1,2]\n");
    assert!(!message.contains("complete JSON array"), "{message}");
    let message = refusal("text.jsonl", "a,b\n1,x\n");
    assert!(!message.contains("complete JSON array"), "{message}");
}

#[test]
fn text_in_a_json_file_no_longer_claims_a_top_level_value() {
    for (name, content) in [
        ("as_csv.json", CSV),
        ("prose.json", "hello world\nsecond line\n"),
        ("names.json", "name,age\nA,1\n"),
    ] {
        let message = refusal(name, content);
        assert!(!message.contains("top-level value"), "{name}: {message}");
        assert!(
            message.contains("the JSON is damaged or not valid at line 1, col 1. If this is delimited text, name it .csv, .tsv or .psv"),
            "{name}: {message}"
        );
    }
}

#[test]
fn a_json_scalar_keeps_the_not_an_array_wording() {
    let message = refusal("scalar.json", "42\n");
    assert!(
        message.contains("the top-level value is not an array"),
        "{message}"
    );
    let message = refusal("null.json", "null\n");
    assert!(
        message.contains("the top-level value is not an array"),
        "{message}"
    );
}

#[test]
fn json_lines_in_a_json_file_keeps_its_hint() {
    let message = refusal(
        "lines.json",
        "{\"a\":1,\"b\":\"x\"}\n{\"a\":2,\"b\":\"y\"}\n",
    );
    assert!(message.contains("looks like JSON Lines"), "{message}");
}

#[test]
fn xz_and_zstd_data_under_another_suffix_are_named() {
    let xz = {
        let mut enc = liblzma::write::XzEncoder::new(Vec::new(), 6);
        enc.write_all(CSV.as_bytes()).unwrap();
        enc.finish().unwrap()
    };
    let zstd = zstd::stream::encode_all(CSV.as_bytes(), 0).unwrap();
    let message = refusal("a.csv.gz", xz);
    assert!(
        message.contains("it holds xz-compressed data; rename it to a.csv.xz"),
        "{message}"
    );
    let message = refusal("b.csv.bz2", zstd);
    assert!(
        message.contains("it holds zstd-compressed data; rename it to b.csv.zst"),
        "{message}"
    );
}

#[test]
fn binary_bytes_under_a_compression_suffix_are_refused_as_damaged_compressed_data() {
    let message = refusal("noise.csv.gz", [0x00u8, 0x01, 0x02, 0x03, 0x04]);
    assert!(
        !message.contains("expected gzip-compressed data"),
        "{message}"
    );
    assert!(
        message.contains("expected gzip data: the compressed data is damaged or cut short"),
        "{message}"
    );
}

#[test]
fn an_empty_json_array_in_a_jsonl_file_gets_the_hint() {
    let message = refusal("empty.jsonl", "[]\n");
    assert!(message.contains("name it .json to read it"), "{message}");
    assert!(message.contains("expected an object"), "{message}");
}

#[test]
fn a_jsonl_file_that_only_starts_with_braces_gets_no_array_hint() {
    let message = refusal("braces.jsonl", "{{\n");
    assert!(!message.contains("complete JSON array"), "{message}");
}

#[test]
fn text_in_a_compressed_json_file_names_the_wrapped_suffixes() {
    let message = refusal("as_csv.json.gz", gzip_bytes(CSV.as_bytes()));
    assert!(
        message.contains("name it .csv.gz, .tsv.gz or .psv.gz"),
        "{message}"
    );
}

#[test]
fn a_stream_cut_inside_its_own_signature_keeps_the_codec_message() {
    for (name, signature) in [
        ("a.csv.gz", &[0x1fu8, 0x8b][..]),
        ("a.csv.zst", &[0x28, 0xb5, 0x2f, 0xfd][..]),
        ("a.csv.bz2", &b"BZh"[..]),
        ("a.csv.xz", &[0xfd, b'7', b'z', b'X', b'Z', 0x00][..]),
    ] {
        for cut in 1..=signature.len() {
            let message = refusal(name, &signature[..cut]);
            assert!(
                !message.contains("it is not compressed"),
                "{name} {cut}: {message}"
            );
            assert!(!message.contains("it holds"), "{name} {cut}: {message}");
        }
    }
}
