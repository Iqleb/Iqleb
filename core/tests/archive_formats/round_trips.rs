use iqleb_core::archive::{ArchiveFormat, ArchiveNote, EntryKind, Timestamp};

use super::support::{
    convert, converted, file_bodies, list, names, options_for, sample_bodies, sample_zip, FORMATS,
};

#[test]
fn every_pair_keeps_names_structure_bodies_links_and_modes() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.zip");
    sample_zip(&source);
    for (first, first_ext) in FORMATS {
        let middle = dir.path().join(format!("middle.{first_ext}"));
        if first != ArchiveFormat::Zip {
            converted(&source, &middle, first);
        } else {
            std::fs::copy(&source, &middle).unwrap();
        }
        for (second, second_ext) in FORMATS {
            if first == second && first == ArchiveFormat::Tar {
                continue;
            }
            let output = dir.path().join(format!("{first_ext}-to.{second_ext}"));
            convert(&middle, &output, second, &options_for(first, second)).unwrap();
            let listed = list(&output);
            assert_eq!(
                names(&listed),
                [
                    "docs/",
                    "docs/readme.txt",
                    "stored.bin",
                    "caf\u{e9}.txt",
                    "cafe\u{301}.txt",
                    "empty",
                    "link"
                ],
                "{first_ext} to {second_ext}"
            );
            let expected: Vec<(String, Vec<u8>)> = sample_bodies()
                .into_iter()
                .map(|(name, body)| (name.to_string(), body))
                .collect();
            assert_eq!(
                file_bodies(&listed),
                expected,
                "{first_ext} to {second_ext}"
            );
            assert!(matches!(listed[0].entry.kind, EntryKind::Directory));
            assert_eq!(
                listed[6].entry.kind,
                EntryKind::Symlink {
                    target: b"docs/readme.txt".to_vec()
                }
            );
            assert_eq!(
                listed[1].entry.mode,
                Some(0o640),
                "{first_ext} to {second_ext}"
            );
            assert_eq!(
                listed[1].entry.modified,
                Some(Timestamp {
                    seconds: 1_600_000_000,
                    nanos: 0
                }),
                "{first_ext} to {second_ext}"
            );
        }
    }
}

#[test]
fn tar_to_zip_counts_dropped_owners_and_rounded_times() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tar");
    let mut tar = super::support::Tar::default();
    tar.pax(&[("mtime", b"1600000001.25")])
        .file("a.txt", b"a")
        .file("b.txt", b"b");
    std::fs::write(&input, tar.finish()).unwrap();
    let output = dir.path().join("out.zip");
    let report = converted(&input, &output, ArchiveFormat::Zip);
    let codes: Vec<_> = report.notes.iter().map(ArchiveNote::code).collect();
    assert_eq!(codes, ["archive-times-rounded", "archive-owners-dropped"]);
    assert!(matches!(
        report.notes[1],
        ArchiveNote::OwnersDropped { count: 2, .. }
    ));
    let listed = list(&output);
    assert_eq!(
        listed[0].entry.modified,
        Some(Timestamp {
            seconds: 1_600_000_000,
            nanos: 0
        })
    );
}

#[test]
fn zip_to_tar_keeps_every_time_exactly_and_reports_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.zip");
    sample_zip(&source);
    let output = dir.path().join("out.tar");
    let report = converted(&source, &output, ArchiveFormat::Tar);
    assert!(
        report.notes.iter().all(|note| !note.is_loss()),
        "{:?}",
        report.notes
    );
    assert_eq!(report.entries_out, 7);
}

#[test]
fn the_same_input_and_options_give_the_same_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.zip");
    sample_zip(&source);
    for (format, ext) in FORMATS {
        let first = dir.path().join(format!("one.{ext}"));
        let second = dir.path().join(format!("two.{ext}"));
        let options = options_for(ArchiveFormat::Zip, format);
        convert(&source, &first, format, &options).unwrap();
        convert(&source, &second, format, &options).unwrap();
        assert_eq!(
            std::fs::read(&first).unwrap(),
            std::fs::read(&second).unwrap()
        );
    }
}
