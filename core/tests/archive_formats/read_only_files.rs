use std::path::Path;

use iqleb_core::archive::{ArchiveFormat, ArchiveOptions};

use super::raw::{Member, RawZip, DOS_HOST, UNIX_HOST};
use super::sevenz_support::{number, seal, Layout};
use super::support::{convert, find_all, level, list, CENTRAL};

const READ_ONLY_FILE: u32 = 0o100_444 << 16;
const WRITABLE_FILE: u32 = 0o100_644 << 16;
const FOLDER: u32 = 0o040_755 << 16 | 0x10;
const UNIX_EXTENSION: u32 = 0x8000;

fn dos_zip() -> Vec<u8> {
    let member = |name: &[u8], body: &[u8], external| Member {
        host: DOS_HOST,
        external,
        ..Member::stored(name, body)
    };
    RawZip::with(vec![
        member(b"ro.txt", b"x", 0x21),
        member(b"hidden.txt", b"y", 0x26),
        member(b"dir/", b"", 0x11),
    ])
    .build()
}

fn windows_sevenz() -> Vec<u8> {
    let layout = Layout {
        sizes: vec![1, 1],
        names: ["ro.txt", "hidden.txt", "dir"].map(String::from).to_vec(),
        empty_streams: vec![false, false, true],
        ..Layout::one_file(&[0], &[], b"xy".to_vec(), 2)
    };
    let mut header = layout.header();
    header.truncate(header.len() - 2);
    header.push(0x15);
    number(&mut header, 14);
    header.extend_from_slice(&[1, 0]);
    for attributes in [0x21_u32, 0x26, 0x11] {
        header.extend_from_slice(&attributes.to_le_bytes());
    }
    header.extend_from_slice(&[0, 0]);
    seal(&layout.packed, &header)
}

fn modes(path: &Path) -> Vec<Option<u32>> {
    list(path).iter().map(|item| item.entry.mode).collect()
}

fn external(bytes: &[u8]) -> Vec<u32> {
    find_all(bytes, CENTRAL)
        .into_iter()
        .map(|at| u32::from_le_bytes(bytes[at + 38..at + 42].try_into().unwrap()))
        .collect()
}

#[test]
fn a_read_only_windows_file_stays_read_only_in_zip_7z_and_tar() {
    for (name, source) in [("in.zip", dos_zip()), ("in.7z", windows_sevenz())] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join(name);
        std::fs::write(&input, source).unwrap();
        assert_eq!(modes(&input), [Some(0o444), None, None], "{name}");
        let repacked = |to, extension: &str| {
            let output = dir.path().join(format!("out.{extension}"));
            let options = ArchiveOptions {
                level: (to != ArchiveFormat::Tar).then_some(0),
                fail_on_loss: true,
            };
            let report = convert(&input, &output, to, &options).unwrap();
            assert_eq!(report.notes, [], "{name} to {extension}");
            assert_eq!(
                modes(&output),
                [Some(0o444), Some(0o644), Some(0o755)],
                "{name} to {extension}"
            );
            std::fs::read(&output).unwrap()
        };
        repacked(ArchiveFormat::Tar, "tar");
        assert_eq!(
            external(&repacked(ArchiveFormat::Zip, "zip")),
            [READ_ONLY_FILE | 0x01, WRITABLE_FILE, FOLDER],
            "{name}"
        );
        let attributes: Vec<u8> = [READ_ONLY_FILE | 0x21, WRITABLE_FILE | 0x20, FOLDER]
            .iter()
            .flat_map(|attributes| (attributes | UNIX_EXTENSION).to_le_bytes())
            .collect();
        let bytes = repacked(ArchiveFormat::SevenZ, "7z");
        assert_eq!(find_all(&bytes, &attributes).len(), 1, "{name}");
    }
}

#[test]
fn a_unix_mode_wins_and_only_files_get_the_read_only_attribute() {
    let member = |name: &[u8], body: &[u8], external| Member {
        host: UNIX_HOST,
        external,
        ..Member::stored(name, body)
    };
    let source = [
        (&b"a.txt"[..], &b"x"[..], WRITABLE_FILE | 0x01),
        (b"dir/", b"", 0o040_555 << 16 | 0x10),
        (b"link", b"a.txt", 0o120_555 << 16),
    ];
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    let members = source.map(|(name, body, external)| member(name, body, external));
    std::fs::write(&input, RawZip::with(members.to_vec()).build()).unwrap();
    let output = dir.path().join("out.zip");
    convert(&input, &output, ArchiveFormat::Zip, &level(9)).unwrap();
    assert_eq!(
        external(&std::fs::read(&output).unwrap()),
        [WRITABLE_FILE, source[1].2, source[2].2]
    );
}
