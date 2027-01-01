use iqleb_core::archive::{ArchiveFormat, ReadError};

use super::support::{damaged, fixture, read_all, repack_to, write, CabBuilder, CabFile};

fn file(name: &'static str, offset: u32, size: u32) -> CabFile {
    CabFile {
        name,
        folder: 0,
        offset,
        size,
    }
}

#[test]
fn files_out_of_folder_order_are_refused() {
    let builder = CabBuilder::stored(vec![file("b", 5, 5), file("a", 0, 5)], b"helloworld");
    assert!(damaged(&builder.build()).contains("folder order"));
}

#[test]
fn overlapping_files_are_refused() {
    let builder = CabBuilder::stored(vec![file("a", 0, 8), file("b", 4, 4)], b"helloworld");
    assert!(damaged(&builder.build()).contains("overlap"));
}

#[test]
fn folders_listed_backwards_are_refused() {
    let mut builder = CabBuilder::stored(vec![file("a", 0, 5), file("b", 0, 5)], b"hello");
    builder.folder_count = 2;
    builder.files[0].folder = 1;
    assert!(damaged(&builder.build()).contains("folder order"));
}

#[test]
fn a_file_naming_a_missing_folder_is_refused() {
    let mut builder = CabBuilder::stored(vec![file("a", 0, 5)], b"hello");
    builder.files[0].folder = 4;
    assert!(damaged(&builder.build()).contains("folder that does not exist"));
}

#[test]
fn a_file_longer_than_its_folder_is_damaged() {
    let builder = CabBuilder::stored(vec![file("a", 0, 50)], b"hello");
    assert!(damaged(&builder.build()).contains("runs past"));
}

#[test]
fn a_wrong_block_checksum_is_damaged() {
    let mut bytes = CabBuilder::stored(vec![file("a", 0, 5)], b"hello").build();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.cab", &bytes);
    assert!(matches!(read_all(&input), Err(ReadError::Damaged(_))));
}

#[test]
fn a_block_larger_than_the_format_allows_is_damaged() {
    let mut builder = CabBuilder::stored(vec![file("a", 0, 5)], b"hello");
    builder.checksum = false;
    let mut bytes = builder.build();
    let data = bytes.len() - 5 - 8;
    bytes[data + 6..data + 8].copy_from_slice(&0xffff_u16.to_le_bytes());
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.cab", &bytes);
    assert!(matches!(read_all(&input), Err(ReadError::Damaged(_))));
}

#[test]
fn a_cabinet_larger_than_its_file_is_cut_short() {
    let bytes = std::fs::read(fixture("mszip.cab")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.cab", &bytes[..bytes.len() - 10]);
    assert!(matches!(read_all(&input), Err(ReadError::Damaged(_))));
}

#[test]
fn declared_sizes_beyond_the_total_limit_refuse_before_any_body_is_read() {
    let files = (0..20)
        .map(|index| CabFile {
            name: Box::leak(format!("f{index}").into_boxed_str()),
            folder: 0,
            offset: index * 0x0800_0000,
            size: 0x0800_0000,
        })
        .collect();
    let mut builder = CabBuilder::stored(files, b"hello");
    builder.files.iter_mut().for_each(|f| f.size = 0xffff_fff0);
    builder
        .files
        .iter_mut()
        .enumerate()
        .for_each(|(i, f)| f.folder = i as u16);
    builder.folder_count = 20;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.cab", &builder.build());
    let error = repack_to(&input, &dir.path().join("o.zip"), ArchiveFormat::Zip).unwrap_err();
    assert_eq!(error.kind, "archive-total-limit");
}

#[test]
fn a_corrupted_mszip_block_is_damaged_not_a_panic() {
    let mut bytes = std::fs::read(fixture("mszip.cab")).unwrap();
    let at = bytes.len() / 2;
    bytes[at] ^= 0x5a;
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "in.cab", &bytes);
    assert!(matches!(read_all(&input), Err(ReadError::Damaged(_))));
}

#[test]
fn every_prefix_of_a_cabinet_fails_cleanly() {
    let bytes = std::fs::read(fixture("mszip.cab")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for len in (0..bytes.len().min(600)).chain((600..bytes.len()).step_by(997)) {
        let input = write(dir.path(), "cut.cab", &bytes[..len]);
        assert!(read_all(&input).is_err(), "{len}");
    }
}

#[test]
fn single_byte_corruption_of_the_header_never_panics() {
    let bytes = std::fs::read(fixture("mszip.cab")).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for at in 0..200 {
        let mut copy = bytes.clone();
        copy[at] ^= 0xff;
        let input = write(dir.path(), "bad.cab", &copy);
        let _ = read_all(&input);
    }
}
