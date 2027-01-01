use iqleb_core::archive::{ArchiveInspection, MAX_TOP_LEVEL_NAMES};

use super::raw::{zip64_extra, Member, RawZip};
use super::support::{gzip, sample_zip, Tar};

fn inspected(path: &std::path::Path) -> ArchiveInspection {
    iqleb_core::inspect(path, None).unwrap().archive.unwrap()
}

fn assert_rows_add_up(archive: &ArchiveInspection) {
    let named: Vec<&str> = archive
        .top_level_entries
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(named, archive.top_level);
    let files: u64 = archive.top_level_entries.iter().map(|row| row.files).sum();
    let bytes: u64 = archive.top_level_entries.iter().map(|row| row.bytes).sum();
    assert_eq!(files, archive.files);
    assert_eq!(bytes, archive.declared_bytes);
}

#[test]
fn the_rows_of_a_zip_add_up_to_its_files_and_declared_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.zip");
    sample_zip(&path);
    let archive = inspected(&path);
    assert_rows_add_up(&archive);
    assert_eq!(archive.files, 5);
    let docs = &archive.top_level_entries[0];
    assert_eq!(
        (docs.name.as_str(), docs.directory, docs.files, docs.bytes),
        ("docs", true, 1, 7_000)
    );
    let stored = &archive.top_level_entries[1];
    assert_eq!(
        (
            stored.name.as_str(),
            stored.directory,
            stored.files,
            stored.bytes
        ),
        ("stored.bin", false, 1, 256)
    );
    let link = archive.top_level_entries.last().unwrap();
    assert_eq!(
        (link.name.as_str(), link.directory, link.files),
        ("link", false, 0)
    );
}

#[test]
fn the_rows_of_a_tar_gz_add_up_to_its_files_and_declared_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.tar.gz");
    let tar = Tar::default()
        .entry("project/", b'5', "")
        .file("project/src/main.rs", &[b'a'; 700])
        .file("project/README", b"hello")
        .file("notes.txt", &[b'n'; 33])
        .entry("latest", b'2', "notes.txt")
        .finish();
    std::fs::write(&path, gzip(&tar)).unwrap();
    let archive = inspected(&path);
    assert_rows_add_up(&archive);
    let rows: Vec<(&str, bool, u64, u64)> = archive
        .top_level_entries
        .iter()
        .map(|row| (row.name.as_str(), row.directory, row.files, row.bytes))
        .collect();
    assert_eq!(
        rows,
        [
            ("project", true, 2, 705),
            ("notes.txt", false, 1, 33),
            ("latest", false, 0, 0),
        ]
    );
}

#[test]
fn an_archive_over_the_bound_says_so_and_has_no_more_rows_than_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.tar.gz");
    let mut tar = Tar::default();
    for index in 0..MAX_TOP_LEVEL_NAMES + 9 {
        tar.file(&format!("file-{index:03}.txt"), b"xy");
    }
    std::fs::write(&path, gzip(&tar.finish())).unwrap();
    let archive = inspected(&path);
    assert!(archive.top_level_truncated);
    assert_eq!(archive.top_level.len(), MAX_TOP_LEVEL_NAMES);
    assert_eq!(archive.top_level_entries.len(), MAX_TOP_LEVEL_NAMES);
    assert_eq!(archive.files, MAX_TOP_LEVEL_NAMES as u64 + 9);
    assert_eq!(archive.top_level_entries[63].name, "file-063.txt");
    assert_eq!(archive.top_level_entries[63].bytes, 2);
}

#[test]
fn declared_sizes_that_would_pass_the_largest_number_are_refused_not_summed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.zip");
    for (names, size) in [
        (&["big/a", "big/b", "big/c"][..], 1u64 << 63),
        (&["big/a", "big/b"], u64::MAX),
    ] {
        let members = names
            .iter()
            .map(|name| {
                let mut member = Member::stored(name.as_bytes(), b"x");
                member.size = 0xffff_ffff;
                member.compressed = 0xffff_ffff;
                member.extra = zip64_extra(size, 1);
                member
            })
            .collect();
        std::fs::write(&path, RawZip::with(members).build()).unwrap();
        let error = iqleb_core::inspect(&path, None).unwrap_err();
        assert!(
            matches!(
                &error,
                iqleb_core::IqlebError::ArchiveRefused { refusal, .. }
                    if *refusal == "archive-total-limit"
            ),
            "{size}: {error:?}"
        );
    }
}
