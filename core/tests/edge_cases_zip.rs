use iqleb_core::OutputFormat;

use crate::common::edge_cases::{refused, run};

struct Member<'a> {
    name: &'a [u8],
    data: &'a [u8],
}

fn crc32(data: &[u8]) -> u32 {
    let mut hasher = flate2::Crc::new();
    hasher.update(data);
    hasher.sum()
}

fn zip(members: &[Member]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for member in members {
        let offset = out.len() as u32;
        let mut shared = Vec::new();
        shared.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        shared.extend_from_slice(&crc32(member.data).to_le_bytes());
        shared.extend_from_slice(&(member.data.len() as u32).to_le_bytes());
        shared.extend_from_slice(&(member.data.len() as u32).to_le_bytes());
        shared.extend_from_slice(&(member.name.len() as u16).to_le_bytes());
        shared.extend_from_slice(&[0, 0]);
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&shared);
        out.extend_from_slice(member.name);
        out.extend_from_slice(member.data);
        directory.extend_from_slice(b"PK\x01\x02\x14\x00");
        directory.extend_from_slice(&shared);
        directory.extend_from_slice(&[0; 10]);
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(member.name);
    }
    let start = out.len() as u32;
    let count = members.len() as u16;
    out.extend_from_slice(&directory);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

fn sample() -> Vec<u8> {
    zip(&[Member {
        name: b"a.txt",
        data: b"hello",
    }])
}

fn assert_refused(bytes: &[u8]) {
    refused("case.zip", bytes, OutputFormat::Tar);
}

fn assert_convert_refused(bytes: &[u8]) {
    let outcome = run("case.zip", bytes, OutputFormat::Tar);
    assert!(outcome.converted.is_err(), "{}", bytes.escape_ascii());
}

fn end_record(bytes: &[u8]) -> usize {
    bytes.len() - 22
}

fn patched(at: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = sample();
    bytes[at..at + value.len()].copy_from_slice(value);
    bytes
}

#[test]
fn a_whole_archive_converts() {
    let outcome = run("case.zip", &sample(), OutputFormat::Tar);
    outcome.inspected.unwrap();
    outcome.converted.unwrap();
    assert!(outcome.output.windows(5).any(|window| window == b"hello"));
}

#[test]
fn every_truncation_is_refused() {
    let whole = sample();
    for length in 0..whole.len() {
        assert_refused(&whole[..length]);
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 5] = [
        b"PK",
        b"PK\x03\x04",
        b"plain words\n",
        b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
        &[0xFF; 128],
    ];
    for bytes in hostile {
        assert_refused(bytes);
    }
}

#[test]
fn impossible_directory_counts_and_offsets_return_a_clean_result() {
    let end = end_record(&sample());
    for count in [0u16, 2, u16::MAX] {
        let mut bytes = patched(end + 8, &count.to_le_bytes());
        bytes[end + 10..end + 12].copy_from_slice(&count.to_le_bytes());
        run("case.zip", &bytes, OutputFormat::Tar);
    }
    for at in [end + 12, end + 16] {
        for value in [u32::MAX, u32::MAX - 1, i32::MAX as u32] {
            assert_convert_refused(&patched(at, &value.to_le_bytes()));
        }
    }
}

#[test]
fn declared_member_sizes_that_disagree_with_the_data_are_refused() {
    let directory = sample()
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .unwrap();
    for size in [0u32, 4, 6, i32::MAX as u32, u32::MAX - 1] {
        let mut bytes = patched(directory + 20, &size.to_le_bytes());
        bytes[directory + 24..directory + 28].copy_from_slice(&size.to_le_bytes());
        assert_convert_refused(&bytes);
    }
}

#[test]
fn a_damaged_member_fails_its_checksum() {
    let at = sample().windows(5).position(|w| w == b"hello").unwrap();
    assert_convert_refused(&patched(at, b"j"));
}

#[test]
fn a_member_offset_outside_the_file_is_refused() {
    let directory = sample()
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .unwrap();
    for offset in [1u32, u32::MAX - 1, i32::MAX as u32] {
        assert_convert_refused(&patched(directory + 42, &offset.to_le_bytes()));
    }
}

#[test]
fn an_unknown_compression_method_is_refused() {
    let directory = sample()
        .windows(4)
        .position(|w| w == b"PK\x01\x02")
        .unwrap();
    let mut bytes = patched(8, &[97, 0]);
    bytes[directory + 10..directory + 12].copy_from_slice(&[97, 0]);
    assert_convert_refused(&bytes);
}

#[test]
fn hostile_member_names_never_reach_the_output_as_written() {
    for name in [
        &b"../escape.txt"[..],
        b"/absolute.txt",
        b"a/../../escape.txt",
        b"..\\escape.txt",
        b"C:\\escape.txt",
        b"nul\0name.txt",
        b"",
    ] {
        let bytes = zip(&[Member { name, data: b"x" }]);
        let outcome = run("case.zip", &bytes, OutputFormat::Tar);
        if outcome.converted.is_ok() {
            let stored = &outcome.output[..100.min(outcome.output.len())];
            assert!(!stored.starts_with(b"/"), "{}", name.escape_ascii());
            assert!(
                !stored.windows(3).any(|w| w == b"../"),
                "{}",
                name.escape_ascii()
            );
        }
    }
}

#[test]
fn duplicate_member_names_return_a_clean_result() {
    let member = || Member {
        name: b"same",
        data: b"x",
    };
    run("case.zip", &zip(&[member(), member()]), OutputFormat::Tar);
}

#[test]
fn deeply_nested_and_overlong_names_return_a_clean_result() {
    let deep = "a/".repeat(2048);
    let long = "n".repeat(u16::MAX as usize);
    for name in [deep.as_bytes(), long.as_bytes(), b"\xff\xfe\x80"] {
        let bytes = zip(&[Member { name, data: b"x" }]);
        run("case.zip", &bytes, OutputFormat::Tar);
    }
}

#[test]
fn an_archive_with_no_members_returns_a_clean_result() {
    run("case.zip", &zip(&[]), OutputFormat::Tar);
}
