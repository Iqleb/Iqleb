use iqleb_core::archive::{
    ArchiveFormat, ArchiveNote, ArchiveOptions, EntryKind, Owner, ReadError, Timestamp,
};

use super::support::{convert, gzip, list, read_all, Header, Tar};

fn write(dir: &std::path::Path, name: &str, bytes: Vec<u8>) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn ustar_prefix_gnu_long_names_and_pax_paths_are_joined() {
    let dir = tempfile::tempdir().unwrap();
    let long = format!("{}/file.txt", "d".repeat(150));
    let mut block = Header::new(b"file.txt", b'0', 1).block();
    block[345..348].copy_from_slice(b"pre");
    reseal(&mut block);
    let mut tar = Tar::default();
    tar.bytes.extend_from_slice(&block);
    tar.bytes.extend_from_slice(b"p");
    tar.bytes.extend(std::iter::repeat_n(0, 511));
    tar.gnu_long(b'L', long.as_bytes())
        .file("ignored", b"g")
        .pax(&[("path", "pax/\u{e9}t\u{e9}.txt".as_bytes())])
        .file("ignored-too", b"x");
    let path = write(dir.path(), "names.tar", tar.finish());
    let listed = list(&path);
    assert_eq!(listed[0].entry.name, b"pre/file.txt");
    assert_eq!(listed[1].entry.name, long.as_bytes());
    assert_eq!(listed[2].entry.name, "pax/\u{e9}t\u{e9}.txt".as_bytes());
}

#[test]
fn attributes_from_several_headers_share_one_limit() {
    let dir = tempfile::tempdir().unwrap();
    let records: Vec<(&str, &[u8])> = vec![("SCHILY.xattr.", b""); 40_000];
    let mut tar = Tar::default();
    tar.pax(&records).file("a", b"a");
    let path = write(dir.path(), "one.tar", tar.finish());
    assert_eq!(list(&path)[0].entry.xattrs.len(), 40_000);
    let mut tar = Tar::default();
    super::tar_empty_records::global(&mut tar, &records);
    tar.pax(&records).file("a", b"a");
    let path = write(dir.path(), "two.tar", tar.finish());
    let error = read_all(&path, ArchiveFormat::Tar).unwrap_err();
    assert!(error.to_string().contains("extended attributes"), "{error}");
}

#[test]
fn pax_times_owners_and_xattrs_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.pax(&[
        ("mtime", b"1600000000.123456789"),
        ("uid", b"4000000"),
        ("SCHILY.xattr.user.tag", b"blue"),
    ])
    .file("a", b"a");
    let path = write(dir.path(), "pax.tar", tar.finish());
    let entry = &list(&path)[0].entry;
    assert_eq!(
        entry.modified,
        Some(Timestamp {
            seconds: 1_600_000_000,
            nanos: 123_456_789
        })
    );
    assert_eq!(
        entry.owner,
        Some(Owner {
            uid: 4_000_000,
            gid: 100
        })
    );
    assert_eq!(entry.xattrs, [(b"user.tag".to_vec(), b"blue".to_vec())]);
}

#[test]
fn negative_fractional_pax_times_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.pax(&[("mtime", b"-1.5")]).file("old", b"o");
    let path = write(dir.path(), "old.tar", tar.finish());
    let output = dir.path().join("out.tar.gz");
    convert(
        &path,
        &output,
        ArchiveFormat::TarGz,
        &ArchiveOptions::default(),
    )
    .unwrap();
    assert_eq!(
        list(&output)[0].entry.modified,
        Some(Timestamp {
            seconds: -2,
            nanos: 500_000_000
        })
    );
}

#[test]
fn hard_links_are_copied_and_special_files_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("data.bin", b"payload")
        .entry("copy.bin", b'1', "data.bin")
        .entry("pipe", b'6', "")
        .entry("dir", b'5', "");
    for (name, gz) in [("links.tar", false), ("links.tar.gz", true)] {
        let bytes = tar_bytes(&tar, gz);
        let path = write(dir.path(), name, bytes);
        let output = dir.path().join(format!("{name}.zip"));
        let report = convert(
            &path,
            &output,
            ArchiveFormat::Zip,
            &ArchiveOptions::default(),
        )
        .unwrap();
        let listed = list(&output);
        assert_eq!(listed[1].entry.name, b"copy.bin");
        assert_eq!(listed[1].body, b"payload");
        assert!(matches!(listed[2].entry.kind, EntryKind::Directory));
        assert!(report
            .notes
            .contains(&ArchiveNote::SpecialDropped { count: 1 }));
        assert!(report
            .notes
            .contains(&ArchiveNote::HardlinksCopied { count: 1 }));
    }
}

fn tar_bytes(tar: &Tar, gz: bool) -> Vec<u8> {
    let mut bytes = tar.bytes.clone();
    bytes.extend(std::iter::repeat_n(0, 1024));
    if gz {
        gzip(&bytes)
    } else {
        bytes
    }
}

#[test]
fn a_hard_link_to_a_hard_link_copies_the_first_body() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("file", b"body")
        .entry("first", b'1', "file")
        .entry("second", b'1', "first");
    for (name, gz) in [("chain.tar", false), ("chain.tar.gz", true)] {
        let path = write(dir.path(), name, tar_bytes(&tar, gz));
        let output = dir.path().join(format!("{name}.zip"));
        let report = convert(
            &path,
            &output,
            ArchiveFormat::Zip,
            &ArchiveOptions::default(),
        )
        .unwrap();
        let listed = list(&output);
        assert_eq!(listed.len(), 3, "{name}");
        for item in &listed {
            assert_eq!(item.body, b"body", "{name}");
        }
        assert!(report
            .notes
            .contains(&ArchiveNote::HardlinksCopied { count: 2 }));
    }
}

#[test]
fn sparse_entries_refuse_as_unsupported() {
    let dir = tempfile::tempdir().unwrap();
    let mut gnu = Tar::default();
    gnu.raw(Header::new(b"sparse", b'S', 0), &[]);
    let mut pax = Tar::default();
    pax.pax(&[("GNU.sparse.major", b"1")]).file("sparse", b"");
    for (name, mut tar) in [("gnu.tar", gnu), ("pax.tar", pax)] {
        let path = write(dir.path(), name, tar.finish());
        let error = read_all(&path, ArchiveFormat::Tar).unwrap_err();
        assert!(matches!(error, ReadError::Unsupported(_)), "{error}");
        assert!(error.to_string().contains("sparse"), "{error}");
    }
}

#[test]
fn a_bad_checksum_and_a_cut_body_are_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("a", &[7; 2000]);
    let mut bytes = tar.finish();
    bytes[0] = b'b';
    let path = write(dir.path(), "checksum.tar", bytes);
    assert!(matches!(
        read_all(&path, ArchiveFormat::Tar),
        Err(ReadError::Damaged(_))
    ));
    let mut tar = Tar::default();
    tar.file("a", &[7; 2000]);
    let mut bytes = tar.finish();
    bytes.truncate(1024);
    for (name, bytes, format) in [
        ("cut.tar", bytes.clone(), ArchiveFormat::Tar),
        ("cut.tar.gz", gzip(&bytes), ArchiveFormat::TarGz),
    ] {
        let path = write(dir.path(), name, bytes);
        let error = read_all(&path, format).unwrap_err();
        assert!(matches!(error, ReadError::Damaged(_)), "{error}");
    }
}

#[test]
fn base_256_sizes_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut block = Header::new(b"big", b'0', 0).block();
    block[124..136].fill(0);
    block[124] = 0x80;
    block[135] = 3;
    reseal(&mut block);
    let mut bytes = block.to_vec();
    bytes.extend_from_slice(b"abc");
    bytes.extend(std::iter::repeat_n(0, 509 + 1024));
    let path = write(dir.path(), "base256.tar", bytes);
    assert_eq!(list(&path)[0].body, b"abc");
}

#[test]
fn the_entry_after_a_link_device_or_folder_with_a_size_is_read() {
    let dir = tempfile::tempdir().unwrap();
    for flag in *b"123456" {
        let mut tar = Tar::default();
        tar.file("target", b"body");
        let mut header = Header::new(b"special", flag, 512);
        header.link = b"target";
        tar.raw(header, &[]).file("next", b"next");
        let path = write(dir.path(), "sizes.tar", tar.finish());
        let listed = list(&path);
        let last = listed.last().unwrap();
        assert_eq!(last.entry.name, b"next", "{}", char::from(flag));
        assert_eq!(last.body, b"next", "{}", char::from(flag));
    }
}

#[test]
fn the_body_of_a_pax_hard_link_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("target", b"body").pax(&[("mtime", b"1600000000")]);
    let mut header = Header::new(b"link", b'1', 4);
    header.link = b"target";
    tar.raw(header, b"body").file("next", b"next");
    let path = write(dir.path(), "pax-link.tar", tar.finish());
    let listed = list(&path);
    assert_eq!(listed.len(), 3);
    assert_eq!(listed[2].entry.name, b"next");
}

#[test]
fn concatenated_gzip_members_are_one_stream() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("a", b"first").file("b", b"second");
    let bytes = tar.finish();
    let mut joined = gzip(&bytes[..1024]);
    joined.extend(gzip(&bytes[1024..]));
    let path = write(dir.path(), "members.tgz", joined);
    let listed = list(&path);
    assert_eq!(listed[1].body, b"second");
}

pub fn reseal(block: &mut [u8; 512]) {
    block[148..156].fill(b' ');
    let sum: u64 = block.iter().map(|byte| u64::from(*byte)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
}

#[test]
fn an_old_style_entry_whose_name_ends_in_a_slash_is_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    for flag in [0, b'0'] {
        let mut tar = Tar::default();
        tar.entry("dir/", flag, "").file("dir/f.txt", b"hi");
        let path = write(dir.path(), "v7.tar", tar.finish());
        assert!(matches!(list(&path)[0].entry.kind, EntryKind::Directory));
        let output = dir.path().join("v7.7z");
        convert(
            &path,
            &output,
            ArchiveFormat::SevenZ,
            &ArchiveOptions::default(),
        )
        .unwrap();
        let folder = list(&output)
            .into_iter()
            .find(|item| item.entry.name.starts_with(b"dir") && item.entry.name != b"dir/f.txt")
            .unwrap();
        assert!(matches!(folder.entry.kind, EntryKind::Directory));
        std::fs::remove_file(output).unwrap();
    }
}
