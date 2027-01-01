use crate::common::error_fields::field;
use crate::common::options::options_for;
use std::io::Write;
use std::path::Path;

use iqleb_core::{convert_with_cancellation, ConversionCancellation, IqlebError, OutputFormat};
use zip::write::SimpleFileOptions;

use super::support::{gunzip, gzip, names, run, staged};

fn zip_with(path: &Path, files: &[&str], directories: &[&str]) {
    let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for directory in directories {
        zip.add_directory(*directory, SimpleFileOptions::default())
            .unwrap();
    }
    for name in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(name.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

fn refusal(error: &IqlebError) -> String {
    assert_eq!(error.kind(), "archive-refused", "{error}");
    field(error, "refusal").unwrap()
}

fn damaged(error: &IqlebError, expected: &str) {
    assert!(error.to_string().contains(expected), "{error}");
}

#[test]
fn more_than_one_entry_to_gz_points_to_tar_gz() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("two.zip");
    zip_with(&zip, &["a.txt", "b.txt"], &[]);
    let tar = dir.path().join("two.tar");
    run(&zip, &tar, OutputFormat::Tar).unwrap();
    for source in [&zip, &tar] {
        let output = dir.path().join("two.gz");
        let error = run(source, &output, OutputFormat::Gz).unwrap_err();
        assert_eq!(refusal(&error), "archive-single-entry");
        assert!(error.to_string().contains("tar.gz"), "{error}");
        assert!(!output.exists());
    }
    assert_eq!(names(dir.path()), ["two.tar", "two.zip"]);
}

#[test]
fn a_folder_beside_the_file_counts_as_a_second_entry() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("tree.zip");
    zip_with(&zip, &["docs/a.txt"], &["docs/"]);
    let error = run(&zip, &dir.path().join("tree.gz"), OutputFormat::Gz).unwrap_err();
    assert_eq!(refusal(&error), "archive-single-entry");
}

#[test]
fn a_lone_folder_or_an_empty_archive_has_no_file_to_compress() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("folder.zip");
    zip_with(&folder, &[], &["docs/"]);
    let error = run(&folder, &dir.path().join("folder.gz"), OutputFormat::Gz).unwrap_err();
    assert_eq!(refusal(&error), "archive-not-regular-file");
    let empty = dir.path().join("empty.zip");
    zip_with(&empty, &[], &[]);
    let error = run(&empty, &dir.path().join("empty.gz"), OutputFormat::Gz).unwrap_err();
    assert_eq!(refusal(&error), "archive-no-entries");
    assert_eq!(names(dir.path()), ["empty.zip", "folder.zip"]);
}

#[test]
fn a_zip_with_one_file_becomes_a_gz_of_that_file() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("one.zip");
    zip_with(&zip, &["notes/a.txt"], &[]);
    let output = dir.path().join("one.gz");
    run(&zip, &output, OutputFormat::Gz).unwrap();
    assert_eq!(gunzip(&output), b"notes/a.txt");
    assert_eq!(super::support::header(&output).name.unwrap(), b"a.txt");
}

fn flawed(dir: &Path, name: &str, edit: impl FnOnce(&mut Vec<u8>)) -> IqlebError {
    let input = staged(dir, "gzip-two-members.gz", name);
    let mut bytes = std::fs::read(&input).unwrap();
    edit(&mut bytes);
    std::fs::write(&input, bytes).unwrap();
    let output = dir.join("flawed.zip");
    let error = run(&input, &output, OutputFormat::Zip).unwrap_err();
    assert!(!output.exists());
    error
}

#[test]
fn malformed_gzip_inputs_refuse_with_specific_messages() {
    let dir = tempfile::tempdir().unwrap();
    let first_trailer = std::fs::metadata(super::support::fixture("gzip-anonymous.gz"))
        .unwrap()
        .len() as usize;
    damaged(
        &flawed(dir.path(), "crc.gz", |bytes| {
            bytes[first_trailer - 8] ^= 0xff;
        }),
        "CRC32 check fails",
    );
    damaged(
        &flawed(dir.path(), "second-crc.gz", |bytes| {
            let at = bytes.len() - 8;
            bytes[at] ^= 0xff;
        }),
        "CRC32 check fails",
    );
    damaged(
        &flawed(dir.path(), "isize.gz", |bytes| {
            let at = bytes.len() - 1;
            bytes[at] ^= 0x01;
        }),
        "stored length (ISIZE)",
    );
    damaged(
        &flawed(dir.path(), "cut.gz", |bytes| {
            bytes.truncate(bytes.len() - 40);
        }),
        "cut short",
    );
    damaged(
        &flawed(dir.path(), "stub.gz", |bytes| bytes.truncate(6)),
        "cut short",
    );
    damaged(
        &flawed(dir.path(), "garbage.gz", |bytes| {
            bytes.extend_from_slice(b"trailing garbage");
        }),
        "bytes follow the end of the gzip data, starting at byte",
    );
    damaged(
        &flawed(dir.path(), "padded.gz", |bytes| bytes.extend([0_u8; 512])),
        "bytes follow the end of the gzip data",
    );
    damaged(
        &flawed(dir.path(), "text.gz", |bytes| {
            *bytes = b"just some text, not gzip".to_vec();
        }),
        "does not start with the gzip signature",
    );
    damaged(
        &flawed(dir.path(), "badheader.gz", |bytes| bytes[2] = 7),
        "its data is damaged",
    );
}

#[test]
fn an_empty_gz_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("none.gz");
    std::fs::write(&input, b"").unwrap();
    let error = run(&input, &dir.path().join("none.zip"), OutputFormat::Zip).unwrap_err();
    assert_eq!(error.kind(), "empty-input", "{error}");
}

#[test]
fn a_gz_that_expands_past_its_ratio_is_refused_while_it_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let bomb = dir.path().join("bomb.gz");
    std::fs::write(&bomb, gzip(&vec![0_u8; 70 << 20])).unwrap();
    let output = dir.path().join("bomb.tar");
    let error = run(&bomb, &output, OutputFormat::Tar).unwrap_err();
    assert_eq!(refusal(&error), "archive-entry-ratio");
    assert!(!output.exists());
}

#[test]
fn a_refused_conversion_keeps_the_existing_output_and_leaves_no_staging_file() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-two-members.gz", "cut.gz");
    let mut bytes = std::fs::read(&input).unwrap();
    bytes.truncate(bytes.len() - 40);
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("cut.zip");
    std::fs::write(&output, b"keep me").unwrap();
    run(&input, &output, OutputFormat::Zip).unwrap_err();
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
    assert_eq!(names(dir.path()), ["cut.gz", "cut.zip"]);
}

#[test]
fn a_cancelled_conversion_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let cancellation = ConversionCancellation::new();
    cancellation.cancel();
    let options = options_for(OutputFormat::Zip);
    let error = convert_with_cancellation(
        &input,
        &dir.path().join("data.zip"),
        &options,
        &cancellation,
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "cancelled");
    assert_eq!(names(dir.path()), ["data.csv.gz"]);
}
