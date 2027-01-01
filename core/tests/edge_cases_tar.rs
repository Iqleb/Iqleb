use iqleb_core::OutputFormat;

use crate::common::edge_cases::{assert_cut, refused, run};

const BLOCK: usize = 512;

fn seal(header: &mut [u8]) {
    header[148..156].fill(b' ');
    let sum: u32 = header[..BLOCK].iter().map(|&byte| u32::from(byte)).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
}

fn member(name: &[u8], kind: u8, link: &[u8], data: &[u8]) -> Vec<u8> {
    let mut header = vec![0u8; BLOCK];
    header[..name.len()].copy_from_slice(name);
    header[100..108].copy_from_slice(b"0000644\0");
    header[108..116].copy_from_slice(b"0000000\0");
    header[116..124].copy_from_slice(b"0000000\0");
    header[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
    header[136..148].copy_from_slice(b"00000000000\0");
    header[156] = kind;
    header[157..157 + link.len()].copy_from_slice(link);
    header[257..265].copy_from_slice(b"ustar\x0000");
    seal(&mut header);
    header.extend_from_slice(data);
    header.resize(header.len().next_multiple_of(BLOCK), 0);
    header
}

fn finish(mut members: Vec<u8>) -> Vec<u8> {
    members.resize(members.len() + 2 * BLOCK, 0);
    members
}

fn sample() -> Vec<u8> {
    finish(member(b"a.txt", b'0', b"", b"hello"))
}

fn resealed(at: usize, value: &[u8]) -> Vec<u8> {
    let mut bytes = sample();
    bytes[at..at + value.len()].copy_from_slice(value);
    seal(&mut bytes[..BLOCK]);
    bytes
}

fn assert_convert_refused(bytes: &[u8]) {
    let outcome = run("case.tar", bytes, OutputFormat::Zip);
    assert!(outcome.converted.is_err(), "{} bytes", bytes.len());
}

#[test]
fn a_whole_archive_converts() {
    let outcome = run("case.tar", &sample(), OutputFormat::Zip);
    outcome.inspected.unwrap();
    outcome.converted.unwrap();
    assert!(outcome.output.starts_with(b"PK"));
}

#[test]
fn a_cut_inside_the_header_or_the_member_data_is_refused() {
    for length in [1, 100, 156, 511, BLOCK, BLOCK + 1, BLOCK + 4] {
        assert_convert_refused(&sample()[..length]);
    }
}

#[test]
fn a_cut_inside_the_padding_or_end_blocks_loses_only_zeros() {
    for length in [BLOCK + 5, BLOCK + 200, 2 * BLOCK, 3 * BLOCK, 4 * BLOCK - 1] {
        assert_cut("case.tar", &sample(), length, OutputFormat::Zip);
    }
}

#[test]
fn foreign_and_garbage_content_is_refused() {
    let hostile: [&[u8]; 4] = [
        b"x",
        b"PK\x03\x04\x14\x00\x00\x00",
        &[0xFF; BLOCK],
        &[b'a'; 2 * BLOCK],
    ];
    for bytes in hostile {
        refused("case.tar", bytes, OutputFormat::Zip);
    }
}

#[test]
fn an_empty_archive_returns_a_clean_result() {
    for length in [0, BLOCK, 2 * BLOCK] {
        run("case.tar", &vec![0; length], OutputFormat::Zip);
    }
}

#[test]
fn a_wrong_checksum_is_refused() {
    let mut bytes = sample();
    bytes[0] = b'b';
    assert_convert_refused(&bytes);
}

#[test]
fn impossible_member_sizes_are_refused() {
    for size in [
        &b"77777777777\0"[..],
        b"-0000000001\0",
        b"zzzzzzzzzzz\0",
        b"99999999999\0",
        b"\x80\0\0\0\x7f\xff\xff\xff\xff\xff\xff\xff",
        b"\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff",
    ] {
        assert_convert_refused(&resealed(124, size));
    }
}

#[test]
fn hostile_member_names_return_a_clean_result() {
    for name in [
        &b"../escape.txt"[..],
        b"/absolute.txt",
        b"a/../../escape.txt",
        b"C:\\escape.txt",
        b"\xff\xfe",
        b"",
    ] {
        let outcome = run(
            "case.tar",
            &finish(member(name, b'0', b"", b"x")),
            OutputFormat::Zip,
        );
        if outcome.converted.is_ok() {
            assert!(
                !outcome.output.windows(3).any(|w| w == b"../"),
                "{}",
                name.escape_ascii()
            );
        }
    }
}

#[test]
fn hostile_links_and_special_members_return_a_clean_result() {
    for (kind, link) in [
        (b'1', &b"missing"[..]),
        (b'1', b"self"),
        (b'2', b"../../outside"),
        (b'2', b"/etc/passwd"),
        (b'3', b""),
        (b'6', b""),
        (b'Z', b""),
    ] {
        run(
            "case.tar",
            &finish(member(b"self", kind, link, b"")),
            OutputFormat::Zip,
        );
    }
}

#[test]
fn damaged_extension_records_return_a_clean_result() {
    for record in [
        &b""[..],
        b"0 path=a\n",
        b"999999999 path=a\n",
        b"18446744073709551616 size=1\n",
        b"20 size=99999999999\n",
        b"nonsense",
        b"9 path=\n\xff",
    ] {
        for kind in *b"xgLK" {
            let mut bytes = member(b"ext", kind, b"", record);
            bytes.extend_from_slice(&sample());
            run("case.tar", &bytes, OutputFormat::Zip);
        }
    }
}

#[test]
fn repeated_extension_headers_without_a_member_return_a_clean_result() {
    let record = member(b"ext", b'x', b"", b"9 path=a\n").repeat(64);
    run("case.tar", &finish(record), OutputFormat::Zip);
}
