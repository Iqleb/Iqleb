use iqleb_core::archive::{detect, ArchiveFormat, EntryKind};

use super::support::{
    by_name, fixture, list_output, read_all, repack_to, sample_binary, sample_text,
};

const IMAGES: [&str; 4] = [
    "rock-ridge-joliet.iso",
    "rock-ridge.iso",
    "joliet.iso",
    "plain.iso",
];

#[test]
fn every_image_is_detected_as_an_iso() {
    for name in IMAGES {
        assert_eq!(
            detect(&fixture(name)).unwrap(),
            Some(ArchiveFormat::Iso),
            "{name}"
        );
    }
}

#[test]
fn bodies_are_identical_across_name_sets() {
    let expected = [
        ("a.txt", sample_text()),
        ("docs/readme.txt", b"Iqleb disc fixture\n".to_vec()),
        ("docs/sub/deep.bin", sample_binary()),
        ("empty.txt", Vec::new()),
        ("run.sh", b"#!/bin/sh\necho hi\n".to_vec()),
    ];
    for name in IMAGES {
        let listed = read_all(&fixture(name)).unwrap();
        let plain = name == "plain.iso";
        for (path, body) in &expected {
            let shown = if plain {
                path.to_uppercase()
            } else {
                (*path).to_string()
            };
            let shown = if plain && shown.starts_with("RUN") {
                "RUN.SH".to_string()
            } else {
                shown
            };
            assert_eq!(by_name(&listed, &shown).body, *body, "{name} {shown}");
        }
    }
}

#[test]
fn a_directory_comes_before_its_children() {
    let listed = read_all(&fixture("rock-ridge-joliet.iso")).unwrap();
    let position = |name: &str| listed.iter().position(|item| item.name() == name).unwrap();
    assert!(position("docs") < position("docs/readme.txt"));
    assert!(position("docs/sub") < position("docs/sub/deep.bin"));
    assert_eq!(by_name(&listed, "docs").entry.kind, EntryKind::Directory);
}

#[test]
fn rock_ridge_carries_long_names_modes_and_symlinks() {
    let listed = read_all(&fixture("rock-ridge-joliet.iso")).unwrap();
    assert_eq!(by_name(&listed, "Long Name \u{fc}.txt").body, b"long\n");
    assert_eq!(by_name(&listed, "run.sh").entry.mode, Some(0o755));
    assert_eq!(by_name(&listed, "a.txt").entry.mode, Some(0o644));
    assert_eq!(
        by_name(&listed, "link").entry.kind,
        EntryKind::Symlink {
            target: b"docs/readme.txt".to_vec()
        }
    );
    assert_eq!(
        by_name(&listed, "a.txt")
            .entry
            .modified
            .map(|time| time.seconds),
        Some(1_600_000_000)
    );
}

#[test]
fn joliet_carries_unicode_names_without_permissions() {
    let listed = read_all(&fixture("joliet.iso")).unwrap();
    assert_eq!(by_name(&listed, "Long Name \u{fc}.txt").body, b"long\n");
    assert_eq!(by_name(&listed, "run.sh").entry.mode, None);
    assert!(listed.iter().all(|item| item.name() != "link"));
}

#[test]
fn a_plain_image_strips_version_suffixes() {
    let listed = read_all(&fixture("plain.iso")).unwrap();
    assert!(listed.iter().any(|item| item.name() == "A.TXT"));
    assert!(listed.iter().all(|item| !item.name().contains(';')));
}

#[test]
fn repacking_keeps_names_and_bodies() {
    let dir = tempfile::tempdir().unwrap();
    for to in [ArchiveFormat::Zip, ArchiveFormat::Tar, ArchiveFormat::TarGz] {
        let output = dir.path().join("out.bin");
        let report = repack_to(&fixture("rock-ridge-joliet.iso"), &output, to).unwrap();
        assert_eq!(report.entries_in, 9);
        let listed = list_output(&output);
        assert_eq!(by_name(&listed, "a.txt").body, sample_text());
        assert_eq!(by_name(&listed, "docs/sub/deep.bin").body, sample_binary());
        assert_eq!(by_name(&listed, "Long Name \u{fc}.txt").body, b"long\n");
    }
}
