use iqleb_core::archive::{ArchiveFormat, ReadError};

use super::support::{converted, failure_of, list, read_all};
use super::windows_producers::{
    fixture, reads_as_written, survives_every_pair, Producer, EVERY_FOLDER,
};

const SEVEN_ZIP: [Producer; 3] = [
    Producer {
        file: "7zip.zip",
        format: ArchiveFormat::Zip,
        folders: EVERY_FOLDER,
        cjk_name: true,
        modified: 1_600_000_000,
        backslashes: false,
        mode: Some(0o644),
    },
    Producer {
        file: "7zip.tar",
        format: ArchiveFormat::Tar,
        folders: EVERY_FOLDER,
        cjk_name: true,
        modified: 1_600_000_000,
        backslashes: false,
        mode: Some(0o644),
    },
    Producer {
        file: "7zip.tar.gz",
        format: ArchiveFormat::TarGz,
        folders: EVERY_FOLDER,
        cjk_name: true,
        modified: 1_600_000_000,
        backslashes: false,
        mode: Some(0o644),
    },
];

fn bsdtar_xattrs() -> Vec<(Vec<u8>, Vec<u8>)> {
    vec![
        (b"user.key=1".to_vec(), b"one".to_vec()),
        (b"user.bin".to_vec(), vec![0x00, 0xff, b'\n', b'=']),
        (b"user.comment".to_vec(), b"from bsdtar".to_vec()),
    ]
}

#[test]
fn each_seven_zip_fixture_reads_as_seven_zip_wrote_it() {
    reads_as_written("linux", &SEVEN_ZIP);
}

#[test]
fn each_seven_zip_fixture_survives_every_pair_of_zip_tar_and_tar_gz() {
    survives_every_pair("linux", &SEVEN_ZIP);
}

#[test]
fn bsdtar_libarchive_xattrs_are_read_once() {
    for file in ["bsdtar-libarchive-xattr.tar", "bsdtar-xattr.tar"] {
        let listed = list(&fixture("linux", file));
        let names: Vec<&[u8]> = listed.iter().map(|item| &item.entry.name[..]).collect();
        assert_eq!(names, [&b"attrs/"[..], b"attrs/tagged.txt"], "{file}");
        assert_eq!(listed[1].body, b"tagged\n", "{file}");
        assert_eq!(listed[1].entry.xattrs, bsdtar_xattrs(), "{file}");
    }
}

#[test]
fn bsdtar_xattrs_survive_tar_tar_gz_and_tar_zst_output() {
    let dir = tempfile::tempdir().unwrap();
    let gz = dir.path().join("attrs.tar.gz");
    converted(
        &fixture("linux", "bsdtar-xattr.tar"),
        &gz,
        ArchiveFormat::TarGz,
    );
    assert_eq!(list(&gz)[1].entry.xattrs, bsdtar_xattrs(), "tar.gz");
    for (name, format) in [
        ("attrs.tar", ArchiveFormat::Tar),
        ("attrs.tar.zst", ArchiveFormat::TarZst),
    ] {
        let output = dir.path().join(name);
        converted(&gz, &output, format);
        assert_eq!(list(&output)[1].entry.xattrs, bsdtar_xattrs(), "{name}");
    }
}

#[test]
fn gnu_tar_sparse_archives_refuse_as_unsupported() {
    for file in ["gnu-sparse.tar", "gnu-sparse-pax.tar"] {
        let error = read_all(&fixture("linux", file), ArchiveFormat::Tar).unwrap_err();
        assert!(
            matches!(error, ReadError::Unsupported(_)),
            "{file}: {error}"
        );
        assert!(error.to_string().contains("holes.bin"), "{file}: {error}");
    }
}

#[test]
fn gnu_tar_multi_volume_parts_refuse() {
    let dir = tempfile::tempdir().unwrap();
    let continuation = failure_of(
        &fixture("linux", "gnu-multi-volume-2.tar"),
        &dir.path().join("second.zip"),
        ArchiveFormat::Zip,
    );
    assert_eq!(continuation.kind, "archive-multi-volume");
    let error = read_all(
        &fixture("linux", "gnu-multi-volume-1.tar"),
        ArchiveFormat::Tar,
    )
    .unwrap_err();
    assert!(matches!(error, ReadError::Damaged(_)), "{error}");
}
