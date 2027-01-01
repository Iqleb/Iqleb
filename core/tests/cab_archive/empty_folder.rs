use iqleb_core::archive::ArchiveFormat;

use super::support::{damaged, list_output, read_all, repack_to, write, CabBuilder, CabFile};

const FIRST_FOLDER: usize = 36;
const SECOND_FOLDER: usize = 44;

fn file(name: &'static str, folder: u16, size: u32) -> CabFile {
    CabFile {
        name,
        folder,
        offset: 0,
        size,
    }
}

#[test]
fn a_cabinet_with_only_an_empty_file_is_read() {
    let bytes = CabBuilder::stored(vec![file("empty.txt", 0, 0)], b"").build();
    let dir = tempfile::tempdir().unwrap();
    let listed = read_all(&write(dir.path(), "in.cab", &bytes)).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].entry.name, b"empty.txt");
    assert!(listed[0].body.is_empty());
}

#[test]
fn an_empty_last_folder_does_not_hide_the_other_files() {
    let files = vec![file("a.txt", 0, 5), file("zz.txt", 1, 0)];
    let mut builder = CabBuilder::stored(files, b"hello");
    builder.folder_count = 2;
    let mut bytes = builder.build();
    let end = bytes.len() as u32;
    bytes[SECOND_FOLDER..SECOND_FOLDER + 4].copy_from_slice(&end.to_le_bytes());
    bytes[SECOND_FOLDER + 4..SECOND_FOLDER + 6].fill(0);
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.tar");
    let input = write(dir.path(), "in.cab", &bytes);
    repack_to(&input, &output, ArchiveFormat::Tar).unwrap();
    let bodies = list_output(&output).into_iter().map(|item| item.body);
    assert_eq!(bodies.collect::<Vec<_>>(), [&b"hello"[..], b""]);
}

#[test]
fn a_file_with_content_in_an_empty_folder_is_damaged() {
    let bytes = CabBuilder::stored(vec![file("a.txt", 0, 5)], b"").build();
    assert!(damaged(&bytes).contains("runs past"));
}

#[test]
fn a_folder_beyond_the_end_is_damaged() {
    let mut bytes = CabBuilder::stored(vec![file("a.txt", 0, 0)], b"").build();
    let beyond = bytes.len() as u32 + 1;
    bytes[FIRST_FOLDER..FIRST_FOLDER + 4].copy_from_slice(&beyond.to_le_bytes());
    assert!(damaged(&bytes).contains("beyond the end"));
    let end = beyond - 1;
    bytes[FIRST_FOLDER..FIRST_FOLDER + 4].copy_from_slice(&end.to_le_bytes());
    bytes[FIRST_FOLDER + 4] = 1;
    assert!(damaged(&bytes).contains("beyond the end"));
}
