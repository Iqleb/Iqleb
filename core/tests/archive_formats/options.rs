use iqleb_core::archive::{
    detect, inspect_archive, open_reader, ArchiveFormat, ArchiveLimits, ArchiveOptions,
};
use iqleb_core::ConversionCancellation;

use super::support::{convert, converted, failure_of, gzip, level, sample_zip, Tar};

#[test]
fn same_format_output_needs_a_level_and_tar_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("in.zip");
    sample_zip(&zip);
    let out = dir.path().join("out.zip");
    let failure = failure_of(&zip, &out, ArchiveFormat::Zip);
    assert_eq!(failure.kind, "archive-same-format");
    convert(&zip, &out, ArchiveFormat::Zip, &level(1)).unwrap();
    let tar = dir.path().join("in.tar");
    converted(&zip, &tar, ArchiveFormat::Tar);
    let failure = convert(
        &zip,
        &dir.path().join("x.tar"),
        ArchiveFormat::Tar,
        &level(3),
    )
    .unwrap_err();
    assert_eq!(failure.kind, "archive-level-unsupported");
    let failure = convert(
        &tar,
        &dir.path().join("x.zip"),
        ArchiveFormat::Zip,
        &level(10),
    )
    .unwrap_err();
    assert_eq!(failure.kind, "archive-level-range");
}

#[test]
fn fail_on_loss_refuses_owners_into_zip() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("a", b"a");
    let input = dir.path().join("in.tar");
    std::fs::write(&input, tar.finish()).unwrap();
    let output = dir.path().join("out.zip");
    let failure = convert(
        &input,
        &output,
        ArchiveFormat::Zip,
        &ArchiveOptions {
            level: None,
            fail_on_loss: true,
        },
    )
    .unwrap_err();
    assert_eq!(failure.kind, "archive-fidelity-loss");
    assert!(failure.message.contains("archive-owners-dropped"));
    assert!(!output.exists());
}

#[test]
fn content_not_the_extension_decides_the_format() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("a", b"a");
    let bytes = tar.finish();
    let gz_as_tar = dir.path().join("actually.tar");
    std::fs::write(&gz_as_tar, gzip(&bytes)).unwrap();
    assert_eq!(detect(&gz_as_tar).unwrap(), Some(ArchiveFormat::TarGz));
    let zip_as_tgz = dir.path().join("actually.tgz");
    sample_zip(&zip_as_tgz);
    assert_eq!(detect(&zip_as_tgz).unwrap(), Some(ArchiveFormat::Zip));
    let plain_gzip = dir.path().join("notes.tar.gz");
    std::fs::write(&plain_gzip, gzip(b"just text, not a tar")).unwrap();
    assert_eq!(detect(&plain_gzip).unwrap(), None);
    let text = dir.path().join("readme.zip");
    std::fs::write(&text, b"hello").unwrap();
    assert_eq!(detect(&text).unwrap(), None);
}

#[test]
fn inspection_counts_kinds_sizes_and_methods() {
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("in.zip");
    sample_zip(&zip);
    let mut reader = open_reader(ArchiveFormat::Zip, &zip).unwrap();
    let inspection = inspect_archive(
        &zip,
        &mut reader,
        &ArchiveLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    assert_eq!(inspection.format, "ZIP");
    assert_eq!(inspection.entries, 7);
    assert_eq!(inspection.files, 5);
    assert_eq!(inspection.directories, 1);
    assert_eq!(inspection.symlinks, 1);
    assert_eq!(inspection.declared_bytes, 7000 + 256 + 3 + 3);
    assert_eq!(inspection.methods, ["deflate", "stored"]);
    let tgz = dir.path().join("out.tgz");
    converted(&zip, &tgz, ArchiveFormat::TarGz);
    let mut reader = open_reader(ArchiveFormat::TarGz, &tgz).unwrap();
    let inspection = inspect_archive(
        &tgz,
        &mut reader,
        &ArchiveLimits::default(),
        &ConversionCancellation::new(),
    )
    .unwrap();
    assert_eq!(inspection.format, "TAR.GZ");
    assert_eq!(inspection.compressed_bytes, None);
    assert_eq!(inspection.entries, 7);
}
