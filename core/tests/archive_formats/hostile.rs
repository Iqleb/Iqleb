use std::io::Cursor;

use iqleb_core::archive::{ArchiveFormat, Entry, EntryKind, EntryWriter, ReadError, ZipWriter};

use super::support::{converted, list, read_all, reseal, Header, Tar};

fn write(dir: &std::path::Path, name: &str, bytes: Vec<u8>) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn extended_attributes_beyond_64_kib_refuse() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.pax(&[("SCHILY.xattr.user.big", &vec![b'x'; 70 * 1024])]);
    tar.bytes[156] = b'g';
    reseal(&mut tar.bytes[..512]);
    tar.file("a", b"a");
    let path = write(dir.path(), "xattrs.tar", tar.finish());
    let error = read_all(&path, ArchiveFormat::Tar).unwrap_err();
    assert!(matches!(error, ReadError::Damaged(_)), "{error}");
}

#[test]
fn a_pax_size_beyond_i64_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.pax(&[("size", u64::MAX.to_string().as_bytes())])
        .entry("dir", b'5', "")
        .file("after", b"x");
    let path = write(dir.path(), "size.tar", tar.finish());
    let error = read_all(&path, ArchiveFormat::Tar).unwrap_err();
    assert!(matches!(error, ReadError::Damaged(_)), "{error}");
}

#[test]
fn the_earliest_base_256_time_is_written_readably() {
    let dir = tempfile::tempdir().unwrap();
    let mut block = Header::new(b"old", b'0', 1).block();
    block[136..148].fill(0);
    block[136..140].fill(0xff);
    block[140] = 0x80;
    reseal(&mut block);
    let mut bytes = block.to_vec();
    bytes.push(b'o');
    bytes.resize(1024 + 1024, 0);
    let path = write(dir.path(), "old.tar", bytes);
    let output = dir.path().join("out.tgz");
    converted(&path, &output, ArchiveFormat::TarGz);
    assert_eq!(list(&output)[0].body, b"o");
}

#[test]
fn entries_near_four_gib_reserve_zip64_room_for_deflate_overhead() {
    let mut writer = ZipWriter::new();
    let mut sink = Cursor::new(Vec::new());
    writer.begin(&mut sink, Some(6)).unwrap();
    writer
        .start_entry(&mut sink, &Entry::new("near", EntryKind::File, 0xffe0_0000))
        .unwrap();
    let local = sink.get_ref();
    assert_eq!(u16::from_le_bytes([local[4], local[5]]), 45);
}

#[test]
fn a_link_target_longer_than_zip_reads_is_refused_on_write() {
    let mut writer = ZipWriter::new();
    let mut sink = Cursor::new(Vec::new());
    writer.begin(&mut sink, None).unwrap();
    let entry = Entry::new(
        "link",
        EntryKind::Symlink {
            target: vec![b't'; 5000],
        },
        0,
    );
    assert!(writer.start_entry(&mut sink, &entry).is_err());
}
