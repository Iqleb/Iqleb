use std::io::Write;

use flate2::{write::ZlibEncoder, Compression};
use iqleb_core::archive::{ArchiveFormat, ReadError};

use super::support::{
    both, by_name, dir_record, dot, file, list_output, read, repack_to, with_system_use, write,
    Image,
};

const BLOCK: usize = 32 * 1024;
const BODY_SECTOR: u32 = 19;
const MAGIC: [u8; 8] = [0x37, 0xe4, 0x53, 0x96, 0xc9, 0xdb, 0xd6, 0x07];

fn deflated(block: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(block).unwrap();
    encoder.finish().unwrap()
}

fn stored(size: usize, blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend((size as u32).to_le_bytes());
    bytes.extend([4, 15, 0, 0]);
    let mut at = 16 + 4 * (blocks.len() + 1);
    bytes.extend((at as u32).to_le_bytes());
    for block in blocks {
        at += block.len();
        bytes.extend((at as u32).to_le_bytes());
    }
    bytes.extend(blocks.concat());
    bytes
}

fn image(stored: &[u8], size: usize, algorithm: &[u8; 2], log2: u8) -> Vec<u8> {
    let mut field = b"ZF\x10\x01".to_vec();
    field.extend(algorithm);
    field.extend([4, log2]);
    field.extend(both(size as u32));
    let record = dir_record(&file("BIG.TXT;1", BODY_SECTOR, stored.len() as u32));
    let mut image = Image::new(&[], 18);
    image.put(
        18,
        [
            with_system_use(dot(18, 2048, 0), b"SP\x07\x01\xbe\xef\x00"),
            dot(18, 2048, 1),
            with_system_use(record, &[&b"NM\x0c\x01\x00big.txt"[..], &field].concat()),
        ]
        .concat(),
    );
    for (sector, bytes) in (BODY_SECTOR..).zip(stored.chunks(2048)) {
        image.put(sector, bytes.to_vec());
    }
    image.bytes()
}

fn assert_damaged(bytes: &[u8]) {
    let outcome = read(bytes);
    assert!(matches!(outcome, Err(ReadError::Damaged(_))), "{outcome:?}");
}

#[test]
fn a_zisofs_file_is_unpacked() {
    let text = b"hello world line\n".repeat(1000);
    let body = [&text[..], &vec![0; 2 * BLOCK - text.len()], b"the end"].concat();
    let blocks = [
        deflated(&body[..BLOCK]),
        Vec::new(),
        deflated(&body[2 * BLOCK..]),
    ];
    let bytes = image(&stored(body.len(), &blocks), body.len(), b"pz", 15);
    let listed = read(&bytes).unwrap();
    let item = by_name(&listed, "big.txt");
    assert_eq!(item.entry.size, body.len() as u64);
    assert_eq!(item.body, body);
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.tar");
    let input = write(dir.path(), "z.iso", &bytes);
    repack_to(&input, &output, ArchiveFormat::Tar).unwrap();
    assert_eq!(by_name(&list_output(&output), "big.txt").body, body);
}

#[test]
fn an_unknown_zisofs_form_is_refused_by_name() {
    let body = stored(5, &[deflated(b"hello")]);
    for (algorithm, log2) in [(b"PZ", 15), (b"pz", 14), (b"pz", 18), (b"pz", 255)] {
        match read(&image(&body, 5, algorithm, log2)) {
            Err(ReadError::Unsupported(message)) => {
                assert!(message.contains("'big.txt'"), "{message}");
                assert!(message.contains("zisofs"), "{message}");
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_zisofs_block_of_the_wrong_length_is_damaged() {
    for (size, block) in [(5, &b"hello!"[..]), (7, b"hello!"), (5, &[7; 2 * BLOCK])] {
        assert_damaged(&image(&stored(size, &[deflated(block)]), size, b"pz", 15));
    }
}

#[test]
fn a_zisofs_block_stored_in_far_more_bytes_than_it_needs_is_damaged() {
    for (padding, accepted) in [(BLOCK, true), (2 * BLOCK, false)] {
        let block = [deflated(b"hello"), vec![0; padding]].concat();
        let outcome = read(&image(&stored(5, &[block]), 5, b"pz", 15));
        assert_eq!(outcome.is_ok(), accepted, "{outcome:?}");
    }
}

#[test]
fn a_malformed_zisofs_file_is_damaged() {
    let good = stored(5, &[deflated(b"hello")]);
    let refuse = |edit: &dyn Fn(&mut Vec<u8>)| {
        let mut bytes = good.clone();
        edit(&mut bytes);
        assert_damaged(&image(&bytes, 5, b"pz", 15));
    };
    refuse(&|bytes| bytes[0] = 0);
    refuse(&|bytes| bytes[8] = 6);
    refuse(&|bytes| bytes[16..20].fill(0xff));
    refuse(&|bytes| bytes[20..24].fill(0xff));
    refuse(&|bytes| bytes.truncate(18));
    refuse(&|bytes| bytes[24..].fill(0xff));
}

#[test]
fn a_size_the_zisofs_blocks_do_not_hold_is_damaged() {
    let size = u32::MAX as usize;
    assert_damaged(&image(&stored(size, &[]), size, b"pz", 15));
}
