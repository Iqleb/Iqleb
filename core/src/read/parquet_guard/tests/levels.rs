use super::super::levels::{
    body_agrees as agrees, header_agrees, inflate, v2_levels_agree, ColumnShape,
    MAX_CHECKED_PAGE_BYTES,
};
use super::super::page_header::PageHeaderLite;
use super::super::pages::page_body_agrees;
use super::support::{page, shape, uleb, PLAIN};
use flate2::write::GzEncoder;
use parquet::basic::{Compression, PageType, Type as PhysicalType};
use std::io::{Cursor, Write};
use std::path::Path;

const BYTE_STREAM_SPLIT: i32 = 9;
const PLAIN_DICTIONARY: i32 = 2;
const RLE_DICTIONARY: i32 = 8;

fn v2(num_values: i32, definition: i32, repetition: i32) -> PageHeaderLite {
    PageHeaderLite {
        v2_level_lengths: Some([definition, repetition]),
        ..page(PageType::DATA_PAGE_V2, num_values, 8, 100)
    }
}

fn rle_run(count: usize, value: u8) -> Vec<u8> {
    let mut out = Vec::new();
    uleb((count << 1) as u64, &mut out);
    out.push(value);
    out
}

fn wide_run(count: usize, value_bytes: usize) -> Vec<u8> {
    let mut out = rle_run(count, 0);
    out.extend(vec![0; value_bytes - 1]);
    out
}

fn prefixed(stream: &[u8]) -> Vec<u8> {
    let mut out = (stream.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(stream);
    out
}

#[test]
fn a_v2_page_must_carry_levels_for_a_column_that_has_them() {
    let optional = shape(PhysicalType::INT64, 1, 0);
    let nested = shape(PhysicalType::INT64, 2, 1);
    let required = shape(PhysicalType::INT64, 0, 0);
    assert!(header_agrees(&v2(5, 2, 0), &optional));
    assert!(!header_agrees(&v2(5, 0, 0), &optional));
    assert!(header_agrees(&v2(5, 2, 3), &nested));
    assert!(!header_agrees(&v2(5, 2, 0), &nested));
    assert!(!header_agrees(&v2(5, 0, 3), &nested));
    assert!(header_agrees(&v2(5, 0, 0), &required));
    assert!(header_agrees(&v2(5, 3, 2), &required));
    assert!(header_agrees(&v2(0, 0, 0), &optional));
}

#[test]
fn the_levels_of_a_v2_page_count_against_the_size_of_its_plain_values() {
    let required = shape(PhysicalType::INT64, 0, 0);
    let plain = |size, definition, repetition| PageHeaderLite {
        encoding: Some(PLAIN),
        uncompressed_page_size: size,
        ..v2(4, definition, repetition)
    };
    assert!(header_agrees(&plain(32, 0, 0), &required));
    assert!(header_agrees(&plain(35, 1, 2), &required));
    assert!(!header_agrees(&plain(36, 1, 2), &required));
    assert!(!header_agrees(&plain(34, 1, 2), &required));
}

#[test]
fn a_plain_fixed_width_page_of_a_required_column_must_hold_exactly_its_values() {
    let required = shape(PhysicalType::INT64, 0, 0);
    let plain = |count, size| page(PageType::DATA_PAGE, count, PLAIN, size);
    assert!(header_agrees(&plain(4, 32), &required));
    assert!(!header_agrees(&plain(4, 33), &required));
    assert!(!header_agrees(&plain(4, 31), &required));
    let flags = shape(PhysicalType::BOOLEAN, 0, 0);
    assert!(header_agrees(&plain(9, 2), &flags));
    assert!(!header_agrees(&plain(9, 3), &flags));
    assert!(!header_agrees(&plain(9, 1), &flags));
    let fixed = shape(PhysicalType::FIXED_LEN_BYTE_ARRAY, 0, 0);
    assert!(header_agrees(&plain(3, 12), &fixed));
    assert!(!header_agrees(&plain(3, 13), &fixed));
    let wide = shape(PhysicalType::INT96, 0, 0);
    assert!(header_agrees(&plain(2, 24), &wide));
    assert!(!header_agrees(&plain(2, 25), &wide));
}

#[test]
fn pages_the_header_cannot_judge_agree() {
    let required = shape(PhysicalType::INT64, 0, 0);
    let optional = shape(PhysicalType::INT64, 1, 0);
    let plain = |count, size| page(PageType::DATA_PAGE, count, PLAIN, size);
    assert!(header_agrees(&plain(4, 999), &optional));
    assert!(header_agrees(&plain(0, 999), &required));
    assert!(header_agrees(
        &plain(4, 999),
        &shape(PhysicalType::BYTE_ARRAY, 0, 0)
    ));
    assert!(header_agrees(
        &page(PageType::DATA_PAGE, 4, RLE_DICTIONARY, 999),
        &required
    ));
    assert!(header_agrees(
        &page(PageType::DICTIONARY_PAGE, 4, PLAIN, 999),
        &required
    ));
}

fn packed_levels(values: &[u8], width: usize) -> Vec<u8> {
    let mut bytes = vec![0u8; (values.len() / 8) * width];
    for (index, value) in values.iter().enumerate() {
        for bit in 0..width {
            let position = index * width + bit;
            bytes[position / 8] |= (value >> bit & 1) << (position % 8);
        }
    }
    let mut run = vec![((values.len() / 8) << 1 | 1) as u8];
    run.extend(bytes);
    run
}

#[test]
fn a_required_plain_body_must_be_exactly_its_values() {
    let required = shape(PhysicalType::INT32, 0, 0);
    let header = page(PageType::DATA_PAGE, 3, PLAIN, 12);
    assert!(agrees(&[0; 12], &header, &required));
    assert!(!agrees(&[0; 13], &header, &required));
    assert!(!agrees(&[0; 11], &header, &required));
}

#[test]
fn an_optional_plain_body_holds_one_value_per_level_at_the_maximum() {
    let optional = shape(PhysicalType::INT32, 1, 0);
    let header = page(PageType::DATA_PAGE, 5, PLAIN, 0);
    let page_of = |levels: &[u8], values: usize| {
        let mut bytes = prefixed(levels);
        bytes.extend(vec![0; values]);
        bytes
    };
    assert!(agrees(&page_of(&rle_run(5, 1), 20), &header, &optional));
    assert!(!agrees(&page_of(&rle_run(5, 1), 21), &header, &optional));
    assert!(!agrees(&page_of(&rle_run(5, 1), 19), &header, &optional));
    assert!(agrees(&page_of(&rle_run(5, 0), 0), &header, &optional));
    assert!(!agrees(&page_of(&rle_run(5, 0), 4), &header, &optional));
    let mixed = [rle_run(2, 1), rle_run(1, 0), rle_run(2, 1)].concat();
    assert!(agrees(&page_of(&mixed, 16), &header, &optional));
    assert!(!agrees(&page_of(&mixed, 20), &header, &optional));
    assert!(agrees(&page_of(&rle_run(256, 1), 20), &header, &optional));
    let extra = [rle_run(5, 1), rle_run(1, 1)].concat();
    assert!(!agrees(&page_of(&extra, 20), &header, &optional));
    let padded = [rle_run(5, 1), rle_run(0, 7)].concat();
    assert!(agrees(&page_of(&padded, 20), &header, &optional));
    let split = [rle_run(4, 1), rle_run(1, 1)].concat();
    assert!(agrees(&page_of(&split, 20), &header, &optional));
    assert!(!agrees(&page_of(&rle_run(4, 1), 20), &header, &optional));
    assert!(!agrees(&page_of(&rle_run(2, 2), 20), &header, &optional));
    assert!(!agrees(&page_of(&[], 20), &header, &optional));
    assert!(!agrees(&[0, 0, 0], &header, &optional));
    let mut overlong = (100u32).to_le_bytes().to_vec();
    overlong.extend(rle_run(5, 1));
    assert!(!agrees(&overlong, &header, &optional));
    let mut cut = prefixed(&rle_run(5, 1));
    cut.truncate(cut.len() - 1);
    assert!(!agrees(&cut, &header, &optional));
}

#[test]
fn a_bit_packed_level_run_is_unpacked_and_its_maximum_counted() {
    let header = page(PageType::DATA_PAGE, 8, PLAIN, 0);
    let page_of = |max_level: i16, levels: &[u8], values: usize| {
        let width = (16 - max_level.leading_zeros()) as usize;
        let mut bytes = prefixed(&packed_levels(levels, width));
        bytes.extend(vec![0; values]);
        agrees(&bytes, &header, &shape(PhysicalType::INT32, max_level, 0))
    };
    assert!(page_of(1, &[1, 1, 0, 1, 1, 1, 0, 1], 24));
    assert!(!page_of(1, &[1, 1, 0, 1, 1, 1, 0, 1], 32));
    assert!(page_of(3, &[3, 2, 1, 0, 3, 3, 0, 0], 12));
    assert!(!page_of(3, &[3, 2, 1, 0, 3, 3, 0, 0], 16));
    assert!(page_of(4, &[4, 4, 4, 4, 4, 4, 4, 4], 32));
    assert!(page_of(2, &[2, 1, 1, 1, 1, 1, 1, 1], 4));
    assert!(!page_of(2, &[3, 1, 1, 1, 1, 1, 1, 1], 28));
    let mut short = prefixed(&[3, 0xff]);
    short.extend([0; 32]);
    assert!(!agrees(&short, &header, &shape(PhysicalType::INT32, 4, 0)));
}

#[test]
fn a_list_page_holds_a_repetition_run_then_a_definition_run() {
    let list = shape(PhysicalType::INT32, 2, 1);
    let header = page(PageType::DATA_PAGE, 6, PLAIN, 0);
    let mut body = prefixed(&rle_run(6, 0));
    body.extend(prefixed(&rle_run(6, 2)));
    body.extend([0; 24]);
    assert!(agrees(&body, &header, &list));
    let mut short = prefixed(&rle_run(5, 0));
    short.extend(prefixed(&rle_run(6, 2)));
    short.extend([0; 24]);
    assert!(!agrees(&short, &header, &list));
    let mut wild = prefixed(&rle_run(6, 2));
    wild.extend(prefixed(&rle_run(6, 2)));
    wild.extend([0; 24]);
    assert!(!agrees(&wild, &header, &list));
    let mut missing = prefixed(&rle_run(6, 0));
    missing.extend([0; 3]);
    assert!(!agrees(&missing, &header, &list));
}

#[test]
fn a_plain_byte_array_body_is_one_length_prefixed_entry_per_present_value() {
    let required = shape(PhysicalType::BYTE_ARRAY, 0, 0);
    let header = page(PageType::DATA_PAGE, 3, PLAIN, 0);
    let entries = |count: usize| {
        (0..count)
            .flat_map(|i| prefixed(&vec![b'x'; i]))
            .collect::<Vec<_>>()
    };
    assert!(agrees(&entries(3), &header, &required));
    assert!(!agrees(&entries(2), &header, &required));
    assert!(!agrees(&entries(4), &header, &required));
    let mut cut = entries(3);
    cut.pop();
    assert!(!agrees(&cut, &header, &required));
    let mut stub = entries(3);
    stub.extend([1, 0]);
    assert!(!agrees(&stub, &header, &required));
    let optional = shape(PhysicalType::BYTE_ARRAY, 1, 0);
    let page_of = |count| {
        let mut bytes = prefixed(&[rle_run(1, 0), rle_run(2, 1)].concat());
        bytes.extend(entries(count));
        bytes
    };
    assert!(agrees(&page_of(2), &header, &optional));
    assert!(!agrees(&page_of(3), &header, &optional));
    assert!(!agrees(&page_of(1), &header, &optional));
}

#[test]
fn a_dictionary_index_page_is_a_bit_width_then_one_in_range_index_per_present_value() {
    let required = shape(PhysicalType::INT64, 0, 0);
    for encoding in [PLAIN_DICTIONARY, RLE_DICTIONARY] {
        let header = page(PageType::DATA_PAGE, 10, encoding, 0);
        let indices = |width: u8, run: Vec<u8>| {
            let mut bytes = vec![width];
            bytes.extend(run);
            bytes
        };
        assert!(agrees(&indices(3, rle_run(10, 1)), &header, &required));
        assert!(agrees(&indices(32, wide_run(10, 4)), &header, &required));
        assert!(!agrees(&indices(32, wide_run(10, 3)), &header, &required));
        assert!(!agrees(&indices(33, rle_run(10, 1)), &header, &required));
        assert!(!agrees(&indices(3, rle_run(9, 1)), &header, &required));
        assert!(agrees(&indices(3, rle_run(256, 1)), &header, &required));
        let optional = shape(PhysicalType::INT64, 1, 0);
        let page_of = |count| {
            let levels = [rle_run(3, 0), rle_run(7, 1)].concat();
            let mut bytes = prefixed(&levels);
            bytes.extend(indices(3, rle_run(count, 1)));
            bytes
        };
        assert!(agrees(&page_of(7), &header, &optional));
        assert!(agrees(&page_of(256), &header, &optional));
        assert!(!agrees(&page_of(6), &header, &optional));
        let bounded = |entries| {
            let shape = ColumnShape {
                dictionary_entries: entries,
                ..required
            };
            agrees(&indices(3, rle_run(10, 5)), &header, &shape)
        };
        assert!(bounded(Some(6)));
        assert!(!bounded(Some(5)));
        assert!(bounded(None));
        assert!(!agrees(&[], &header, &required));
        assert!(!agrees(&indices(3, vec![0x80]), &header, &required));
        assert!(!agrees(&indices(3, vec![0xff; 11]), &header, &required));
        let nothing = [rle_run(10, 0)].concat();
        assert!(agrees(&prefixed(&nothing), &header, &optional));
    }
}

#[test]
fn encodings_the_body_check_does_not_read_agree() {
    let required = shape(PhysicalType::INT64, 0, 0);
    let header = page(PageType::DATA_PAGE, 3, 5, 0);
    assert!(agrees(&[0; 99], &header, &required));
}

fn encoded(codec: Compression, bytes: &[u8]) -> Vec<u8> {
    match codec {
        Compression::SNAPPY => snap::raw::Encoder::new().compress_vec(bytes).unwrap(),
        Compression::LZ4_RAW => lz4_flex::block::compress(bytes),
        Compression::ZSTD(_) => zstd::bulk::compress(bytes, 1).unwrap(),
        _ => {
            let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
    }
}

#[test]
fn a_page_is_inflated_only_to_exactly_its_declared_size() {
    let text = b"the quick brown fox jumps over the lazy dog ".repeat(20);
    for codec in [
        Compression::SNAPPY,
        Compression::LZ4_RAW,
        Compression::ZSTD(Default::default()),
        Compression::GZIP(Default::default()),
    ] {
        let packed = encoded(codec, &text);
        assert_eq!(
            inflate(codec, packed.clone(), text.len()),
            Some(text.clone())
        );
        assert_eq!(inflate(codec, packed.clone(), text.len() + 1), None);
        assert_eq!(inflate(codec, packed, text.len() - 1), None);
        assert_eq!(
            inflate(codec, vec![0xde, 0xad, 0xbe, 0xef], text.len()),
            None
        );
    }
    let declares_four_gibibytes = vec![0xff, 0xff, 0xff, 0xff, 0x0f, 0, 0];
    assert_eq!(
        inflate(Compression::SNAPPY, declares_four_gibibytes, 100),
        None
    );
    assert_eq!(
        inflate(Compression::UNCOMPRESSED, vec![1, 2, 3], 3),
        Some(vec![1, 2, 3])
    );
    assert_eq!(inflate(Compression::UNCOMPRESSED, vec![1, 2, 3], 4), None);
    assert_eq!(
        inflate(Compression::BROTLI(Default::default()), vec![1, 2, 3], 3),
        None
    );
}

fn disagreeing_page(size: usize) -> PageHeaderLite {
    page(PageType::DATA_PAGE, 1, PLAIN, size as i32)
}

fn checked(size: usize, stored: Vec<u8>, codec: Compression) -> Option<bool> {
    let compressed = stored.len();
    let mut file = Cursor::new(stored);
    let mut header = disagreeing_page(size);
    header.compressed_page_size = compressed as i32;
    page_body_agrees(
        Path::new("t.parquet"),
        &mut file,
        0,
        compressed as u64,
        &header,
        codec,
        &shape(PhysicalType::INT64, 0, 0),
    )
    .unwrap()
}

#[test]
fn only_pages_up_to_the_cap_are_read_and_checked() {
    let cap = MAX_CHECKED_PAGE_BYTES as usize;
    assert_eq!(
        checked(cap, vec![0; cap], Compression::UNCOMPRESSED),
        Some(false)
    );
    assert_eq!(
        checked(cap + 1, vec![0; cap + 1], Compression::UNCOMPRESSED),
        None
    );
    let packed = encoded(Compression::SNAPPY, &vec![0u8; cap]);
    assert_eq!(
        checked(cap, packed.clone(), Compression::SNAPPY),
        Some(false)
    );
    assert_eq!(checked(cap + 1, packed.clone(), Compression::SNAPPY), None);
    assert_eq!(
        checked(cap, packed, Compression::BROTLI(Default::default())),
        Some(true)
    );
    assert_eq!(
        checked(8, vec![0; cap + 1], Compression::UNCOMPRESSED),
        None
    );
    assert_eq!(
        checked(8, vec![0; 8], Compression::UNCOMPRESSED),
        Some(true)
    );
}

#[test]
fn a_v2_page_holds_its_level_runs_unprefixed_before_its_values() {
    let list = shape(PhysicalType::INT32, 2, 1);
    let page_of = |repetition: &[u8], definition: &[u8]| {
        let mut header = v2(6, definition.len() as i32, repetition.len() as i32);
        header.num_values = Some(6);
        let levels = [repetition, definition].concat();
        v2_levels_agree(&levels, &header, &list)
    };
    assert!(page_of(&rle_run(6, 0), &rle_run(6, 2)));
    assert!(page_of(&rle_run(256, 0), &rle_run(6, 2)));
    assert!(!page_of(
        &[rle_run(6, 0), rle_run(1, 0)].concat(),
        &rle_run(6, 2)
    ));
    assert!(!page_of(&rle_run(5, 0), &rle_run(6, 2)));
    assert!(!page_of(&rle_run(6, 2), &rle_run(6, 2)));
    assert!(!page_of(&rle_run(6, 0), &rle_run(6, 3)));
    let optional = shape(PhysicalType::INT32, 1, 0);
    let flat = v2(4, 2, 0);
    assert!(v2_levels_agree(&rle_run(4, 1), &flat, &optional));
    assert!(!v2_levels_agree(
        &rle_run(4, 1),
        &flat,
        &shape(PhysicalType::INT32, 0, 0)
    ));
    assert!(v2_levels_agree(
        &[],
        &v2(4, 0, 0),
        &shape(PhysicalType::INT32, 0, 0)
    ));
    assert!(!v2_levels_agree(&rle_run(4, 1), &v2(4, 9, 0), &optional));
    assert!(v2_levels_agree(
        &[],
        &page(PageType::DATA_PAGE, 4, PLAIN, 0),
        &optional
    ));
    assert!(!v2_levels_agree(&rle_run(4, 1), &v2(4, -2, 0), &optional));
    let required = shape(PhysicalType::INT32, 0, 0);
    let redundant =
        |stream: &[u8]| v2_levels_agree(stream, &v2(4, stream.len() as i32, 0), &required);
    assert!(redundant(&[8]));
    assert!(!redundant(&[6]));
    assert!(!redundant(&[10]));
    assert!(!redundant(&[9]));
    assert!(!redundant(&[8, 1]));
    assert!(!redundant(&[0x88]));
    let run_of = |run: usize, values: i32| {
        let mut stream = rle_run(run, 0);
        stream.pop();
        v2_levels_agree(&stream, &v2(values, stream.len() as i32, 0), &required)
    };
    assert!(run_of(200, 200));
    assert!(!run_of(199, 200));
    assert!(!run_of(201, 200));
}

#[test]
fn a_writer_that_pads_its_value_bytes_is_not_held_to_their_exact_size() {
    let padded = ColumnShape {
        padded_values: true,
        ..shape(PhysicalType::INT64, 0, 0)
    };
    let plain = page(PageType::DATA_PAGE, 4, PLAIN, 40);
    assert!(header_agrees(&plain, &padded));
    assert!(agrees(&[0; 40], &plain, &padded));
    let bytes = ColumnShape {
        padded_values: true,
        ..shape(PhysicalType::BYTE_ARRAY, 0, 0)
    };
    assert!(agrees(&prefixed(b"ab"), &plain, &bytes));
    let optional = ColumnShape {
        padded_values: true,
        ..shape(PhysicalType::INT64, 1, 0)
    };
    assert!(!agrees(&[0, 0, 0], &plain, &optional));
    let unpadded = shape(PhysicalType::INT64, 0, 0);
    assert!(!header_agrees(
        &page(PageType::DATA_PAGE, 4, PLAIN, 41),
        &unpadded
    ));
}

#[test]
fn a_byte_stream_split_page_holds_exactly_its_present_values() {
    let required = shape(PhysicalType::DOUBLE, 0, 0);
    let split = |count, size| page(PageType::DATA_PAGE, count, BYTE_STREAM_SPLIT, size);
    assert!(header_agrees(&split(4, 32), &required));
    assert!(!header_agrees(&split(4, 33), &required));
    assert!(!header_agrees(&split(4, 31), &required));
    let header = split(3, 0);
    assert!(agrees(&[0; 24], &header, &required));
    assert!(!agrees(&[0; 25], &header, &required));
    assert!(!agrees(&[0; 23], &header, &required));
    let optional = shape(PhysicalType::DOUBLE, 1, 0);
    let mut page_of = prefixed(&[rle_run(1, 0), rle_run(2, 1)].concat());
    page_of.extend([0; 16]);
    assert!(agrees(&page_of, &header, &optional));
    page_of.push(0);
    assert!(!agrees(&page_of, &header, &optional));
    let bytes = shape(PhysicalType::BYTE_ARRAY, 0, 0);
    assert!(header_agrees(&split(4, 999), &bytes));
    assert!(agrees(&[0; 5], &header, &bytes));
}
