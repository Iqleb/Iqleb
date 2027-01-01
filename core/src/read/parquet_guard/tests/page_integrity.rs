use super::super::levels::ColumnShape;
use super::super::page_header::{read_page_header, PageHeaderLite};
use super::super::page_integrity::{
    delta_page_widest, is_delta_page, page_crc_matches, stored_size_agrees,
};
use super::super::pages::{delta_page_bytes, page_body_agrees};
use super::super::protocol::SliceProtocol;
use super::support::{page, shape, uleb, CountingReader, PLAIN};
use flate2::Crc;
use parquet::basic::{Compression, PageType, Type as PhysicalType};
use std::io::Cursor;
use std::path::Path;

const DELTA_BINARY_PACKED: i32 = 5;
const DELTA_LENGTH_BYTE_ARRAY: i32 = 6;
const DELTA_BYTE_ARRAY: i32 = 7;

fn crc_of(bytes: &[u8]) -> i32 {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum() as i32
}

fn checked(file: &[u8], at: u64, length: u64, expected: i32) -> bool {
    page_crc_matches(
        Path::new("t.parquet"),
        &mut Cursor::new(file.to_vec()),
        at,
        length,
        expected,
    )
    .unwrap()
}

#[test]
fn a_page_checksum_covers_exactly_the_body() {
    let file: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();
    let body = &file[10..150_010];
    assert!(checked(&file, 10, 150_000, crc_of(body)));
    assert!(!checked(&file, 10, 150_000, crc_of(body) ^ 1));
    assert!(!checked(&file, 11, 150_000, crc_of(body)));
    assert!(!checked(&file, 10, 149_999, crc_of(body)));
    assert!(!checked(&file, 10, 150_001, crc_of(body)));
    assert!(checked(&file, 10, 0, 0));
    assert!(!checked(&file, 10, 0, 1));
}

#[test]
fn a_checksum_is_compared_as_an_unsigned_value() {
    let file = vec![7u8; 64];
    let crc = crc_of(&file);
    assert!(checked(&file, 0, 64, crc));
    let high_bit = (0..4096u32).find_map(|salt| {
        let bytes: Vec<u8> = (0..64).map(|i| (i as u32 * 13 + salt) as u8).collect();
        (crc_of(&bytes) < 0).then_some(bytes)
    });
    let bytes = high_bit.unwrap();
    assert!(checked(&bytes, 0, 64, crc_of(&bytes)));
}

#[test]
fn a_page_cut_off_by_the_end_of_the_file_does_not_match() {
    let file = vec![1u8; 32];
    assert!(!checked(&file, 0, 64, crc_of(&file)));
}

fn header(type_: PageType, encoding: i32, num_values: i32, size: usize) -> PageHeaderLite {
    page(type_, num_values, encoding, size as i32)
}

fn lengths_stream(first: u64, count: u64) -> Vec<u8> {
    let mut out = vec![];
    uleb(128, &mut out);
    uleb(4, &mut out);
    uleb(count, &mut out);
    uleb(first, &mut out);
    if count > 1 {
        out.push(0);
        out.extend([0; 4]);
    }
    out
}

fn delta_byte_array_values(first_prefix: u64) -> Vec<u8> {
    let mut values = lengths_stream(first_prefix, 1);
    values.extend(lengths_stream(6, 1));
    values.extend(b"abcdef");
    values
}

fn level_prefixed(levels: &[&[u8]], values: &[u8]) -> Vec<u8> {
    let mut page = Vec::new();
    for stream in levels {
        page.extend((stream.len() as u32).to_le_bytes());
        page.extend(*stream);
    }
    page.extend(values);
    page
}

fn agrees(page: Vec<u8>, header: &PageHeaderLite, codec: Compression, shape: &ColumnShape) -> bool {
    delta_page_widest(page, header, codec, shape).is_some()
}

fn stored_agrees(page: Vec<u8>, header: &PageHeaderLite, shape: &ColumnShape) -> bool {
    agrees(page, header, Compression::UNCOMPRESSED, shape)
}

#[test]
fn only_the_three_delta_encodings_are_delta_pages() {
    for encoding in [
        DELTA_BINARY_PACKED,
        DELTA_LENGTH_BYTE_ARRAY,
        DELTA_BYTE_ARRAY,
    ] {
        assert!(is_delta_page(&header(PageType::DATA_PAGE, encoding, 1, 1)));
    }
    for encoding in [PLAIN, 2, 4, 8, 9] {
        assert!(!is_delta_page(&header(PageType::DATA_PAGE, encoding, 1, 1)));
    }
    let mut none = header(PageType::DATA_PAGE, PLAIN, 1, 1);
    none.encoding = None;
    assert!(!is_delta_page(&none));
}

#[test]
fn a_version_1_delta_byte_array_page_is_judged_on_its_values() {
    let byte_array = shape(PhysicalType::BYTE_ARRAY, 0, 0);
    for (prefix, expected) in [(0, true), (1, false)] {
        let page = delta_byte_array_values(prefix);
        let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, page.len());
        assert_eq!(stored_agrees(page, &head, &byte_array), expected);
    }
}

#[test]
fn version_1_levels_are_skipped_before_the_values() {
    let optional = shape(PhysicalType::BYTE_ARRAY, 1, 1);
    for (prefix, expected) in [(0, true), (1, false)] {
        let page = level_prefixed(&[&[2, 1], &[2, 1, 7]], &delta_byte_array_values(prefix));
        let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, page.len());
        assert_eq!(stored_agrees(page, &head, &optional), expected);
    }
    let definition_only = shape(PhysicalType::BYTE_ARRAY, 1, 0);
    let page = level_prefixed(&[&[2, 1]], &delta_byte_array_values(1));
    let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, page.len());
    assert!(!stored_agrees(page, &head, &definition_only));
    let repetition_only = shape(PhysicalType::BYTE_ARRAY, 0, 1);
    let page = level_prefixed(&[&[2, 1]], &delta_byte_array_values(1));
    let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, page.len());
    assert!(!stored_agrees(page, &head, &repetition_only));
}

#[test]
fn a_page_whose_levels_run_past_its_end_cannot_be_judged() {
    let optional = shape(PhysicalType::BYTE_ARRAY, 1, 0);
    let page = vec![99, 0, 0, 0, 1];
    let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, page.len());
    assert!(stored_agrees(page, &head, &optional));
    let short = vec![1, 0];
    let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, short.len());
    assert!(stored_agrees(short, &head, &optional));
}

#[test]
fn a_compressed_version_1_page_is_inflated_before_it_is_judged() {
    let byte_array = shape(PhysicalType::BYTE_ARRAY, 0, 0);
    for (prefix, expected) in [(0, true), (1, false)] {
        let values = delta_byte_array_values(prefix);
        let packed = snap::raw::Encoder::new().compress_vec(&values).unwrap();
        let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, values.len());
        assert_eq!(
            agrees(packed, &head, Compression::SNAPPY, &byte_array),
            expected
        );
    }
    let values = delta_byte_array_values(1);
    let mut head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, values.len() + 1);
    head.compressed_page_size = values.len() as i32;
    assert!(agrees(values, &head, Compression::SNAPPY, &byte_array));
}

#[test]
fn a_version_2_page_keeps_its_levels_outside_the_compressed_values() {
    let optional = shape(PhysicalType::BYTE_ARRAY, 1, 0);
    for (prefix, expected) in [(0, true), (1, false)] {
        let values = delta_byte_array_values(prefix);
        let packed = snap::raw::Encoder::new().compress_vec(&values).unwrap();
        let mut page = vec![2, 1];
        page.extend(&packed);
        let mut head = header(
            PageType::DATA_PAGE_V2,
            DELTA_BYTE_ARRAY,
            1,
            values.len() + 2,
        );
        head.v2_levels_byte_length = Some(2);
        head.v2_level_lengths = Some([2, 0]);
        assert_eq!(
            agrees(page, &head, Compression::SNAPPY, &optional),
            expected
        );
    }
}

#[test]
fn a_version_2_page_flagged_uncompressed_is_read_as_stored_only_without_a_codec() {
    let optional = shape(PhysicalType::BYTE_ARRAY, 1, 0);
    for (prefix, expected) in [(0, true), (1, false)] {
        let values = delta_byte_array_values(prefix);
        let mut page = vec![2, 1];
        page.extend(&values);
        let mut head = header(PageType::DATA_PAGE_V2, DELTA_BYTE_ARRAY, 1, page.len());
        head.v2_levels_byte_length = Some(2);
        head.v2_level_lengths = Some([2, 0]);
        head.uncompressed_flag_at = Some(9);
        assert_eq!(stored_agrees(page.clone(), &head, &optional), expected);
        assert!(agrees(page, &head, Compression::SNAPPY, &optional));
    }
}

#[test]
fn a_version_2_page_with_a_size_smaller_than_its_levels_cannot_be_judged() {
    let optional = shape(PhysicalType::BYTE_ARRAY, 1, 0);
    let page = vec![2, 1, 0, 0];
    let mut head = header(PageType::DATA_PAGE_V2, DELTA_BYTE_ARRAY, 1, 1);
    head.v2_levels_byte_length = Some(2);
    head.v2_level_lengths = Some([2, 0]);
    assert!(agrees(page, &head, Compression::SNAPPY, &optional));
}

#[test]
fn each_delta_encoding_is_checked_against_the_physical_type_it_belongs_to() {
    let mut overwide = Vec::new();
    uleb(128, &mut overwide);
    uleb(4, &mut overwide);
    uleb(40, &mut overwide);
    uleb(0, &mut overwide);
    overwide.push(0);
    overwide.extend([40, 0, 0, 0]);
    overwide.extend(vec![0; 40 / 8 * 32]);
    let head = header(PageType::DATA_PAGE, DELTA_BINARY_PACKED, 40, overwide.len());
    let int32 = shape(PhysicalType::INT32, 0, 0);
    let int64 = shape(PhysicalType::INT64, 0, 0);
    let float = shape(PhysicalType::FLOAT, 0, 0);
    assert!(!stored_agrees(overwide.clone(), &head, &int32));
    assert!(stored_agrees(overwide.clone(), &head, &int64));
    assert!(stored_agrees(overwide, &head, &float));

    let negative = {
        let mut stream = Vec::new();
        uleb(128, &mut stream);
        uleb(4, &mut stream);
        uleb(2, &mut stream);
        uleb(2, &mut stream);
        stream.push(1);
        stream.extend([0; 4]);
        stream
    };
    let byte_array = shape(PhysicalType::BYTE_ARRAY, 0, 0);
    let head = header(
        PageType::DATA_PAGE,
        DELTA_LENGTH_BYTE_ARRAY,
        2,
        negative.len(),
    );
    assert!(!stored_agrees(negative.clone(), &head, &byte_array));
    assert!(stored_agrees(negative, &head, &int32));

    let fixed = shape(PhysicalType::FIXED_LEN_BYTE_ARRAY, 0, 0);
    let page = delta_byte_array_values(1);
    let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, page.len());
    assert!(!stored_agrees(page.clone(), &head, &fixed));
    assert!(stored_agrees(page, &head, &int32));
}

#[test]
fn a_page_declaring_no_values_allows_no_values() {
    let byte_array = shape(PhysicalType::BYTE_ARRAY, 0, 0);
    let page = delta_byte_array_values(0);
    let mut head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 0, page.len());
    assert!(!stored_agrees(page.clone(), &head, &byte_array));
    head.num_values = None;
    assert!(!stored_agrees(page, &head, &byte_array));
}

fn header_bytes(crc_field: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x15, 0x00, 0x15, 0x04, 0x15, 0x04];
    bytes.extend(crc_field);
    bytes.push(if crc_field.is_empty() { 0x2c } else { 0x1c });
    bytes.extend([0x15, 0x02, 0x15, 0x00, 0x00, 0x00]);
    bytes
}

fn parsed_crc(crc_field: &[u8]) -> Option<i32> {
    let bytes = header_bytes(crc_field);
    let mut protocol = SliceProtocol::new(&bytes);
    let header = read_page_header(&mut protocol).unwrap();
    assert_eq!(header.num_values, Some(1));
    assert_eq!(header.uncompressed_page_size, 2);
    header.crc
}

#[test]
fn a_page_header_crc_is_read_as_a_signed_thirty_two_bit_value() {
    assert_eq!(parsed_crc(&[]), None);
    assert_eq!(parsed_crc(&[0x15, 0x02]), Some(1));
    assert_eq!(parsed_crc(&[0x15, 0x01]), Some(-1));
    assert_eq!(
        parsed_crc(&[0x15, 0xfe, 0xff, 0xff, 0xff, 0x0f]),
        Some(i32::MAX)
    );
}

#[test]
fn a_crc_field_of_another_wire_type_is_skipped_as_before() {
    assert_eq!(parsed_crc(&[0x18, 0x01, b'x']), None);
    assert_eq!(parsed_crc(&[0x16, 0x02]), None);
}

fn body_verdict(
    file: Vec<u8>,
    compressed: u64,
    head: &PageHeaderLite,
) -> Result<Option<bool>, crate::IqlebError> {
    page_body_agrees(
        Path::new("t.parquet"),
        &mut Cursor::new(file),
        0,
        compressed,
        head,
        Compression::UNCOMPRESSED,
        &shape(PhysicalType::INT32, 1, 0),
    )
}

#[test]
fn a_page_over_the_checked_size_is_left_alone_whichever_of_its_two_sizes_is_over() {
    let limit = super::super::levels::MAX_CHECKED_PAGE_BYTES;
    let big_uncompressed = header(PageType::DATA_PAGE, PLAIN, 1, limit as usize + 1);
    assert_eq!(
        body_verdict(vec![0; 8], 4, &big_uncompressed).unwrap(),
        None
    );
    let big_compressed = header(PageType::DATA_PAGE, PLAIN, 1, 4);
    assert_eq!(
        body_verdict(vec![0; 8], limit + 1, &big_compressed).unwrap(),
        None
    );
}

fn delta_bytes(stored: usize, size: usize, budget: u64) -> Option<usize> {
    let mut head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, size);
    head.compressed_page_size = stored as i32;
    delta_page_bytes(
        Path::new("t.parquet"),
        &mut Cursor::new(vec![0; stored]),
        0,
        stored as u64,
        &head,
        budget,
    )
    .unwrap()
    .map(|raw| raw.len())
}

#[test]
fn a_delta_page_is_read_while_its_stored_and_inflated_bytes_fit_the_budget() {
    let two_mebibytes = 2 * 1024 * 1024;
    assert_eq!(delta_bytes(8, 8, 16), Some(8));
    assert_eq!(delta_bytes(8, 9, 16), None);
    assert_eq!(delta_bytes(9, 8, 16), None);
    assert_eq!(delta_bytes(8, 8, 15), None);
    assert_eq!(
        delta_bytes(two_mebibytes, two_mebibytes, 2 * two_mebibytes as u64),
        Some(two_mebibytes)
    );
    assert_eq!(
        delta_bytes(two_mebibytes + 1, two_mebibytes, 2 * two_mebibytes as u64),
        None
    );
}

#[test]
fn a_version_2_page_whose_level_streams_run_past_its_bytes_disagrees_with_its_header() {
    let mut head = header(PageType::DATA_PAGE_V2, PLAIN, 1, 3);
    head.v2_level_lengths = Some([5, 0]);
    assert_eq!(body_verdict(vec![0; 3], 3, &head).unwrap(), Some(false));
}

#[test]
fn a_negative_value_count_on_a_delta_page_admits_no_values() {
    let int32 = shape(PhysicalType::INT32, 0, 0);
    let page = lengths_stream(0, 1);
    let mut head = header(PageType::DATA_PAGE, DELTA_BINARY_PACKED, 1, page.len());
    assert!(stored_agrees(page.clone(), &head, &int32));
    head.num_values = Some(-1);
    assert!(!stored_agrees(page, &head, &int32));
}

fn snappy_of(values: &[u8]) -> Vec<u8> {
    snap::raw::Encoder::new().compress_vec(values).unwrap()
}

fn snappy_agrees(body: &[u8], header: &PageHeaderLite, codec: Compression) -> bool {
    stored_size_agrees(
        Path::new("t.parquet"),
        &mut Cursor::new(body.to_vec()),
        0,
        body.len() as u64,
        header,
        codec,
    )
    .unwrap()
}

fn snappy_header(type_: PageType, size: i32, body: &[u8]) -> PageHeaderLite {
    let mut head = header(type_, PLAIN, 1, 0);
    head.uncompressed_page_size = size;
    head.compressed_page_size = body.len() as i32;
    head
}

fn assert_declared_sizes(
    type_: PageType,
    levels: Option<i64>,
    body: &[u8],
    codec: Compression,
    sizes: &[(i32, bool)],
) {
    for &(size, expected) in sizes {
        let mut head = snappy_header(type_, size, body);
        head.v2_levels_byte_length = levels;
        assert_eq!(
            snappy_agrees(body, &head, codec),
            expected,
            "{codec:?} page declaring {size} bytes"
        );
    }
}

#[test]
fn a_version_1_snappy_page_must_declare_the_length_of_its_preamble() {
    let body = snappy_of(&[7; 300]);
    assert_declared_sizes(
        PageType::DATA_PAGE,
        None,
        &body,
        Compression::SNAPPY,
        &[(299, false), (300, true), (301, false)],
    );
}

#[test]
fn a_version_2_snappy_page_must_declare_its_levels_plus_the_preamble_length() {
    let mut body = vec![1u8, 2, 3];
    body.extend(snappy_of(&[9; 200]));
    assert_declared_sizes(
        PageType::DATA_PAGE_V2,
        Some(3),
        &body,
        Compression::SNAPPY,
        &[(202, false), (203, true), (204, false), (2, false)],
    );
}

#[test]
fn a_dictionary_page_is_held_to_its_snappy_preamble() {
    let body = snappy_of(&[5; 64]);
    assert_declared_sizes(
        PageType::DICTIONARY_PAGE,
        None,
        &body,
        Compression::SNAPPY,
        &[(63, false), (64, true), (65, false)],
    );
}

#[test]
fn pages_without_a_snappy_preamble_to_compare_are_left_alone() {
    let body = snappy_of(&[1u8; 100]);
    let head = snappy_header(PageType::DATA_PAGE, 5, &body);
    assert!(snappy_agrees(&body, &head, Compression::UNCOMPRESSED));
    assert!(snappy_agrees(&body, &head, Compression::LZ4_RAW));
    let index = snappy_header(PageType::INDEX_PAGE, 5, &body);
    assert!(snappy_agrees(&body, &index, Compression::SNAPPY));
    let mut flagged = snappy_header(PageType::DATA_PAGE_V2, 5, &body);
    flagged.v2_levels_byte_length = Some(0);
    flagged.uncompressed_flag_at = Some(3);
    assert!(snappy_agrees(&body, &flagged, Compression::SNAPPY));
    let mut empty = snappy_header(PageType::DATA_PAGE_V2, 3, &[1, 2, 3]);
    empty.v2_levels_byte_length = Some(3);
    assert!(snappy_agrees(&[1, 2, 3], &empty, Compression::SNAPPY));
    empty.uncompressed_page_size = 10;
    assert!(snappy_agrees(&[1, 2, 3], &empty, Compression::SNAPPY));
}

#[test]
fn an_unterminated_snappy_preamble_is_refused() {
    let body = vec![0x80u8; 8];
    let head = snappy_header(PageType::DATA_PAGE, 8, &body);
    assert!(!snappy_agrees(&body, &head, Compression::SNAPPY));
}

fn gzip_of(values: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(values).unwrap();
    encoder.finish().unwrap()
}

fn zstd_of(values: &[u8]) -> Vec<u8> {
    zstd::bulk::compress(values, 1).unwrap()
}

#[test]
fn a_gzip_page_must_declare_the_length_of_its_trailer() {
    let body = gzip_of(&[7; 300]);
    assert_declared_sizes(
        PageType::DATA_PAGE,
        None,
        &body,
        Compression::GZIP(Default::default()),
        &[(299, false), (300, true), (301, false)],
    );
}

#[test]
fn a_version_2_gzip_page_must_declare_its_levels_plus_the_trailer_length() {
    let mut body = vec![1u8, 2, 3];
    body.extend(gzip_of(&[9; 200]));
    assert_declared_sizes(
        PageType::DATA_PAGE_V2,
        Some(3),
        &body,
        Compression::GZIP(Default::default()),
        &[(202, false), (203, true), (204, false)],
    );
}

#[test]
fn a_zstd_page_must_declare_the_content_size_of_its_frame() {
    let body = zstd_of(&[7; 300]);
    assert_declared_sizes(
        PageType::DATA_PAGE,
        None,
        &body,
        Compression::ZSTD(Default::default()),
        &[(299, false), (300, true), (301, false)],
    );
}

#[test]
fn a_zstd_frame_reads_its_content_size_at_every_field_width() {
    for length in [100, 400, 70_000] {
        let body = zstd_of(&vec![4u8; length as usize]);
        assert_declared_sizes(
            PageType::DATA_PAGE,
            None,
            &body,
            Compression::ZSTD(Default::default()),
            &[(length - 1, false), (length, true)],
        );
    }
}

#[test]
fn a_zstd_frame_with_a_window_descriptor_reads_its_content_size_after_it() {
    let mut compressor = zstd::bulk::Compressor::new(1).unwrap();
    compressor
        .set_parameter(zstd::zstd_safe::CParameter::WindowLog(10))
        .unwrap();
    let body = compressor.compress(&vec![4u8; 5000]).unwrap();
    assert_eq!(body[4] & 0x20, 0);
    assert_declared_sizes(
        PageType::DATA_PAGE,
        None,
        &body,
        Compression::ZSTD(Default::default()),
        &[(4999, false), (5000, true), (5001, false)],
    );
}

#[test]
fn a_body_that_is_not_a_zstd_frame_is_left_to_the_decoder() {
    let body = [0xffu8; 40];
    let head = snappy_header(PageType::DATA_PAGE, 5, &body);
    assert!(snappy_agrees(
        &body,
        &head,
        Compression::ZSTD(Default::default())
    ));
}

#[test]
fn a_zstd_frame_without_a_content_size_is_left_to_the_decoder() {
    let body = zstd::stream::encode_all(&vec![7u8; 300][..], 1).unwrap();
    let head = snappy_header(PageType::DATA_PAGE, 5, &body);
    assert!(snappy_agrees(
        &body,
        &head,
        Compression::ZSTD(Default::default())
    ));
}

#[test]
fn a_gzip_or_zstd_body_too_short_for_its_length_is_left_to_the_decoder() {
    let head = snappy_header(PageType::DATA_PAGE, 5, &[1, 2]);
    assert!(snappy_agrees(
        &[1, 2],
        &head,
        Compression::GZIP(Default::default())
    ));
    assert!(snappy_agrees(
        &[1, 2],
        &head,
        Compression::ZSTD(Default::default())
    ));
}

fn bytes_read_for(pages: usize) -> u64 {
    let body = snappy_of(&vec![3u8; 5000]);
    let mut file = CountingReader {
        inner: Cursor::new(body.clone()),
        bytes: 0,
    };
    let head = snappy_header(PageType::DATA_PAGE, 5000, &body);
    for _ in 0..pages {
        assert!(stored_size_agrees(
            Path::new("t.parquet"),
            &mut file,
            0,
            body.len() as u64,
            &head,
            Compression::SNAPPY
        )
        .unwrap());
    }
    file.bytes
}

#[test]
fn the_snappy_size_check_reads_a_fixed_prefix_per_page() {
    let one = bytes_read_for(1);
    assert!(one <= 5);
    assert_eq!(bytes_read_for(8), 8 * one);
    assert_eq!(bytes_read_for(64), 64 * one);
}

#[test]
fn a_fixed_width_incremental_page_reports_the_wider_of_its_values_and_its_type() {
    let page = delta_byte_array_values(0);
    let head = header(PageType::DATA_PAGE, DELTA_BYTE_ARRAY, 1, page.len());
    for (type_length, widest) in [(-1, 3), (2, 3), (3, 3), (4, 4)] {
        let fixed = ColumnShape {
            type_length,
            ..shape(PhysicalType::FIXED_LEN_BYTE_ARRAY, 0, 0)
        };
        assert_eq!(
            delta_page_widest(page.clone(), &head, Compression::UNCOMPRESSED, &fixed),
            Some(widest)
        );
    }
}
