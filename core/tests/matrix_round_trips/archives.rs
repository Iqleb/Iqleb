use super::support::{converted, copy_fixture, to};
use crate::common::packages::zip_with;
use iqleb_core::archive::{detect, open_reader, EntryReader};
use iqleb_core::{allowed_outputs, InputFormat, OutputFormat};
use std::path::{Path, PathBuf};

fn files(path: &Path) -> Vec<(String, Vec<u8>)> {
    let format = detect(path).unwrap().expect("an archive");
    let mut reader = open_reader(format, path).unwrap();
    let mut files = Vec::new();
    while let Some(entry) = reader.next_entry().unwrap() {
        if !entry.has_body() {
            continue;
        }
        let mut body = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
            let read = reader.read_body(&mut buffer).unwrap();
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buffer[..read]);
        }
        files.push((
            String::from_utf8(entry.name).unwrap().replace('\\', "/"),
            body,
        ));
    }
    files.sort();
    files
}

fn payload() -> Vec<u8> {
    b"id,name\n1,Amina\n2,Omar\n".repeat(50)
}

fn one_file_zip(dir: &Path) -> PathBuf {
    let path = dir.join("blob.bin.zip");
    std::fs::write(&path, zip_with(&[("blob.bin", &payload())])).unwrap();
    path
}

#[test]
fn every_single_file_codec_repacks_as_seven_zip() {
    for (input, codec) in [
        (InputFormat::Gzip, OutputFormat::Gz),
        (InputFormat::Bzip2, OutputFormat::Bz2),
        (InputFormat::Xz, OutputFormat::Xz),
        (InputFormat::Zstd, OutputFormat::Zst),
        (InputFormat::Lz4, OutputFormat::Lz4),
    ] {
        assert!(allowed_outputs(input).contains(&OutputFormat::SevenZ));
        let dir = tempfile::tempdir().unwrap();
        let source = converted(&one_file_zip(dir.path()), &to(codec), "blob.bin");
        let made = converted(&source, &to(OutputFormat::SevenZ), "made");
        let listed = files(&made);
        assert_eq!(listed.len(), 1, "{input}");
        assert_eq!(listed[0].1, payload(), "{input} -> 7z");
    }
}

#[test]
fn seven_zip_with_one_file_converts_to_every_single_file_codec() {
    for output in [
        OutputFormat::Gz,
        OutputFormat::Bz2,
        OutputFormat::Xz,
        OutputFormat::Zst,
        OutputFormat::Lz4,
    ] {
        assert!(allowed_outputs(InputFormat::SevenZ).contains(&output));
        let dir = tempfile::tempdir().unwrap();
        let source = converted(
            &one_file_zip(dir.path()),
            &to(OutputFormat::SevenZ),
            "source",
        );
        let made = converted(&source, &to(output), "blob.bin");
        let back = converted(&made, &to(OutputFormat::Zip), "back");
        let listed = files(&back);
        assert_eq!(listed.len(), 1, "{output}");
        assert_eq!(listed[0].1, payload(), "7z -> {output}");
    }
}

#[test]
fn cabinet_and_disc_image_files_survive_every_repack() {
    for (input, fixture, name) in [
        (InputFormat::Cab, "cab/mszip.cab", "source.cab"),
        (InputFormat::Iso, "iso/rock-ridge-joliet.iso", "source.iso"),
    ] {
        for &output in allowed_outputs(input) {
            let dir = tempfile::tempdir().unwrap();
            let source = copy_fixture(dir.path(), fixture, name);
            let expected = files(&source);
            assert!(!expected.is_empty(), "{input}: the fixture holds no files");
            let made = converted(&source, &to(output), "made");
            assert_eq!(files(&made), expected, "{input} -> {output}");
        }
    }
}
