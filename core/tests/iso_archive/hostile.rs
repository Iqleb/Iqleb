use crate::common::cut_file::assert_cut_is_seen;
use iqleb_core::archive::{ArchiveFormat, ReadError};

use super::support::{
    dir_record, dot, file, fixture, folder, read, read_all, repack_to, write, Image, Node,
};

fn damaged_message(bytes: &[u8]) -> String {
    match read(bytes) {
        Err(ReadError::Damaged(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_directory_that_contains_itself_is_refused() {
    let image = Image::new(&[folder("LOOP", 18)], 18);
    assert!(damaged_message(&image.bytes()).contains("reachable twice"));
}

#[test]
fn two_names_for_one_directory_are_refused_to_stop_fan_out() {
    let mut image = Image::new(&[folder("ONE", 19), folder("TWO", 19)], 18);
    image.directory(19, 18, &[]);
    assert!(damaged_message(&image.bytes()).contains("reachable twice"));
}

#[test]
fn a_chain_of_directories_deeper_than_the_name_limit_refuses_by_name_length() {
    let mut image = Image::new(&[folder("D".repeat(200).as_str(), 19)], 18);
    for level in 0..40_u32 {
        let next = if level < 39 {
            vec![folder("D".repeat(200).as_str(), 20 + level)]
        } else {
            vec![]
        };
        image.directory(19 + level, 18, &next);
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "deep.iso", &image.bytes());
    match read_all(&path) {
        Err(ReadError::Refused(refusal)) => assert_eq!(refusal.kind(), "archive-name-length"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_beyond_the_end_of_the_image_is_damaged() {
    let image = Image::new(&[file("A.TXT;1", 5000, 10)], 18);
    assert!(damaged_message(&image.bytes()).contains("beyond the end"));
}

#[test]
fn a_directory_beyond_the_end_of_the_image_is_damaged() {
    let image = Image::new(&[folder("FAR", 5000)], 18);
    assert!(damaged_message(&image.bytes()).contains("beyond the end"));
}

#[test]
fn a_root_with_no_size_is_damaged() {
    let mut image = Image::new(&[], 18);
    image.sectors[16][166..170].copy_from_slice(&0_u32.to_le_bytes());
    assert!(damaged_message(&image.bytes()).contains("beyond the end"));
}

#[test]
fn a_record_that_crosses_a_sector_is_damaged() {
    let mut image = Image::new(&[], 18);
    let mut sector = Vec::new();
    sector.extend(dot(18, 2048, 0));
    sector.extend(dot(18, 2048, 1));
    while sector.len() + 46 + 34 <= 2010 {
        sector.extend(dir_record(&file("FILLER1.TXT;1", 19, 1)));
    }
    let rest = 2010 - sector.len();
    sector.extend(dir_record(&file(&"F".repeat(rest - 33), 19, 1)));
    assert_eq!(sector.len(), 2010);
    sector.push(60);
    sector.resize(2048, 0);
    image.put(18, sector);
    image.put(19, vec![0; 2048]);
    assert!(damaged_message(&image.bytes()).contains("malformed"));
}

#[test]
fn a_record_shorter_than_the_format_allows_is_damaged() {
    let mut image = Image::new(&[], 18);
    let mut sector = Vec::new();
    sector.extend(dot(18, 2048, 0));
    sector.extend(dot(18, 2048, 1));
    sector.extend([12_u8; 12]);
    sector.resize(2048, 0);
    image.put(18, sector);
    assert!(damaged_message(&image.bytes()).contains("malformed"));
}

#[test]
fn a_multi_extent_file_that_never_ends_is_damaged() {
    let mut node = file("BIG.BIN;1", 19, 4);
    node.flags = 0x80;
    let mut image = Image::new(&[node], 18);
    image.put(19, b"data".to_vec());
    assert!(damaged_message(&image.bytes()).contains("multi-extent"));
}

#[test]
fn a_multi_extent_file_is_joined() {
    let mut first = file("BIG.BIN;1", 19, 4);
    first.flags = 0x80;
    let second = file("BIG.BIN;1", 20, 3);
    let mut image = Image::new(&[first, second], 18);
    image.put(19, b"abcd".to_vec());
    image.put(20, b"efg".to_vec());
    let listed = read(&image.bytes()).unwrap();
    assert_eq!(listed[0].body, b"abcdefg");
}

#[test]
fn declared_sizes_beyond_the_total_limit_refuse_before_any_body_is_read() {
    let big: Vec<Node> = (0..20)
        .map(|index| {
            let mut node = file(&format!("F{index}.BIN;1"), 19, 4);
            node.size = 0xffff_f000;
            node
        })
        .collect();
    let mut image = Image::new(&big, 18);
    image.put(19, vec![0; 2048]);
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "b.iso", &image.bytes());
    let result = repack_to(&path, &dir.path().join("o.zip"), ArchiveFormat::Zip);
    assert!(result.is_err());
}

#[test]
fn every_prefix_of_a_real_image_fails_cleanly() {
    let bytes = std::fs::read(fixture("rock-ridge-joliet.iso")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for len in (0..bytes.len()).step_by(997).chain([bytes.len() - 1]) {
        let path = write(dir.path(), "cut.iso", &bytes[..len]);
        assert_cut_is_seen("iso", &bytes, len, read_all(&path).is_err());
    }
}

#[test]
fn single_byte_corruption_of_directory_data_never_panics() {
    let bytes = std::fs::read(fixture("rock-ridge-joliet.iso")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let start = 16 * 2048;
    for at in (start..start + 8 * 2048).step_by(3) {
        let mut copy = bytes.clone();
        copy[at] ^= 0xff;
        let path = write(dir.path(), "bad.iso", &copy);
        let _ = read_all(&path);
    }
}
