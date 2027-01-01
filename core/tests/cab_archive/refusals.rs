use iqleb_core::archive::{ArchiveFormat, ReadError};

use super::support::{read_all, repack_to, write, CabBuilder, CabFile};

fn one_file(name: &'static str) -> CabBuilder {
    CabBuilder::stored(
        vec![CabFile {
            name,
            folder: 0,
            offset: 0,
            size: 5,
        }],
        b"hello",
    )
}

fn refusal_kind(builder: &CabBuilder) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.cab", &builder.build());
    let output = dir.path().join("out.zip");
    repack_to(&input, &output, ArchiveFormat::Zip)
        .map(|_| "none".to_string())
        .unwrap_or_else(|error| error.kind)
}

#[test]
fn a_plain_cabinet_repacks() {
    assert_eq!(refusal_kind(&one_file("a.txt")), "none");
}

#[test]
fn a_spanned_cabinet_is_refused_naming_the_missing_part() {
    let mut builder = one_file("a.txt");
    builder.flags = 2;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.cab", &builder.build());
    let error = repack_to(&input, &dir.path().join("out.zip"), ArchiveFormat::Zip).unwrap_err();
    assert_eq!(error.kind, "archive-cab-span");
    assert!(error.message.contains("other.cab"), "{}", error.message);
}

#[test]
fn a_file_continued_from_another_cabinet_is_refused() {
    let mut builder = one_file("a.txt");
    builder.files[0].folder = 0xfffd;
    assert_eq!(refusal_kind(&builder), "archive-cab-span");
}

#[test]
fn lzx_and_quantum_folders_are_refused_by_name() {
    for (compression, name) in [(3, "LZX"), (2, "Quantum"), (0x1503, "LZX"), (7, "unknown")] {
        let mut builder = one_file("a.txt");
        builder.compression = compression;
        let dir = tempfile::tempdir().unwrap();
        let input = write(dir.path(), "in.cab", &builder.build());
        match read_all(&input) {
            Err(ReadError::Unsupported(message)) => {
                assert!(message.contains(name), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn unsafe_names_refuse_the_whole_cabinet() {
    for (name, kind) in [
        ("..\\evil.txt", "archive-name-parent"),
        ("docs\\..\\..\\evil.txt", "archive-name-parent"),
        ("\\evil.txt", "archive-name-absolute"),
        ("C:\\evil.txt", "archive-name-drive"),
    ] {
        assert_eq!(refusal_kind(&one_file(name)), kind, "{name}");
    }
}

#[test]
fn duplicate_names_refuse_the_cabinet() {
    let mut builder = one_file("a.txt");
    builder.files.push(CabFile {
        name: "a.txt",
        folder: 0,
        offset: 5,
        size: 0,
    });
    assert_eq!(refusal_kind(&builder), "archive-name-duplicate");
}
