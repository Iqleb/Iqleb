use std::path::PathBuf;

use iqleb_core::archive::{ArchiveFormat, EntryKind, Timestamp};

use super::support::{convert, list, options_for, Listed, FORMATS};

pub(super) const EVERY_FOLDER: &[&str] = &[
    "sample",
    "sample/docs",
    "sample/docs/nested",
    "sample/empty-dir",
];

pub(super) struct Producer {
    pub(super) file: &'static str,
    pub(super) format: ArchiveFormat,
    pub(super) folders: &'static [&'static str],
    pub(super) cjk_name: bool,
    pub(super) modified: i64,
    pub(super) backslashes: bool,
    pub(super) mode: Option<u32>,
}

const PRODUCERS: [Producer; 4] = [
    Producer {
        file: "explorer.zip",
        format: ArchiveFormat::Zip,
        folders: EVERY_FOLDER,
        cjk_name: true,
        modified: 1_600_000_000,
        backslashes: false,
        mode: Some(0o666),
    },
    Producer {
        file: "compress-archive.zip",
        format: ArchiveFormat::Zip,
        folders: &["sample/empty-dir"],
        cjk_name: true,
        modified: 1_600_007_200,
        backslashes: true,
        mode: None,
    },
    Producer {
        file: "bsdtar.tar",
        format: ArchiveFormat::Tar,
        folders: EVERY_FOLDER,
        cjk_name: false,
        modified: 1_600_000_000,
        backslashes: false,
        mode: Some(0o666),
    },
    Producer {
        file: "bsdtar.tar.gz",
        format: ArchiveFormat::TarGz,
        folders: EVERY_FOLDER,
        cjk_name: false,
        modified: 1_600_000_000,
        backslashes: false,
        mode: Some(0o666),
    },
];

pub(super) fn fixture(folder: &str, name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("archives")
        .join(folder)
        .join(name)
}

fn files(producer: &Producer) -> Vec<(String, Vec<u8>)> {
    let mut files = vec![
        ("sample/caf\u{e9}.txt".to_string(), b"latin name\n".to_vec()),
        (
            "sample/docs/nested/bytes.bin".to_string(),
            (0..=255).collect(),
        ),
        (
            "sample/docs/readme.txt".to_string(),
            b"hello from windows\n".repeat(400),
        ),
        ("sample/empty.txt".to_string(), Vec::new()),
        (
            "sample/name with space.txt".to_string(),
            b"a name with a space\n".to_vec(),
        ),
    ];
    if producer.cjk_name {
        files.push((
            "sample/\u{65e5}\u{672c}.txt".to_string(),
            b"unicode name\n".to_vec(),
        ));
    }
    files.sort();
    files
}

fn name(item: &Listed) -> String {
    let name = String::from_utf8(item.entry.name.clone()).unwrap();
    if item.entry.backslash_separators {
        name.replace('\\', "/")
    } else {
        name
    }
}

fn check(listed: &[Listed], producer: &Producer, label: &str) {
    let mut found_files: Vec<(String, Vec<u8>)> = listed
        .iter()
        .filter(|item| item.entry.kind == EntryKind::File)
        .map(|item| (name(item), item.body.clone()))
        .collect();
    found_files.sort();
    assert_eq!(found_files, files(producer), "{label}");
    let mut found_folders: Vec<String> = listed
        .iter()
        .filter(|item| item.entry.kind == EntryKind::Directory)
        .map(|item| name(item).trim_end_matches('/').to_string())
        .collect();
    found_folders.sort();
    assert_eq!(found_folders, producer.folders, "{label}");
    assert_eq!(
        listed.len(),
        found_files.len() + found_folders.len(),
        "{label}"
    );
    for item in listed
        .iter()
        .filter(|item| item.entry.kind == EntryKind::File)
    {
        assert_eq!(
            item.entry.modified,
            Some(Timestamp {
                seconds: producer.modified,
                nanos: 0
            }),
            "{label}: {}",
            name(item)
        );
    }
}

#[test]
fn each_windows_fixture_reads_as_its_producer_wrote_it() {
    reads_as_written("windows", &PRODUCERS);
}

#[test]
fn each_windows_fixture_survives_every_pair_of_zip_tar_and_tar_gz() {
    survives_every_pair("windows", &PRODUCERS);
}

pub(super) fn reads_as_written(folder: &str, producers: &[Producer]) {
    for producer in producers {
        let listed = list(&fixture(folder, producer.file));
        check(&listed, producer, producer.file);
        for item in &listed {
            assert_eq!(
                item.entry.backslash_separators, producer.backslashes,
                "{}",
                producer.file
            );
            assert_eq!(
                item.entry.name.contains(&b'\\'),
                producer.backslashes,
                "{}",
                producer.file
            );
            if item.entry.kind == EntryKind::File {
                assert_eq!(item.entry.mode, producer.mode, "{}", producer.file);
            }
        }
    }
}

pub(super) fn survives_every_pair(folder: &str, producers: &[Producer]) {
    for producer in producers {
        let dir = tempfile::tempdir().unwrap();
        let source = fixture(folder, producer.file);
        for (first, first_ext) in FORMATS {
            if producer.format == first && first == ArchiveFormat::Tar {
                continue;
            }
            let middle = dir.path().join(format!("middle.{first_ext}"));
            convert(
                &source,
                &middle,
                first,
                &options_for(producer.format, first),
            )
            .unwrap();
            let label = format!("{} to {first_ext}", producer.file);
            let listed = list(&middle);
            check(&listed, producer, &label);
            assert!(
                listed.iter().all(|item| !item.entry.name.contains(&b'\\')),
                "{label}"
            );
            for (second, second_ext) in FORMATS {
                if first == second && first == ArchiveFormat::Tar {
                    continue;
                }
                let output = dir.path().join(format!("{first_ext}-to.{second_ext}"));
                convert(&middle, &output, second, &options_for(first, second)).unwrap();
                check(
                    &list(&output),
                    producer,
                    &format!("{label} to {second_ext}"),
                );
            }
        }
    }
}
