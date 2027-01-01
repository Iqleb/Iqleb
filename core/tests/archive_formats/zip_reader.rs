use std::io::Write;

use iqleb_core::archive::{
    detect, open_reader, ArchiveFormat, ArchiveOptions, EntryKind, EntryReader, ReadError,
};
use zip::CompressionMethod;

use super::support::{
    convert_as, converted, find_all, list, patch, read_all, sample_zip, zip_options, CENTRAL, EOCD,
    LOCAL,
};

fn one_file_zip(path: &std::path::Path, name: &str, body: &[u8], method: CompressionMethod) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    zip.start_file(name, zip_options(method)).unwrap();
    zip.write_all(body).unwrap();
    zip.finish().unwrap();
}

#[test]
fn data_descriptors_from_a_streaming_writer_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stream.zip");
    let mut zip = zip::ZipWriter::new_stream(std::fs::File::create(&path).unwrap());
    zip.start_file("a.txt", zip_options(CompressionMethod::Deflated))
        .unwrap();
    zip.write_all(&b"streamed ".repeat(1000)).unwrap();
    zip.finish().unwrap();
    let listed = list(&path);
    assert_eq!(listed[0].body, b"streamed ".repeat(1000));
}

#[test]
fn zip64_records_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("zip64.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file(
        "big.txt",
        zip_options(CompressionMethod::Deflated).large_file(true),
    )
    .unwrap();
    zip.write_all(b"zip64 body").unwrap();
    zip.finish().unwrap();
    let listed = list(&path);
    assert_eq!(listed[0].body, b"zip64 body");
}

#[test]
fn names_are_carried_byte_for_byte_including_cp437_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cp437.zip");
    one_file_zip(&path, "na\u{ef}ve.txt", b"x", CompressionMethod::Stored);
    patch(&path, |bytes| {
        for at in find_all(bytes, "na\u{ef}ve".as_bytes()) {
            bytes.splice(at..at + 6, b"na\x8bve!".iter().copied());
        }
        for header in find_all(bytes, CENTRAL) {
            bytes[header + 9] &= !0x08;
        }
        for header in find_all(bytes, LOCAL) {
            bytes[header + 7] &= !0x08;
        }
    });
    let output = dir.path().join("out.tar");
    converted(&path, &output, ArchiveFormat::Tar);
    assert_eq!(list(&output)[0].entry.name, b"na\x8bve!.txt");
}

#[test]
fn windows_tools_backslash_separators_become_slashes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("windows.zip");
    one_file_zip(&path, "dir\\file.txt", b"w", CompressionMethod::Deflated);
    patch(&path, |bytes| {
        for header in find_all(bytes, CENTRAL) {
            bytes[header + 5] = 10;
        }
    });
    let listed = list(&path);
    assert!(listed[0].entry.backslash_separators);
    assert_eq!(listed[0].entry.mode, None);
    let output = dir.path().join("out.tar");
    converted(&path, &output, ArchiveFormat::Tar);
    assert_eq!(list(&output)[0].entry.name, b"dir/file.txt");
}

#[test]
fn a_corrupted_body_fails_its_crc() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("crc.zip");
    one_file_zip(&path, "a.txt", b"original body", CompressionMethod::Stored);
    patch(&path, |bytes| {
        let at = find_all(bytes, b"original")[0];
        bytes[at] = b'O';
    });
    let error = read_all(&path, ArchiveFormat::Zip).unwrap_err();
    assert!(error.to_string().contains("CRC-32"), "{error}");
}

#[test]
fn an_unsupported_method_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bzip2.zip");
    one_file_zip(&path, "a.txt", b"abc", CompressionMethod::Stored);
    patch(&path, |bytes| {
        for at in find_all(bytes, LOCAL) {
            bytes[at + 8] = 12;
        }
        for at in find_all(bytes, CENTRAL) {
            bytes[at + 10] = 12;
        }
    });
    let error = read_all(&path, ArchiveFormat::Zip).unwrap_err();
    assert!(matches!(error, ReadError::Unsupported(_)));
    assert!(error.to_string().contains("bzip2"), "{error}");
}

#[test]
fn a_self_extracting_stub_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("setup.zip");
    sample_zip(&path);
    patch(&path, |bytes| {
        let mut stub = b"MZ".to_vec();
        stub.resize(4096, 0);
        bytes.splice(0..0, stub);
    });
    assert_eq!(detect(&path).unwrap(), None);
    let failure = convert_as(
        &path,
        ArchiveFormat::Zip,
        &dir.path().join("out.tar"),
        ArchiveFormat::Tar,
        &ArchiveOptions::default(),
    )
    .unwrap_err();
    assert_eq!(failure.kind, "archive-self-extracting");
}

#[test]
fn a_file_without_an_end_record_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cut.zip");
    sample_zip(&path);
    patch(&path, |bytes| {
        let at = find_all(bytes, CENTRAL)[0];
        bytes.truncate(at);
    });
    let error = read_all(&path, ArchiveFormat::Zip).unwrap_err();
    assert!(matches!(error, ReadError::Damaged(_)), "{error}");
}

#[test]
fn directories_and_symlinks_are_told_apart_from_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kinds.zip");
    sample_zip(&path);
    let listed = list(&path);
    assert!(matches!(listed[0].entry.kind, EntryKind::Directory));
    assert!(matches!(listed[1].entry.kind, EntryKind::File));
    assert_eq!(listed[1].entry.method, "deflate");
    assert_eq!(listed[2].entry.method, "stored");
    assert!(matches!(listed[6].entry.kind, EntryKind::Symlink { .. }));
}

#[test]
fn central_sizes_in_the_zip64_extra_field_are_read() {
    let dir = tempfile::tempdir().unwrap();
    let body = b"sizes live in the zip64 extra";
    let mut crc = flate2::Crc::new();
    crc.update(body);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(LOCAL);
    bytes.extend_from_slice(&[45, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
    bytes.extend_from_slice(&crc.sum().to_le_bytes());
    bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&0_u16.to_le_bytes());
    bytes.push(b'a');
    bytes.extend_from_slice(body);
    let start = bytes.len() as u32;
    bytes.extend_from_slice(CENTRAL);
    bytes.extend_from_slice(&[45, 3, 45, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
    bytes.extend_from_slice(&crc.sum().to_le_bytes());
    bytes.extend_from_slice(&[0xff; 8]);
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&20_u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 6]);
    bytes.extend_from_slice(&((0o100644_u32) << 16).to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    bytes.push(b'a');
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(&(body.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&(body.len() as u64).to_le_bytes());
    let size = bytes.len() as u32 - start;
    bytes.extend_from_slice(EOCD);
    bytes.extend_from_slice(&[0, 0, 0, 0, 1, 0, 1, 0]);
    bytes.extend_from_slice(&size.to_le_bytes());
    bytes.extend_from_slice(&start.to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    let path = dir.path().join("wide.zip");
    std::fs::write(&path, bytes).unwrap();
    let listed = list(&path);
    assert_eq!(listed[0].entry.size, body.len() as u64);
    assert_eq!(listed[0].body, body);
}

fn fifo_mode_zip(path: &std::path::Path, body: &[u8]) {
    one_file_zip(path, "-", body, CompressionMethod::Deflated);
    patch(path, |bytes| {
        let at = find_all(bytes, CENTRAL)[0];
        bytes[at + 5] = 3;
        bytes[at + 38..at + 42].copy_from_slice(&(0o010600u32 << 16).to_le_bytes());
    });
}

#[test]
fn an_empty_entry_with_fifo_mode_bits_stays_a_special_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pipe.zip");
    fifo_mode_zip(&path, b"");
    assert!(matches!(list(&path)[0].entry.kind, EntryKind::Special(_)));
}

#[test]
fn an_entry_with_a_body_and_fifo_mode_bits_is_kept_as_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dump.zip");
    let body = b"1\n2\n3\n".repeat(100);
    fifo_mode_zip(&path, &body);
    assert!(matches!(list(&path)[0].entry.kind, EntryKind::File));
    let reader = open_reader(ArchiveFormat::Zip, &path).unwrap();
    assert_eq!(reader.container().declared_bytes, Some(body.len() as u64));
    let output = dir.path().join("dump.tar");
    converted(&path, &output, ArchiveFormat::Tar);
    let listed = list(&output);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].body, body);
}

#[test]
fn the_declared_size_of_a_zip_leaves_out_the_target_of_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.zip");
    sample_zip(&path);
    let reader = open_reader(ArchiveFormat::Zip, &path).unwrap();
    assert_eq!(reader.container().declared_bytes, Some(7000 + 256 + 3 + 3));
}
