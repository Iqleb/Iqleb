use iqleb_core::archive::ReadError;

use super::support::{file, folder, read_all, repack_to, write, Image};
use iqleb_core::archive::ArchiveFormat;

#[test]
fn a_udf_only_image_is_refused_by_name() {
    let mut sectors = vec![0_u8; 20 * 2048];
    sectors[16 * 2048 + 1..16 * 2048 + 6].copy_from_slice(b"BEA01");
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "udf.iso", &sectors);
    match read_all(&path) {
        Err(ReadError::Unsupported(message)) => assert!(message.contains("UDF"), "{message}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_file_without_volume_descriptors_is_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "junk.iso", &vec![7_u8; 40 * 2048]);
    assert!(matches!(read_all(&path), Err(ReadError::Damaged(_))));
    let path = write(dir.path(), "short.iso", b"tiny");
    assert!(matches!(read_all(&path), Err(ReadError::Damaged(_))));
}

#[test]
fn interleaved_files_are_refused() {
    let mut node = file("A.TXT;1", 19, 4);
    node.unit = 2;
    let image = Image::new(&[node], 18);
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "i.iso", &image.bytes());
    assert!(matches!(read_all(&path), Err(ReadError::Unsupported(_))));
}

#[test]
fn unsafe_names_refuse_the_image() {
    for (name, kind) in [
        ("..", "archive-name-parent"),
        ("A/../B", "archive-name-parent"),
    ] {
        let mut image = Image::new(&[file(name, 19, 4)], 18);
        image.put(19, b"data".to_vec());
        let dir = tempfile::tempdir().unwrap();
        let path = write(dir.path(), "n.iso", &image.bytes());
        let failure = repack_to(&path, &dir.path().join("o.zip"), ArchiveFormat::Zip);
        match failure {
            Err(failure) => assert_eq!(failure.kind, kind, "{name}"),
            Ok(_) => panic!("{name} was accepted"),
        }
    }
}

#[test]
fn a_clean_image_repacks() {
    let mut image = Image::new(&[file("A.TXT;1", 19, 4), folder("SUB", 20)], 18);
    image.put(19, b"data".to_vec());
    image.directory(20, 18, &[file("B.TXT;1", 21, 2)]);
    image.put(21, b"hi".to_vec());
    let dir = tempfile::tempdir().unwrap();
    let path = write(dir.path(), "ok.iso", &image.bytes());
    let listed = read_all(&path).unwrap();
    let names: Vec<_> = listed.iter().map(|item| item.name()).collect();
    assert_eq!(names, ["A.TXT", "SUB", "SUB/B.TXT"]);
    assert_eq!(listed[2].body, b"hi");
    assert!(repack_to(&path, &dir.path().join("o.zip"), ArchiveFormat::Zip).is_ok());
}
