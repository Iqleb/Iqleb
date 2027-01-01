use super::support::*;
use crate::common::error_fields::field_in;
use std::path::Path;

fn xz_with_dictionary_property(property: u8) -> Vec<u8> {
    let mut bytes = xz_bytes(CSV.as_bytes());
    assert_eq!(bytes[12], 2);
    bytes[16] = property;
    let mut crc = flate2::Crc::new();
    crc.update(&bytes[12..20]);
    bytes[20..24].copy_from_slice(&crc.sum().to_le_bytes());
    bytes
}

fn zstd_with_window_descriptor(descriptor: u8) -> Vec<u8> {
    let mut bytes = vec![0x28, 0xB5, 0x2F, 0xFD, 0x00, descriptor];
    let payload = CSV.as_bytes();
    bytes.extend(((payload.len() as u32) << 3 | 1).to_le_bytes()[..3].to_vec());
    bytes.extend(payload);
    bytes
}

fn jsonl_rows_of(path: &Path) -> String {
    to_jsonl(path, "rows.jsonl").unwrap()
}

#[test]
fn the_largest_accepted_dictionary_and_window_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    let expected = jsonl_rows_of(&xz_file(dir.path(), "plain.csv.xz", CSV.as_bytes()));
    let accepted = [
        ("dict96.csv.xz", xz_with_dictionary_property(29)),
        ("win27.csv.zst", zstd_with_window_descriptor(0x88)),
    ];
    for (name, bytes) in accepted {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(jsonl_rows_of(&path), expected, "{name}");
    }
    let lzma = lzma_file(dir.path(), "dict96.csv.lzma", CSV.as_bytes());
    let mut bytes = std::fs::read(&lzma).unwrap();
    bytes[1..5].copy_from_slice(&(96u32 << 20).to_le_bytes());
    std::fs::write(&lzma, bytes).unwrap();
    assert_eq!(jsonl_rows_of(&lzma), expected);
}

#[test]
fn a_dictionary_or_window_past_the_limit_is_refused_as_a_decoder_memory_limit() {
    let dir = tempfile::tempdir().unwrap();
    let xz = dir.path().join("dict128.csv.xz");
    std::fs::write(&xz, xz_with_dictionary_property(30)).unwrap();
    let zst = dir.path().join("win28.csv.zst");
    std::fs::write(&zst, zstd_with_window_descriptor(0x90)).unwrap();
    let lzma = lzma_file(dir.path(), "dict128.csv.lzma", CSV.as_bytes());
    let mut bytes = std::fs::read(&lzma).unwrap();
    bytes[1..5].copy_from_slice(&(128u32 << 20).to_le_bytes());
    std::fs::write(&lzma, bytes).unwrap();
    for (path, declared, limit) in [
        (&xz, "128 MiB", "96 MiB"),
        (&lzma, "128 MiB", "96 MiB"),
        (&zst, "256 MiB", "128 MiB"),
    ] {
        let error = to_jsonl(path, "refused.jsonl").unwrap_err();
        assert_eq!(error.kind(), "needs-memory", "{error}");
        let fields = error.fields();
        let field = |name: &str| field_in(&fields, name);
        assert_eq!(field("detailTag"), Some("decoder-memory-limit"), "{error}");
        assert_eq!(field("declared"), Some(declared), "{error}");
        assert_eq!(field("limit"), Some(limit), "{error}");
    }
}
