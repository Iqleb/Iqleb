use iqleb_core::archive::{ArchiveFormat, EntryKind, Owner, ReadError, Timestamp};

use super::support::{list, names, read_all, Header, Listed, Tar};

type Records<'a> = &'a [(&'a str, &'a [u8])];

const VALUES: Records = &[
    ("path", b"other"),
    ("linkpath", b"other-target"),
    ("size", b"9"),
    ("uid", b"7"),
    ("gid", b"8"),
    ("mtime", b"5"),
];
const EMPTY: Records = &[
    ("path", b""),
    ("linkpath", b""),
    ("size", b""),
    ("uid", b""),
    ("gid", b""),
    ("mtime", b""),
];

pub(super) fn global(tar: &mut Tar, records: Records) {
    let at = tar.bytes.len();
    tar.pax(records);
    tar.bytes[at + 156] = b'g';
    let header: &mut [u8; 512] = (&mut tar.bytes[at..at + 512]).try_into().unwrap();
    super::tar_reader::reseal(header);
}

fn read(tar: &mut Tar) -> Vec<Listed> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.tar");
    std::fs::write(&path, tar.finish()).unwrap();
    list(&path)
}

fn assert_own_fields(item: &Listed) {
    assert_eq!(item.entry.name, b"own");
    assert_eq!(item.body, b"body");
    assert_eq!(
        item.entry.owner,
        Some(Owner {
            uid: 1000,
            gid: 100
        })
    );
    assert_eq!(
        item.entry.modified,
        Some(Timestamp {
            seconds: 1_600_000_000,
            nanos: 0
        })
    );
}

#[test]
fn an_empty_record_falls_back_to_the_entry_header() {
    let mut tar = Tar::default();
    tar.pax(EMPTY).file("own", b"body");
    assert_own_fields(&read(&mut tar)[0]);
}

#[test]
fn an_empty_record_deletes_the_value_of_the_global_header() {
    let mut tar = Tar::default();
    global(&mut tar, VALUES);
    tar.pax(EMPTY).file("own", b"body");
    assert_own_fields(&read(&mut tar)[0]);
}

#[test]
fn an_empty_record_in_a_global_header_is_no_value() {
    let mut tar = Tar::default();
    global(&mut tar, VALUES);
    global(&mut tar, EMPTY);
    tar.file("own", b"body");
    assert_own_fields(&read(&mut tar)[0]);
}

#[test]
fn an_empty_record_deletes_an_earlier_value_and_a_later_one_counts() {
    let mut tar = Tar::default();
    tar.pax(&[("path", b"early"), ("path", b"")])
        .file("own", b"body")
        .pax(&[("path", b""), ("path", b"late")])
        .file("ignored", b"body");
    assert_eq!(names(&read(&mut tar)), ["own", "late"]);
}

#[test]
fn an_empty_link_path_keeps_the_target_of_the_header() {
    let mut tar = Tar::default();
    tar.pax(&[("linkpath", b"")]).raw(
        Header {
            link: b"target",
            ..Header::new(b"link", b'2', 0)
        },
        b"",
    );
    assert_eq!(
        read(&mut tar)[0].entry.kind,
        EntryKind::Symlink {
            target: b"target".to_vec()
        }
    );
}

#[test]
fn only_the_last_of_several_extended_headers_applies() {
    let mut tar = Tar::default();
    tar.pax(&[("path", b"first"), ("uid", b"7")])
        .pax(&[("gid", b"8")])
        .file("own", b"body");
    let listed = read(&mut tar);
    assert_eq!(listed[0].entry.name, b"own");
    assert_eq!(listed[0].entry.owner, Some(Owner { uid: 1000, gid: 8 }));
}

#[test]
fn a_global_header_still_applies_to_the_fields_the_entry_leaves_out() {
    let mut tar = Tar::default();
    global(&mut tar, &[("uid", b"7"), ("gid", b"8")]);
    tar.pax(&[("gid", b"9")]).file("own", b"body");
    assert_eq!(
        read(&mut tar)[0].entry.owner,
        Some(Owner { uid: 7, gid: 9 })
    );
}

#[test]
fn a_malformed_extended_header_that_does_not_apply_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.pax(&[("size", b"x")])
        .pax(&[("path", b"own")])
        .file("own", b"body");
    let path = dir.path().join("a.tar");
    std::fs::write(&path, tar.finish()).unwrap();
    assert!(matches!(
        read_all(&path, ArchiveFormat::Tar),
        Err(ReadError::Damaged(_))
    ));
}
