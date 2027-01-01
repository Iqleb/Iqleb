use std::io::Write;
use std::path::{Path, PathBuf};

use iqleb_core::{convert, IqlebError, OutputFormat};
use zip::write::SimpleFileOptions;

use super::support::{gunzip, header, names, run};
use crate::common::error_fields::field;
use crate::common::options::options_for;

const FINDER_ZIP: [&str; 4] = [
    "report.csv",
    "__MACOSX/",
    "__MACOSX/._report.csv",
    ".DS_Store",
];
const NOTE: &str = "Left out the extended attributes of 1 entry: GZIP does not hold them.";

fn zip_of(dir: &Path, name: &str, entries: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for entry in entries {
        if entry.ends_with('/') {
            zip.add_directory(*entry, SimpleFileOptions::default())
                .unwrap();
        } else {
            zip.start_file(*entry, SimpleFileOptions::default())
                .unwrap();
            zip.write_all(entry.as_bytes()).unwrap();
        }
    }
    zip.finish().unwrap();
    path
}

fn in_each_format(dir: &Path, entries: &[&str]) -> [PathBuf; 3] {
    let zip = zip_of(dir, "packed.zip", entries);
    let tar = dir.join("packed.tar");
    let seven_z = dir.join("packed.7z");
    run(&zip, &tar, OutputFormat::Tar).unwrap();
    run(&zip, &seven_z, OutputFormat::SevenZ).unwrap();
    [zip, tar, seven_z]
}

fn refusal(input: &Path) -> String {
    let output = input.with_extension("gz");
    let error = run(input, &output, OutputFormat::Gz).unwrap_err();
    assert!(!output.exists());
    field(&error, "refusal").unwrap_or_else(|| panic!("{error}"))
}

#[test]
fn a_finder_compressed_file_becomes_a_gz_of_that_file() {
    let dir = tempfile::tempdir().unwrap();
    let zip = zip_of(dir.path(), "report.zip", &FINDER_ZIP);
    let output = dir.path().join("report.csv.gz");
    let report = run(&zip, &output, OutputFormat::Gz).unwrap();
    assert_eq!(gunzip(&output), b"report.csv");
    assert_eq!(header(&output).name.unwrap(), b"report.csv");
    assert_eq!(report.notes.last().unwrap(), NOTE, "{:?}", report.notes);
}

#[test]
fn archives_that_keep_the_metadata_still_pack_as_one_file() {
    let mut metadata_first = FINDER_ZIP;
    metadata_first.reverse();
    for order in [FINDER_ZIP, metadata_first] {
        for (kept, format) in [
            ("kept.tar", OutputFormat::Tar),
            ("kept.7z", OutputFormat::SevenZ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let zip = zip_of(dir.path(), "report.zip", &order);
            let archive = dir.path().join(kept);
            run(&zip, &archive, format).unwrap();
            let output = dir.path().join("report.csv.gz");
            let report = run(&archive, &output, OutputFormat::Gz).unwrap();
            assert_eq!(gunzip(&output), b"report.csv", "{kept} {order:?}");
            assert_eq!(report.notes.last().unwrap(), NOTE, "{kept} {order:?}");
        }
    }
}

#[test]
fn leaving_the_metadata_out_counts_as_a_loss() {
    let dir = tempfile::tempdir().unwrap();
    let zip = zip_of(dir.path(), "report.zip", &FINDER_ZIP);
    let mut options = options_for(OutputFormat::Gz);
    options.fail_on_loss = true;
    let error = convert(&zip, &dir.path().join("report.gz"), &options, |_| {}).unwrap_err();
    assert!(
        matches!(error, IqlebError::FidelityLoss { .. }),
        "{error:?}"
    );
    assert_eq!(names(dir.path()), ["report.zip"]);
}

#[test]
fn metadata_hides_no_second_file_and_passes_no_safety_check() {
    let dir = tempfile::tempdir().unwrap();
    for (name, entries, expected) in [
        (
            "two.zip",
            &["a.txt", "__MACOSX/._a.txt", "b.txt"][..],
            "archive-single-entry",
        ),
        (
            "bare.zip",
            &["__MACOSX/", "__MACOSX/._a.txt", ".DS_Store"],
            "archive-no-entries",
        ),
        (
            "escape.zip",
            &["a.txt", "__MACOSX/../._a.txt"],
            "archive-name-parent",
        ),
        (
            "twice.zip",
            &["a.txt", "__MACOSX/._a.txt", "./__MACOSX/._a.txt"],
            "archive-name-duplicate",
        ),
    ] {
        assert_eq!(
            refusal(&zip_of(dir.path(), name, entries)),
            expected,
            "{name}"
        );
    }
}

#[test]
fn only_what_finder_adds_is_left_uncounted() {
    for entries in [
        ["report.csv", "__MACOSX/notes.txt"],
        ["report.csv", "__MACOSX"],
        ["report.csv", ".DS_Store/"],
    ] {
        let dir = tempfile::tempdir().unwrap();
        for input in in_each_format(dir.path(), &entries) {
            assert_eq!(
                refusal(&input),
                "archive-single-entry",
                "{input:?} {entries:?}"
            );
        }
    }
}

#[test]
fn an_only_file_under_the_macos_folder_is_the_one_compressed() {
    let dir = tempfile::tempdir().unwrap();
    for input in in_each_format(dir.path(), &["__MACOSX/", "__MACOSX/data.csv"]) {
        let output = PathBuf::from(format!("{}.gz", input.display()));
        run(&input, &output, OutputFormat::Gz).unwrap();
        assert_eq!(gunzip(&output), b"__MACOSX/data.csv", "{input:?}");
    }
}

#[test]
fn an_archive_of_only_macos_metadata_is_said_to_hold_no_file_to_convert() {
    let dir = tempfile::tempdir().unwrap();
    let entries = ["__MACOSX/", "__MACOSX/._a.txt", ".DS_Store"];
    for input in in_each_format(dir.path(), &entries) {
        let output = input.with_extension("gz");
        let error = run(&input, &output, OutputFormat::Gz).unwrap_err();
        assert_eq!(field(&error, "refusal").unwrap(), "archive-no-entries");
        assert!(
            error.to_string().contains("holds no file to convert"),
            "{input:?}: {error}"
        );
    }
}
