use iqleb_core::archive::{
    open_reader, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveOptions, ArchiveRequest,
    EntryReader, ReadError,
};
use iqleb_core::ConversionCancellation;

use super::sevenz_support::{fixture, lzma_props, Layout};
use super::support::{convert_as, read_all};

const GIGABYTE: u32 = 0x4000_0000;

fn copy_as(name: &str, target: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(target);
    std::fs::copy(fixture(name), &path).unwrap();
    (dir, path)
}

fn refusal(input: &std::path::Path) -> String {
    convert_as(
        input,
        ArchiveFormat::SevenZ,
        &input.with_file_name("out.zip"),
        ArchiveFormat::Zip,
        &ArchiveOptions::default(),
    )
    .unwrap_err()
    .kind
}

#[test]
fn encrypted_headers_refuse_by_name() {
    let (_dir, path) = copy_as("encrypted-headers.7z", "a.7z");
    assert_eq!(refusal(&path), "archive-encrypted-headers");
}

#[test]
fn encrypted_entries_refuse_by_name() {
    let (_dir, path) = copy_as("encrypted-entries.7z", "a.7z");
    assert_eq!(refusal(&path), "archive-encrypted");
}

#[test]
fn a_multi_volume_set_refuses_by_name() {
    let (_dir, path) = copy_as("solid.7z", "set.7z.001");
    assert_eq!(refusal(&path), "archive-multi-volume");
}

#[test]
fn a_self_extracting_stub_refuses_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"MZ".to_vec();
    bytes.extend_from_slice(&[0; 4096]);
    bytes.extend_from_slice(&std::fs::read(fixture("solid.7z")).unwrap());
    let path = dir.path().join("setup.7z");
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(refusal(&path), "archive-self-extracting");
}

#[test]
fn ppmd_is_refused_naming_the_coder() {
    let error = read_all(&fixture("ppmd.7z"), ArchiveFormat::SevenZ).unwrap_err();
    assert!(
        matches!(&error, ReadError::Unsupported(text) if text.contains("PPMd")),
        "{error}"
    );
}

#[test]
fn bcj2_is_refused_naming_the_coder() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bcj2.7z");
    let layout = Layout::one_file(&[3, 3, 1, 0x1b], &[], vec![0; 8], 8);
    std::fs::write(&path, layout.build()).unwrap();
    let error = open_reader(ArchiveFormat::SevenZ, &path).err().unwrap();
    assert!(
        matches!(&error, ReadError::Unsupported(text) if text.contains("BCJ2")),
        "{error}"
    );
}

#[test]
fn anti_items_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("anti.7z");
    let mut layout = Layout::one_file(&[0], &[], vec![1], 1);
    layout.names = vec!["a.txt".to_string(), "gone.txt".to_string()];
    layout.empty_streams = vec![false, true];
    layout.anti = vec![true];
    std::fs::write(&path, layout.build()).unwrap();
    let error = open_reader(ArchiveFormat::SevenZ, &path).err().unwrap();
    assert!(
        matches!(&error, ReadError::Unsupported(text) if text.contains("anti-items")),
        "{error}"
    );
}

#[test]
fn an_oversized_dictionary_is_charged_to_the_budget_before_decoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big-dictionary.7z");
    let layout = Layout::one_file(&[0x21], &[40], vec![0; 16], 4);
    std::fs::write(&path, layout.build()).unwrap();
    let mut reader = open_reader(ArchiveFormat::SevenZ, &path).unwrap();
    assert!(reader.working_set_bytes() >= u32::MAX as usize);
    let output = dir.path().join("out.zip");
    let limits = ArchiveLimits {
        memory_bytes: Some(512 << 20),
        ..ArchiveLimits::default()
    };
    let options = ArchiveOptions::default();
    let cancellation = ConversionCancellation::new();
    let request = ArchiveRequest::new(&path, &output, &options, &limits, &cancellation);
    let error = repack(
        &request,
        &mut reader,
        &mut writer(ArchiveFormat::Zip).unwrap(),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "archive-needs-memory");
    assert!(!output.exists());
}

#[test]
fn an_lzma_dictionary_of_a_gigabyte_is_charged_too() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lzma-dictionary.7z");
    let layout = Layout::one_file(&[3, 1, 1], &lzma_props(GIGABYTE), vec![0; 16], 4);
    std::fs::write(&path, layout.build()).unwrap();
    let reader = open_reader(ArchiveFormat::SevenZ, &path).unwrap();
    assert!(reader.working_set_bytes() > GIGABYTE as usize);
}
