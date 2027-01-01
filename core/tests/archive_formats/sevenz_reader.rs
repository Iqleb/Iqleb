use iqleb_core::archive::{open_reader, ArchiveFormat, EntryKind, EntryReader, Timestamp};

use super::sevenz_support::{
    expected, fixture, number, seal, Expect, FILETIME_NANOS, FILETIME_SECONDS, FIXTURES,
};
use super::support::{read_all, Listed};

pub fn tree(listed: &[Listed]) -> Vec<(String, Expect)> {
    let mut tree: Vec<(String, Expect)> = listed
        .iter()
        .map(|item| {
            let name = String::from_utf8(item.entry.name.clone()).unwrap();
            let kind = match &item.entry.kind {
                EntryKind::File => Expect::File(item.body.clone()),
                EntryKind::Directory => Expect::Directory,
                EntryKind::Symlink { target } => Expect::Link(Box::leak(
                    String::from_utf8(target.clone()).unwrap().into_boxed_str(),
                )),
                other => panic!("unexpected kind {other:?}"),
            };
            (name, kind)
        })
        .collect();
    tree.sort_by(|a, b| a.0.cmp(&b.0));
    tree
}

pub fn sorted_expected() -> Vec<(String, Expect)> {
    let mut want: Vec<(String, Expect)> = expected()
        .into_iter()
        .map(|(name, kind)| (name.to_string(), kind))
        .collect();
    want.sort_by(|a, b| a.0.cmp(&b.0));
    want
}

#[test]
fn every_fixture_lists_the_source_tree_with_identical_bodies() {
    for (name, _) in FIXTURES {
        let listed = read_all(&fixture(name), ArchiveFormat::SevenZ).unwrap();
        assert_eq!(tree(&listed), sorted_expected(), "{name}");
    }
}

#[test]
fn entries_name_the_coder_that_packed_them() {
    for (name, method) in FIXTURES {
        let listed = read_all(&fixture(name), ArchiveFormat::SevenZ).unwrap();
        let readme = listed
            .iter()
            .find(|item| item.entry.name == b"docs/readme.txt")
            .unwrap();
        assert_eq!(readme.entry.method, method, "{name}");
    }
}

#[test]
fn modification_times_keep_their_100_nanosecond_resolution() {
    let listed = read_all(&fixture("solid.7z"), ArchiveFormat::SevenZ).unwrap();
    assert!(!listed.is_empty());
    for item in &listed {
        assert_eq!(
            item.entry.modified,
            Some(Timestamp {
                seconds: FILETIME_SECONDS,
                nanos: FILETIME_NANOS
            }),
            "{}",
            String::from_utf8_lossy(&item.entry.name)
        );
    }
}

#[test]
fn unix_modes_are_read_from_the_attribute_extension() {
    let listed = read_all(&fixture("solid.7z"), ArchiveFormat::SevenZ).unwrap();
    let mode = |name: &str| {
        listed
            .iter()
            .find(|item| item.entry.name == name.as_bytes())
            .unwrap()
            .entry
            .mode
    };
    assert_eq!(mode("docs/readme.txt"), Some(0o640));
    assert_eq!(mode("bin/blob.bin"), Some(0o600));
    assert_eq!(mode("bin/prog.exe"), Some(0o755));
}

#[test]
fn the_container_declares_its_entries_and_unpacked_bytes() {
    let reader = open_reader(ArchiveFormat::SevenZ, &fixture("nonsolid.7z")).unwrap();
    let info = reader.container();
    assert_eq!(info.format, "7z");
    assert_eq!(info.declared_entries, Some(11));
    let bytes: u64 = expected()
        .iter()
        .map(|(_, kind)| match kind {
            Expect::File(body) => body.len() as u64,
            Expect::Link(target) => target.len() as u64,
            Expect::Directory => 0,
        })
        .sum();
    assert_eq!(info.declared_bytes, Some(bytes));
    assert!(!info.encrypted_headers && !info.multi_volume && !info.self_extracting);
}

#[test]
fn an_archive_without_entries_lists_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.7z");
    std::fs::write(&path, seal(&[], &[])).unwrap();
    assert!(read_all(&path, ArchiveFormat::SevenZ).unwrap().is_empty());
}

#[test]
fn a_header_with_only_empty_entries_lists_them() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dirs.7z");
    let mut header = vec![0x01, 0x05];
    number(&mut header, 2);
    header.extend_from_slice(&[0x0e, 1, 0b1100_0000, 0x0f, 1, 0b0100_0000]);
    let mut names = vec![0_u8];
    for name in ["d", "f"] {
        for unit in name.encode_utf16() {
            names.extend_from_slice(&unit.to_le_bytes());
        }
        names.extend_from_slice(&[0, 0]);
    }
    header.push(0x11);
    number(&mut header, names.len() as u64);
    header.extend_from_slice(&names);
    header.extend_from_slice(&[0x00, 0x00]);
    std::fs::write(&path, seal(&[], &header)).unwrap();
    let listed = read_all(&path, ArchiveFormat::SevenZ).unwrap();
    assert_eq!(listed[0].entry.kind, EntryKind::Directory);
    assert_eq!(listed[1].entry.kind, EntryKind::File);
    assert_eq!(listed[1].entry.size, 0);
}

#[test]
fn unread_bodies_of_a_solid_folder_are_skipped_without_corrupting_later_ones() {
    for name in ["solid.7z", "bcj.7z", "nonsolid.7z"] {
        let mut reader = open_reader(ArchiveFormat::SevenZ, &fixture(name)).unwrap();
        let mut index = 0;
        let mut read_back = Vec::new();
        while let Some(entry) = reader.next_entry().unwrap() {
            index += 1;
            if index % 2 == 0 || !entry.has_body() {
                continue;
            }
            let mut body = Vec::new();
            let mut buf = [0_u8; 700];
            loop {
                let read = reader.read_body(&mut buf).unwrap();
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&buf[..read]);
            }
            read_back.push((String::from_utf8(entry.name).unwrap(), body));
        }
        assert!(!read_back.is_empty());
        for (entry_name, body) in read_back {
            let want = expected()
                .into_iter()
                .find(|(candidate, _)| *candidate == entry_name)
                .unwrap();
            assert_eq!(want.1, Expect::File(body), "{name} {entry_name}");
        }
    }
}
