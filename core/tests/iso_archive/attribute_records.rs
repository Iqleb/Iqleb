use iqleb_core::archive::ReadError;

use super::support::{by_name, dir_record, dot, file, folder, read, Image, Node};

fn after_one_block(node: &Node) -> Vec<u8> {
    let mut record = dir_record(node);
    record[1] = 1;
    record
}

fn image_with(records: &[Vec<u8>]) -> Image {
    let mut image = Image::new(&[], 18);
    let root = [dot(18, 2048, 0), dot(18, 2048, 1), records.concat()];
    image.put(18, root.concat());
    image
}

#[test]
fn file_data_starts_after_the_attribute_record() {
    let mut first = file("BIG.BIN;1", 21, 4);
    first.flags = 0x80;
    let mut image = image_with(&[
        after_one_block(&file("A.TXT;1", 19, 4)),
        after_one_block(&first),
        after_one_block(&file("BIG.BIN;1", 23, 3)),
    ]);
    for (sector, bytes) in [
        (19, "EEEE"),
        (20, "data"),
        (21, "EEEE"),
        (22, "abcd"),
        (23, "EEEE"),
        (24, "efg"),
    ] {
        image.put(sector, bytes.into());
    }
    let listed = read(&image.bytes()).unwrap();
    assert_eq!(by_name(&listed, "A.TXT").body, b"data");
    assert_eq!(by_name(&listed, "BIG.BIN").body, b"abcdefg");
}

#[test]
fn directories_start_after_their_attribute_records() {
    let mut image = Image::new(&[], 19);
    image.sectors[16][157] = 1;
    image.sectors[16][158..162].copy_from_slice(&18_u32.to_le_bytes());
    let root = [
        dot(18, 2048, 0),
        dot(18, 2048, 1),
        after_one_block(&folder("SUB", 20)),
    ];
    image.put(18, vec![b'E'; 2048]);
    image.put(19, root.concat());
    image.put(20, vec![b'E'; 2048]);
    image.directory(21, 18, &[file("B.TXT;1", 22, 2)]);
    image.put(22, b"hi".to_vec());
    let listed = read(&image.bytes()).unwrap();
    assert_eq!(by_name(&listed, "SUB/B.TXT").body, b"hi");
}

#[test]
fn data_pushed_beyond_the_end_by_its_attribute_record_is_damaged() {
    let mut image = image_with(&[after_one_block(&file("A.TXT;1", 19, 4))]);
    image.put(19, b"EEEE".to_vec());
    let outcome = read(&image.bytes());
    assert!(matches!(outcome, Err(ReadError::Damaged(_))), "{outcome:?}");
}
