use std::path::Path;

use iqleb_core::archive::{
    open_reader, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveRequest,
    ReadError,
};
use iqleb_core::ConversionCancellation;

use super::raw::crc32;
use super::sevenz_support::{fixture, number, seal, Layout};
use super::support::{failure_of, read_all, Listed};

pub fn run_bounded(path: &Path) -> Result<(), String> {
    let output = path.with_file_name("bounded.zip");
    let mut reader =
        open_reader(ArchiveFormat::SevenZ, path).map_err(|error| format!("open: {error}"))?;
    let limits = ArchiveLimits {
        max_total_bytes: 1 << 24,
        max_entry_bytes: 1 << 24,
        memory_bytes: Some(256 << 20),
        ..ArchiveLimits::default()
    };
    let options = ArchiveOptions::default();
    let cancellation = ConversionCancellation::new();
    let request = ArchiveRequest::new(path, &output, &options, &limits, &cancellation);
    repack(
        &request,
        &mut reader,
        &mut writer(ArchiveFormat::Zip).unwrap(),
        |_| {},
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn read(bytes: &[u8]) -> Result<Vec<Listed>, ReadError> {
    let dir = tempfile::tempdir().unwrap();
    read_all(&write(dir.path(), "h.7z", bytes), ArchiveFormat::SevenZ)
}

fn reseal(bytes: &mut [u8]) {
    let header_crc = crc32(&bytes[header_range(bytes)]);
    bytes[28..32].copy_from_slice(&header_crc.to_le_bytes());
    let start_crc = crc32(&bytes[12..32]);
    bytes[8..12].copy_from_slice(&start_crc.to_le_bytes());
}

fn header_range(bytes: &[u8]) -> std::ops::Range<usize> {
    let offset = u64::from_le_bytes(bytes[12..20].try_into().unwrap()) as usize;
    let size = u64::from_le_bytes(bytes[20..28].try_into().unwrap()) as usize;
    32 + offset..32 + offset + size
}

#[test]
fn every_truncation_of_a_fixture_ends_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(fixture("solid.7z")).unwrap();
    for length in (0..bytes.len()).step_by(97).chain([bytes.len() - 1]) {
        let path = write(dir.path(), "cut.7z", &bytes[..length]);
        assert!(run_bounded(&path).is_err(), "length {length}");
    }
}

#[test]
fn every_flipped_start_header_byte_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = std::fs::read(fixture("solid.7z")).unwrap();
    for at in (0..32).filter(|at| *at != 7) {
        let mut damaged = bytes.clone();
        damaged[at] ^= 0x55;
        let path = write(dir.path(), "start.7z", &damaged);
        assert!(run_bounded(&path).is_err(), "byte {at}");
    }
}

#[test]
fn resealed_header_mutations_end_cleanly_within_limits() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["plain-header.7z", "nonsolid.7z", "bcj.7z", "lzma1.7z"] {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let range = header_range(&bytes);
        for at in range.clone() {
            for flip in [0xff_u8, 0x01, 0x80] {
                let mut damaged = bytes.clone();
                damaged[at] ^= flip;
                reseal(&mut damaged);
                let path = write(dir.path(), "mutant.7z", &damaged);
                let _ = run_bounded(&path);
            }
        }
    }
}

#[test]
fn a_flipped_packed_byte_fails_a_checksum_or_the_decoder() {
    let mut bytes = std::fs::read(fixture("copy.7z")).unwrap();
    let at = bytes
        .windows(14)
        .position(|window| window == b"hello 7z line\n")
        .unwrap();
    bytes[at] ^= 0xff;
    let error = read(&bytes).unwrap_err();
    assert!(
        matches!(&error, ReadError::Damaged(text) if text.contains("CRC-32")),
        "{error}"
    );
}

fn damaged(layout: &Layout) -> String {
    match read(&layout.build()) {
        Err(ReadError::Damaged(text)) | Err(ReadError::Unsupported(text)) => text,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_folder_count_larger_than_the_header_is_damaged() {
    let mut header = vec![0x01, 0x04, 0x07, 0x0b];
    number(&mut header, 1 << 40);
    assert!(matches!(
        read(&seal(&[], &header)),
        Err(ReadError::Damaged(_))
    ));
}

#[test]
fn a_malformed_section_list_is_damaged() {
    let layout = Layout::one_file(&[0], &[], vec![1; 4], 4);
    let header = layout.header();
    let once = [0x08, 0x0d, 0x01, 0x00];
    let at = header.windows(4).position(|bytes| bytes == once).unwrap();
    let mut twice = header.clone();
    twice.splice(at..at, once);
    assert_eq!(
        read(&seal(&layout.packed, &header)).unwrap()[0].body,
        [1; 4]
    );
    assert!(matches!(
        read(&seal(&layout.packed, &twice)),
        Err(ReadError::Damaged(message)) if message.contains("appears twice")
    ));
}

#[test]
fn a_file_count_above_the_entry_limit_refuses_without_listing() {
    let mut header = vec![0x01, 0x05];
    number(&mut header, 2_000_000);
    header.extend_from_slice(&[0x00, 0x00]);
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "h.7z", &seal(&[], &header));
    let error = failure_of(&path, &dir.path().join("o.zip"), ArchiveFormat::Zip);
    assert_eq!(error.kind, "archive-entry-limit");
}

#[test]
fn substream_sizes_beyond_the_folder_are_damaged() {
    let mut layout = Layout::one_file(&[0], &[], vec![0; 4], 4);
    layout.sizes = vec![9, 1];
    layout.names = vec!["a".to_string(), "b".to_string()];
    layout.empty_streams = vec![false, false];
    assert!(damaged(&layout).contains("exceed"));
}

#[test]
fn files_and_streams_that_disagree_are_damaged() {
    let mut layout = Layout::one_file(&[0], &[], vec![0; 4], 4);
    layout.names = vec!["a".to_string(), "b".to_string()];
    layout.empty_streams = vec![false, false];
    assert!(damaged(&layout).contains("do not match"));
}

#[test]
fn a_pack_stream_past_the_end_of_the_file_is_damaged() {
    let mut layout = Layout::one_file(&[0], &[], vec![0; 4], 4);
    let bytes = layout.build();
    layout.packed = vec![0; 4];
    let mut header = layout.header();
    let at = header
        .windows(2)
        .position(|pair| pair == [0x09, 0x04])
        .unwrap();
    header[at + 1] = 0x7f;
    assert!(matches!(
        read(&seal(&bytes[32..36], &header)),
        Err(ReadError::Damaged(_))
    ));
}

#[test]
fn a_name_without_an_end_is_damaged() {
    let layout = Layout::one_file(&[0], &[], vec![0; 4], 4);
    let mut header = layout.header();
    let end = header.len() - 4;
    header.drain(end - 2..end);
    assert!(read(&seal(&layout.packed, &header)).is_err());
}

#[test]
fn a_parent_directory_name_refuses_the_whole_archive() {
    let mut layout = Layout::one_file(&[0], &[], vec![7; 4], 4);
    layout.names = vec!["../evil".to_string()];
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "h.7z", &layout.build());
    let error = failure_of(&path, &dir.path().join("o.zip"), ArchiveFormat::Zip);
    assert_eq!(error.kind, "archive-name-parent");
}

#[test]
fn an_unpacked_size_beyond_every_ceiling_refuses_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let huge = Layout::one_file(&[0x21], &[24], vec![0; 4], 1 << 40);
    let path = write(dir.path(), "huge.7z", &huge.build());
    let error = failure_of(&path, &dir.path().join("o.zip"), ArchiveFormat::Zip);
    assert_eq!(error.kind, "archive-total-limit");
    let ratio = Layout::one_file(&[0x21], &[24], vec![0; 4], 10 << 30);
    let path = write(dir.path(), "ratio.7z", &ratio.build());
    let error = failure_of(&path, &dir.path().join("o.zip"), ArchiveFormat::Zip);
    assert_eq!(error.kind, "archive-entry-ratio");
}

#[test]
fn more_than_four_coders_are_refused() {
    let mut layout = Layout::one_file(&[0], &[], vec![0; 4], 4);
    layout.coders = vec![(vec![0], vec![]); 5];
    assert!(damaged(&layout).contains("coders"));
}

#[test]
fn invalid_coder_properties_are_damaged() {
    for (id, props) in [
        (vec![0x21], vec![41]),
        (vec![3, 1, 1], vec![225, 0, 0, 1, 0]),
    ] {
        let layout = Layout::one_file(&id, &props, vec![0; 4], 4);
        assert!(damaged(&layout).contains("properties"), "{id:?}");
    }
}

#[test]
fn a_header_that_encodes_itself_stops_at_the_nesting_limit() {
    let mut size = 1_u64;
    let encoded = loop {
        let mut header = vec![0x17, 0x06];
        number(&mut header, 0);
        number(&mut header, 1);
        header.push(0x09);
        number(&mut header, size);
        header.extend_from_slice(&[0x00, 0x07, 0x0b]);
        number(&mut header, 1);
        header.extend_from_slice(&[0x00, 0x01, 0x00, 0x0c]);
        number(&mut header, size);
        header.extend_from_slice(&[0x00, 0x00]);
        if header.len() as u64 == size {
            break header;
        }
        size = header.len() as u64;
    };
    let error = read(&seal(&encoded, &encoded)).unwrap_err();
    assert!(
        matches!(&error, ReadError::Damaged(text) if text.contains("nest")),
        "{error}"
    );
}

#[test]
fn a_header_larger_than_the_limit_is_refused_without_reading_it() {
    let mut bytes = seal(&[], &[]);
    bytes[20..28].copy_from_slice(&(1_u64 << 40).to_le_bytes());
    let start_crc = crc32(&bytes[12..32]);
    bytes[8..12].copy_from_slice(&start_crc.to_le_bytes());
    assert!(matches!(read(&bytes), Err(ReadError::Unsupported(_))));
}

#[test]
fn substream_sizes_that_fill_the_folder_exactly_are_accepted() {
    let mut layout = Layout::one_file(&[0], &[], vec![1, 2, 3, 4], 4);
    layout.sizes = vec![4, 0];
    layout.names = vec!["a".to_string(), "b".to_string()];
    layout.empty_streams = vec![false, false];
    let listed = read(&layout.build()).unwrap();
    assert_eq!(listed[0].body, [1, 2, 3, 4]);
    assert!(listed[1].body.is_empty());
}
