use iqleb_core::archive::{ArchiveFormat, ArchiveOptions};

use super::raw::{Member, RawZip};
use super::support::{convert, find_all, list, Failure, Listed, CENTRAL, EOCD};

fn marked(marker: &[u8; 4], disk: u16) -> Vec<u8> {
    let mut archive = RawZip::with(vec![
        Member::stored(b"a.txt", b"one"),
        Member::deflated(b"b.txt", b"two"),
    ]);
    archive.disk = disk;
    let mut bytes = [&marker[..], &archive.build()].concat();
    let mut offsets = vec![find_all(&bytes, EOCD)[0] + 16];
    offsets.extend(find_all(&bytes, CENTRAL).iter().map(|at| at + 42));
    for at in offsets {
        let offset = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) + 4;
        bytes[at..at + 4].copy_from_slice(&offset.to_le_bytes());
    }
    bytes
}

fn as_tar(bytes: &[u8]) -> Result<Vec<Listed>, Failure> {
    let dir = tempfile::tempdir().unwrap();
    let (input, output) = (dir.path().join("in.zip"), dir.path().join("out.tar"));
    std::fs::write(&input, bytes).unwrap();
    let options = ArchiveOptions::default();
    convert(&input, &output, ArchiveFormat::Tar, &options).map(|_| list(&output))
}

#[test]
fn a_complete_archive_behind_a_split_marker_is_read() {
    for marker in [b"PK00", b"PK\x07\x08"] {
        let listed = as_tar(&marked(marker, 0)).unwrap();
        let bodies = listed.into_iter().map(|item| item.body);
        assert_eq!(bodies.collect::<Vec<_>>(), [b"one", b"two"]);
    }
}

#[test]
fn a_part_of_a_split_set_refuses_as_one() {
    let mut first = marked(b"PK\x07\x08", 0);
    first.truncate(find_all(&first, CENTRAL)[0]);
    for bytes in [first, marked(b"PK\x07\x08", 1), marked(b"PK00", 1)] {
        assert_eq!(as_tar(&bytes).unwrap_err().kind, "archive-multi-volume");
    }
}
