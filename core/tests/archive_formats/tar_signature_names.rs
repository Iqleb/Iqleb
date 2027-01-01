use iqleb_core::archive::{detect, ArchiveFormat};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

use super::support::{file_bodies, list, Header, Tar};

#[test]
fn a_tar_whose_first_name_starts_like_another_archive_is_read_as_a_tar() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["MSCF-notes.txt", "PK00.txt"] {
        let input = dir.path().join("in.tar");
        let output = dir.path().join(format!("{name}.zip"));
        let mut tar = Tar::default();
        tar.file(name, b"text").file("b.txt", b"more");
        std::fs::write(&input, tar.finish()).unwrap();

        assert_eq!(detect(&input).unwrap(), Some(ArchiveFormat::Tar), "{name}");
        inspect(&input, None).unwrap();
        let options = ConvertOptions {
            to: OutputFormat::Zip,
            ..ConvertOptions::default()
        };
        convert(&input, &output, &options, |_| {}).unwrap();
        assert_eq!(
            file_bodies(&list(&output)),
            [
                (name.to_string(), b"text".to_vec()),
                ("b.txt".to_string(), b"more".to_vec())
            ]
        );
    }
}

#[test]
fn a_tar_whose_first_name_starts_with_a_whole_signature_is_detected_as_a_tar() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.tar");
    for name in [&b"PK\x03\x04"[..], b"7z\xbc\xaf\x27\x1c", b"MSCF"] {
        let mut tar = Tar::default();
        tar.raw(Header::new(name, b'0', 1), b"1");
        std::fs::write(&input, tar.finish()).unwrap();

        assert_eq!(
            detect(&input).unwrap(),
            Some(ArchiveFormat::Tar),
            "{name:?}"
        );
    }
}

#[test]
fn a_signature_outranks_a_header_block_without_a_written_checksum() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.zip");
    let mut block = [0_u8; 512];
    block[..4].copy_from_slice(b"PK\x03\x04");
    block[4..148].fill(0xff);
    block[156..430].fill(0xff);
    std::fs::write(&input, block).unwrap();

    assert_eq!(detect(&input).unwrap(), Some(ArchiveFormat::Zip));
}
