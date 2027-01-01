use iqleb_core::archive::{ArchiveFormat, ArchiveOptions, EntryKind, Timestamp};

use super::raw::{crc32, Member, RawZip, DOS_HOST};
use super::support::{convert, find_all, list, Listed, CENTRAL};

const JUNE_2050: i64 = 2_538_907_200;
const JUNE_2024: i64 = 1_718_445_600;
const DOS_JUNE_2024: u16 = 44 << 9 | 6 << 5 | 15;
const DOS_JUNE_2050: u16 = 70 << 9 | 6 << 5 | 15;

fn field(id: u16, body: &[u8]) -> Vec<u8> {
    [&id.to_le_bytes(), &(body.len() as u16).to_le_bytes(), body].concat()
}

fn unicode_path(version: u8, stored: &[u8], name: &str) -> Vec<u8> {
    let crc = crc32(stored).to_le_bytes();
    field(0x7075, &[&[version][..], &crc, name.as_bytes()].concat())
}

pub fn unix_time(seconds: i64) -> Vec<u8> {
    field(
        0x5455,
        &[&[1][..], &(seconds as u32).to_le_bytes()].concat(),
    )
}

pub fn ntfs_time(ticks: u64) -> Vec<u8> {
    let stamp = ticks.to_le_bytes();
    let head = [0, 0, 0, 0, 1, 0, 24, 0];
    field(0x000a, &[&head[..], &stamp, &stamp, &stamp].concat())
}

pub fn filetime(seconds: i64) -> u64 {
    (seconds + 11_644_473_600) as u64 * 10_000_000
}

fn dos_member(name: &[u8], extra: Vec<u8>) -> Member {
    Member {
        host: DOS_HOST,
        external: 0,
        extra,
        ..Member::stored(name, b"x")
    }
}

fn as_tar(members: Vec<Member>, dos_date: u16) -> Vec<Listed> {
    let mut bytes = RawZip::with(members).build();
    for at in find_all(&bytes, CENTRAL) {
        bytes[at + 14..at + 16].copy_from_slice(&dos_date.to_le_bytes());
    }
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("out.tar");
    let options = ArchiveOptions::default();
    convert(&input, &output, ArchiveFormat::Tar, &options).unwrap();
    list(&output)
}

fn names(members: Vec<Member>) -> Vec<Vec<u8>> {
    as_tar(members, 0x21)
        .into_iter()
        .map(|item| item.entry.name)
        .collect()
}

fn time(extra: Vec<u8>, dos_date: u16) -> Timestamp {
    as_tar(vec![dos_member(b"a.txt", extra)], dos_date)[0]
        .entry
        .modified
        .unwrap()
}

fn whole(seconds: i64) -> Timestamp {
    Timestamp { seconds, nanos: 0 }
}

#[test]
fn the_unicode_path_field_names_the_entry() {
    let member = |stored: &[u8], name| dos_member(stored, unicode_path(1, stored, name));
    assert_eq!(
        names(vec![
            member(b"????.txt", "ابجد.txt"),
            member(b"????.txt", "هوزح.txt"),
            member(b"caf\x82.txt", "café.txt"),
        ]),
        ["ابجد.txt", "هوزح.txt", "café.txt"].map(|name| name.as_bytes().to_vec())
    );
}

#[test]
fn a_unicode_path_field_that_does_not_fit_the_entry_is_ignored() {
    let not_utf8 = [&[1][..], &crc32(b"c.txt").to_le_bytes(), b"\xff"].concat();
    assert_eq!(
        names(vec![
            dos_member(b"a.txt", unicode_path(1, b"old.txt", "é.txt")),
            dos_member(b"b.txt", unicode_path(2, b"b.txt", "é.txt")),
            dos_member(b"c.txt", field(0x7075, &not_utf8)),
            dos_member(b"d.txt", field(0x7075, &[1, 0])),
        ]),
        [b"a.txt", b"b.txt", b"c.txt", b"d.txt"].map(|name| name.to_vec())
    );
}

#[test]
fn a_backslash_byte_inside_a_two_byte_character_stays() {
    let kept: [&[u8]; 5] = [
        b"\x95\x5c.txt",
        b"\x83\x5c\x83\x74\x83\x67.txt",
        b"\xb1\x83\x5c.txt",
        b"\xb1\x5c.txt",
        b"dir/\x95\x5c.txt",
    ];
    let members = kept.iter().map(|name| dos_member(name, Vec::new()));
    assert_eq!(names(members.collect()), kept);
}

#[test]
fn a_file_whose_name_ends_in_such_a_character_is_not_a_folder() {
    let listed = as_tar(vec![dos_member(b"\x95\x5c", Vec::new())], 0x21);
    assert_eq!(listed[0].entry.kind, EntryKind::File);
    assert_eq!(listed[0].body, b"x");
}

#[test]
fn a_clear_backslash_separator_in_a_code_page_name_still_separates() {
    let stored: [&[u8]; 4] = [
        b"\x95\x5c\x5cb.txt",
        b"\x83\x83\x5cb.txt",
        b"caf\x82s\x5cb.txt",
        "caf\u{e9}\\b.txt".as_bytes(),
    ];
    let expected: [&[u8]; 4] = [
        b"\x95\x5c/b.txt",
        b"\x83\x83/b.txt",
        b"caf\x82s/b.txt",
        "caf\u{e9}/b.txt".as_bytes(),
    ];
    let members = stored.iter().map(|name| dos_member(name, Vec::new()));
    assert_eq!(names(members.collect()), expected);
}

#[test]
fn a_unix_time_after_january_2038_is_read_with_the_dos_date() {
    assert_eq!(time(unix_time(JUNE_2050), DOS_JUNE_2050), whole(JUNE_2050));
}

#[test]
fn a_unix_time_before_1970_stays_before_1970() {
    assert_eq!(time(unix_time(-86_400), 0x21), whole(-86_400));
}

#[test]
fn the_ntfs_time_is_used_instead_of_the_dos_time() {
    assert_eq!(
        time(ntfs_time(filetime(JUNE_2024) + 1_234_567), DOS_JUNE_2024),
        Timestamp {
            seconds: JUNE_2024,
            nanos: 123_456_700
        }
    );
}

#[test]
fn the_unix_time_is_used_before_the_ntfs_time_in_either_order() {
    let (unix, ntfs) = (unix_time(JUNE_2024), ntfs_time(filetime(JUNE_2024 + 60)));
    for extra in [[&unix[..], &ntfs].concat(), [&ntfs[..], &unix].concat()] {
        assert_eq!(time(extra, DOS_JUNE_2024), whole(JUNE_2024));
    }
}

#[test]
fn an_ntfs_field_without_a_time_leaves_the_dos_time() {
    let midnight = JUNE_2024 - 36_000;
    for extra in [ntfs_time(0), field(0x000a, &[0; 6]), field(0x000a, &[])] {
        assert_eq!(time(extra, DOS_JUNE_2024), whole(midnight));
    }
}
