use std::io::Write;

use flate2::write::GzEncoder;
use flate2::Compression;
use iqleb_core::OutputFormat;

use crate::common::edge_cases::run;

fn tar() -> Vec<u8> {
    let mut header = vec![0u8; 512];
    header[..5].copy_from_slice(b"a.txt");
    header[100..108].copy_from_slice(b"0000644\0");
    header[124..136].copy_from_slice(b"00000000005\0");
    header[136..148].copy_from_slice(b"00000000000\0");
    header[156] = b'0';
    header[257..265].copy_from_slice(b"ustar\x0000");
    header[148..156].fill(b' ');
    let sum: u32 = header.iter().map(|&byte| u32::from(byte)).sum();
    header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    header.extend_from_slice(b"hello");
    header.resize(2048, 0);
    header
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn assert_convert_refused(name: &str, bytes: &[u8]) {
    let outcome = run(name, bytes, OutputFormat::Zip);
    assert!(outcome.converted.is_err(), "{}", bytes.escape_ascii());
}

#[test]
fn a_whole_archive_converts_under_both_extensions() {
    for name in ["case.tar.gz", "case.tgz"] {
        let outcome = run(name, &gzip(&tar()), OutputFormat::Zip);
        outcome.inspected.unwrap();
        outcome.converted.unwrap();
        assert!(outcome.output.starts_with(b"PK"));
    }
}

#[test]
fn every_truncation_of_the_compressed_stream_is_refused() {
    let whole = gzip(&tar());
    for length in 0..whole.len() {
        assert_convert_refused("case.tar.gz", &whole[..length]);
    }
}

#[test]
fn a_damaged_checksum_or_length_trailer_is_refused() {
    let whole = gzip(&tar());
    for back in [8, 4] {
        let mut bytes = whole.clone();
        let at = bytes.len() - back;
        bytes[at] ^= 0xFF;
        assert_convert_refused("case.tar.gz", &bytes);
    }
}

#[test]
fn content_that_is_not_gzip_is_refused() {
    let hostile: [&[u8]; 3] = [b"x", b"PK\x03\x04", &[0x1F, 0x8B, 0xFF, 0xFF]];
    for bytes in hostile {
        assert_convert_refused("case.tar.gz", bytes);
    }
}

#[test]
fn an_uncompressed_tar_under_the_gzip_name_is_read_as_a_tar() {
    let outcome = run("case.tar.gz", &tar(), OutputFormat::Zip);
    outcome.converted.unwrap();
    assert!(outcome.output.starts_with(b"PK"));
}

#[test]
fn a_compressed_stream_that_is_not_a_tar_is_refused() {
    for data in [&b"plain words"[..], &[0xFF; 1024]] {
        assert_convert_refused("case.tar.gz", &gzip(data));
    }
}

#[test]
fn a_tar_cut_inside_the_compressed_stream_is_refused() {
    for length in [100, 511, 512, 514] {
        assert_convert_refused("case.tar.gz", &gzip(&tar()[..length]));
    }
}

#[test]
fn trailing_bytes_after_the_stream_return_a_clean_result() {
    for tail in [&b"\0\0\0\0"[..], b"junk", &[0x1F, 0x8B]] {
        let mut bytes = gzip(&tar());
        bytes.extend_from_slice(tail);
        run("case.tar.gz", &bytes, OutputFormat::Zip);
    }
}
