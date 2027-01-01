use iqleb_core::OutputFormat;

use super::support::{convert_file, fixture, write};

const TEXT: u8 = 130;
const BINARY: u8 = 129;
const FIRST: usize = 0;
const LAST: usize = 3;

fn with_entries(name: &str, entries: &[(usize, u8, &[u8])]) -> Vec<String> {
    let mut bytes = std::fs::read(fixture(name)).unwrap();
    let starts: Vec<usize> = (0..bytes.len())
        .filter(|&at| bytes[at..].starts_with(b"GSO"))
        .collect();
    let kind = if name.contains("_117_") { 11 } else { 15 };
    for &(entry, code, content) in entries {
        let at = starts[entry] + kind;
        assert_eq!(bytes[at], TEXT);
        let mut len = [bytes[at + 1], bytes[at + 2], bytes[at + 3], bytes[at + 4]];
        if name.ends_with("_be.dta") {
            len.reverse();
        }
        assert_eq!(u32::from_le_bytes(len) as usize, content.len());
        bytes[at] = code;
        bytes[at + 5..at + 5 + content.len()].copy_from_slice(content);
    }
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "edited.dta", &bytes);
    let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
    std::fs::read_to_string(output)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn every_byte_of_a_binary_long_string_is_kept() {
    for name in [
        "strl_117_le.dta",
        "strl_117_be.dta",
        "strl_118_le.dta",
        "strl_118_be.dta",
        "strl_119_le.dta",
        "strl_119_be.dta",
    ] {
        let lines = with_entries(name, &[(FIRST, BINARY, b"PNG\0!!")]);
        assert!(lines[1].contains("base64:UE5HACEh"), "{name}: {}", lines[1]);
        assert!(lines.last().unwrap().contains("end"), "{name}");
    }
}

#[test]
fn a_long_string_marked_binary_that_is_not_text_is_kept_as_bytes() {
    for name in ["strl_117_le.dta", "strl_118_le.dta"] {
        let lines = with_entries(name, &[(FIRST, BINARY, b"\x81bcdef")]);
        assert!(lines[1].contains("base64:gWJjZGVm"), "{name}: {}", lines[1]);
    }
}

#[test]
fn a_long_string_marked_binary_that_is_text_stays_text() {
    let lines = with_entries("strl_118_le.dta", &[(FIRST, BINARY, "abcdé".as_bytes())]);
    assert!(lines[1].contains("abcdé"), "{}", lines[1]);
    let lines = with_entries("strl_117_le.dta", &[(FIRST, BINARY, b"abcd\xe9\x80")]);
    assert!(lines[1].contains("abcdé€"), "{}", lines[1]);
}

#[test]
fn text_that_looks_like_tagged_bytes_is_marked_only_beside_binary_entries() {
    let text = (FIRST, TEXT, &b"text:\0"[..]);
    let alone = with_entries("strl_118_le.dta", &[text]);
    assert!(!alone[1].contains("text:text:"), "{}", alone[1]);
    assert!(alone[1].contains("text:"), "{}", alone[1]);
    let beside = with_entries("strl_118_le.dta", &[text, (LAST, BINARY, b"a\0b\0")]);
    assert!(beside[1].contains("text:text:"), "{}", beside[1]);
    assert!(beside.last().unwrap().contains("base64:YQBiAA=="));
}
