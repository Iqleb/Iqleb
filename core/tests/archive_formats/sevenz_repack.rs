use std::process::Command;

use iqleb_core::archive::{ArchiveFormat, ArchiveOptions, ArchiveReport, EntryKind};

use super::sevenz_reader::{sorted_expected, tree};
use super::sevenz_support::{fixture, Expect, FIXTURES};
use super::support::{convert, converted, failure_of, level, list, reseal, Tar, FORMATS};

fn trimmed(listed: &[super::support::Listed]) -> Vec<(String, Expect)> {
    tree(listed)
        .into_iter()
        .map(|(name, kind)| (name.trim_end_matches('/').to_string(), kind))
        .collect()
}

fn seven_zip_tests_clean(path: &std::path::Path) {
    for program in ["7z", "7zz", "7za", "7zr"] {
        let Ok(output) = Command::new(program).arg("t").arg(path).output() else {
            continue;
        };
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && text.contains("Everything is Ok"),
            "{program} rejected {}: {text}",
            path.display()
        );
        return;
    }
}

#[track_caller]
fn solid_at(output: &std::path::Path, at: u32) -> ArchiveReport {
    convert(
        &fixture("solid.7z"),
        output,
        ArchiveFormat::SevenZ,
        &level(at),
    )
    .unwrap()
}

#[test]
fn fixtures_repack_to_zip_and_tar_with_identical_entry_bodies() {
    let dir = tempfile::tempdir().unwrap();
    for (name, _) in FIXTURES {
        for (format, extension) in FORMATS {
            let output = dir.path().join(format!("{name}.{extension}"));
            converted(&fixture(name), &output, format);
            assert_eq!(
                trimmed(&list(&output)),
                sorted_expected(),
                "{name} to {extension}"
            );
        }
    }
}

#[test]
fn zip_and_tar_repack_to_archives_that_read_back_identically() {
    let dir = tempfile::tempdir().unwrap();
    for (name, _) in FIXTURES {
        for (format, extension) in FORMATS {
            let middle = dir.path().join(format!("{name}.{extension}"));
            converted(&fixture(name), &middle, format);
            let output = dir.path().join(format!("{name}.{extension}.7z"));
            converted(&middle, &output, ArchiveFormat::SevenZ);
            assert_eq!(
                trimmed(&list(&output)),
                sorted_expected(),
                "{name} via {extension}"
            );
            seven_zip_tests_clean(&output);
        }
    }
}

#[test]
fn a_seven_zip_repack_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.7z");
    let second = dir.path().join("second.7z");
    for output in [&first, &second] {
        solid_at(output, 5);
    }
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap()
    );
}

#[test]
fn every_level_writes_a_readable_solid_archive() {
    let dir = tempfile::tempdir().unwrap();
    let mut sizes = Vec::new();
    for level_value in [0, 1, 5, 9] {
        let output = dir.path().join(format!("level-{level_value}.7z"));
        solid_at(&output, level_value);
        assert_eq!(
            trimmed(&list(&output)),
            sorted_expected(),
            "level {level_value}"
        );
        seven_zip_tests_clean(&output);
        sizes.push(std::fs::metadata(&output).unwrap().len());
    }
    assert!(sizes[0] > sizes[1], "{sizes:?}");
}

#[test]
fn the_writer_declares_100_nanosecond_times_and_keeps_them() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("times.7z");
    let report = solid_at(&output, 5);
    assert!(report.notes.is_empty(), "{:?}", report.notes);
    let listed = list(&output);
    assert!(listed.iter().all(|item| item
        .entry
        .modified
        .is_some_and(|time| time.nanos == super::sevenz_support::FILETIME_NANOS)));
}

#[test]
fn links_directories_and_empty_files_survive_the_writer() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("kinds.7z");
    solid_at(&output, 5);
    let listed = list(&output);
    let find = |name: &str| {
        listed
            .iter()
            .find(|item| item.entry.name == name.as_bytes())
            .unwrap()
    };
    assert_eq!(
        find("link").entry.kind,
        EntryKind::Symlink {
            target: b"docs/readme.txt".to_vec()
        }
    );
    assert_eq!(find("empty-dir").entry.kind, EntryKind::Directory);
    assert_eq!(find("docs/empty.txt").entry.size, 0);
    assert_eq!(find("docs/readme.txt").entry.mode, Some(0o640));
}

#[test]
fn level_rules_follow_the_other_archive_writers() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("same.7z");
    let same = failure_of(&fixture("solid.7z"), &output, ArchiveFormat::SevenZ);
    assert_eq!(same.kind, "archive-same-format");
    let range = convert(
        &fixture("solid.7z"),
        &output,
        ArchiveFormat::SevenZ,
        &level(10),
    )
    .unwrap_err();
    assert_eq!(range.kind, "archive-level-range");
    assert!(!output.exists());
}

#[test]
fn a_non_unicode_name_is_refused_by_the_writer() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.file("bad-x", b"x");
    let mut bytes = tar.finish();
    bytes[4] = 0xff;
    reseal(&mut bytes[..512]);
    let input = dir.path().join("latin1.tar");
    std::fs::write(&input, bytes).unwrap();
    let output = dir.path().join("out.7z");
    let error = convert(
        &input,
        &output,
        ArchiveFormat::SevenZ,
        &ArchiveOptions::default(),
    );
    assert!(error.is_err());
    assert!(!output.exists());
}

#[test]
fn a_stored_stream_of_exactly_128_bytes_keeps_its_number_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let body: Vec<u8> = (0..128).collect();
    let mut tar = Tar::default();
    tar.file("exact.bin", &body);
    let input = dir.path().join("exact.tar");
    std::fs::write(&input, tar.finish()).unwrap();
    let output = dir.path().join("exact.7z");
    convert(&input, &output, ArchiveFormat::SevenZ, &level(0)).unwrap();
    let listed = list(&output);
    assert_eq!(listed[0].body, body);
    seven_zip_tests_clean(&output);
}

#[test]
fn the_written_dictionary_is_exactly_the_documented_size() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("dictionary.7z");
    solid_at(&output, 5);
    let reader = iqleb_core::archive::open_reader(ArchiveFormat::SevenZ, &output).unwrap();
    let working = iqleb_core::archive::EntryReader::working_set_bytes(&reader);
    assert!(working > 4 << 20 && working < 5 << 20, "{working}");
}

#[test]
fn nanoseconds_below_100_are_rounded_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let mut tar = Tar::default();
    tar.pax(&[("mtime", b"1600000000.123456789")])
        .file("a", b"a");
    let input = dir.path().join("fine.tar");
    std::fs::write(&input, tar.finish()).unwrap();
    let output = dir.path().join("fine.7z");
    let report = converted(&input, &output, ArchiveFormat::SevenZ);
    assert!(report.notes.iter().any(|note| matches!(
        note,
        iqleb_core::archive::ArchiveNote::TimesRounded { count: 1, .. }
    )));
    assert_eq!(
        list(&output)[0].entry.modified,
        Some(iqleb_core::archive::Timestamp {
            seconds: 1_600_000_000,
            nanos: 123_456_700
        })
    );
}
