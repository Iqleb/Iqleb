use iqleb_core::archive::ArchiveFormat;

use super::raw::{Member, RawZip, DOS_HOST};
use super::support::{convert, find_all, level, list, patch, Tar, CENTRAL, LOCAL, MTIME};
use super::zip_extra_fields::{filetime, ntfs_time, unix_time};

const DOS_TIME: [u8; 4] = [0xe0, 0x7b, 0xef, 0x58];
const DOS_SECONDS: i64 = 1_721_057_460;
const UNIX_FIELD: [u8; 5] = [0x55, 0x54, 5, 0, 1];

fn repacked(extra: Vec<u8>) -> Vec<u8> {
    let member = Member {
        host: DOS_HOST,
        external: 0x20,
        extra,
        ..Member::stored(b"a.txt", b"x")
    };
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    std::fs::write(&input, RawZip::with(vec![member]).build()).unwrap();
    patch(&input, |bytes| {
        let at = find_all(bytes, CENTRAL)[0];
        bytes[at + 12..at + 16].copy_from_slice(&DOS_TIME);
    });
    let output = dir.path().join("out.zip");
    convert(&input, &output, ArchiveFormat::Zip, &level(9)).unwrap();
    assert_eq!(
        list(&output)[0].entry.modified,
        list(&input)[0].entry.modified
    );
    std::fs::read(&output).unwrap()
}

#[test]
fn a_time_from_only_a_dos_field_is_written_back_without_a_unix_time() {
    let bytes = repacked(Vec::new());
    assert!(find_all(&bytes, &UNIX_FIELD).is_empty());
    let (local, central) = (find_all(&bytes, LOCAL)[0], find_all(&bytes, CENTRAL)[0]);
    assert_eq!(bytes[local + 10..local + 14], DOS_TIME);
    assert_eq!(bytes[central + 12..central + 16], DOS_TIME);
}

#[test]
fn a_time_from_a_unix_or_ntfs_field_keeps_a_unix_time() {
    for extra in [unix_time(DOS_SECONDS), ntfs_time(filetime(DOS_SECONDS))] {
        let bytes = repacked(extra);
        assert_eq!(find_all(&bytes, &unix_time(DOS_SECONDS)).len(), 2);
    }
}

#[test]
fn a_time_from_a_tar_is_written_with_a_unix_time() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tar");
    std::fs::write(&input, Tar::default().file("a.txt", b"x").finish()).unwrap();
    let output = dir.path().join("out.zip");
    convert(&input, &output, ArchiveFormat::Zip, &level(6)).unwrap();
    let bytes = std::fs::read(&output).unwrap();
    assert_eq!(find_all(&bytes, &unix_time(MTIME)).len(), 2);
}
