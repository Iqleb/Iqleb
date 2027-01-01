use super::super::footer::check_footer_metadata;
use super::super::page_header::{read_page_header, PageHeaderLite};
use super::super::pages::{
    check_page_headers, check_page_memory, min_plain_entry_bits, validate_page, PageMemory,
    MAX_PAGE_UNCOMPRESSED_BYTES,
};
use super::super::protocol::{ErrorKind, SliceProtocol};
use super::support::{sized_header, zigzag};
use crate::IqlebError;
use arrow::array::{ArrayRef, RecordBatch, StringArray};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, PageType, Type as PhysicalType};
use std::fs::File;
use std::io::{Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

const DATA_PAGE_HEADER: i16 = 5;
const DICTIONARY_PAGE_HEADER: i16 = 7;
const DATA_PAGE_HEADER_V2: i16 = 8;

fn sub_header(id: i16, num_values: i32) -> (i16, Vec<i32>) {
    let fields = match id {
        DATA_PAGE_HEADER => vec![num_values, 0, 3, 3],
        DICTIONARY_PAGE_HEADER => vec![num_values, 0],
        _ => vec![num_values, 0, num_values, 0, 0, 0],
    };
    (id, fields)
}

const COMPACT_I32: u8 = 0x05;
const COMPACT_STRUCT: u8 = 0x0C;
const COMPACT_STOP: u8 = 0x00;

fn write_field_header(out: &mut Vec<u8>, last_id: &mut i16, wire: u8, id: i16) {
    match id - *last_id {
        delta @ 1..=15 => out.push((delta as u8) << 4 | wire),
        _ => {
            out.push(wire);
            zigzag(id.into(), out);
        }
    }
    *last_id = id;
}

fn write_i32_field(out: &mut Vec<u8>, last_id: &mut i16, id: i16, value: i32) {
    write_field_header(out, last_id, COMPACT_I32, id);
    zigzag(value.into(), out);
}

fn encode_page_header(
    type_: PageType,
    uncompressed_page_size: i32,
    compressed_page_size: i32,
    sub_headers: &[(i16, Vec<i32>)],
) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut last_id = 0;
    write_i32_field(&mut bytes, &mut last_id, 1, type_ as i32);
    write_i32_field(&mut bytes, &mut last_id, 2, uncompressed_page_size);
    write_i32_field(&mut bytes, &mut last_id, 3, compressed_page_size);
    for (id, fields) in sub_headers {
        write_field_header(&mut bytes, &mut last_id, COMPACT_STRUCT, *id);
        let mut last_child_id = 0;
        for (child, value) in (1..).zip(fields) {
            write_i32_field(&mut bytes, &mut last_child_id, child, *value);
        }
        bytes.push(COMPACT_STOP);
    }
    bytes.push(COMPACT_STOP);
    bytes
}

fn validate_in_snappy_chunk(
    header: &PageHeaderLite,
    chunk_num_values: i64,
    dictionary_entry_bits: i64,
) -> Result<u64, IqlebError> {
    validate_page(
        Path::new("t.parquet"),
        header,
        988,
        Compression::SNAPPY,
        chunk_num_values,
        dictionary_entry_bits,
    )
}

fn walk_header(
    bytes: &[u8],
    chunk_num_values: i64,
    dictionary_entry_bits: i64,
) -> Result<u64, String> {
    let mut protocol = SliceProtocol::new(bytes);
    let header = read_page_header(&mut protocol).map_err(|e| e.to_string())?;
    validate_page(
        Path::new("t.parquet"),
        &header,
        1 << 20,
        Compression::SNAPPY,
        chunk_num_values,
        dictionary_entry_bits,
    )
    .map_err(|e| e.to_string())
}

fn assert_the_walk_rejects(seed: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus/parquet_read")
        .join(seed);
    let mut file = File::open(&path).unwrap();
    assert!(check_footer_metadata(&path, &mut file).is_ok());
    file.seek(SeekFrom::Start(0)).unwrap();
    let builder = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(file)
        .expect("the footer itself still decodes");
    let mut file = File::open(&path).unwrap();
    let err = check_page_headers(&path, &mut file, builder.metadata()).expect_err("must reject");
    assert_eq!(err.kind(), "invalid-data");
}

#[test]
fn a_page_header_binary_length_that_outruns_the_chunk_is_rejected() {
    assert_the_walk_rejects("page_header_stats_len_overrun");
}

#[test]
fn the_page_type_unknown_seed_is_rejected_by_the_walk() {
    assert_the_walk_rejects("page_type_unknown");
}

fn memory_check(
    header: &PageHeaderLite,
    repeated: bool,
    dictionary_copied: bool,
    budget: u64,
) -> Result<(), IqlebError> {
    let memory = PageMemory {
        repeated,
        entry_bytes: 4,
        dictionary_copied,
        byte_array: false,
    };
    check_page_memory(Path::new("t.parquet"), header, memory, budget)
}

fn page_memory(size: i32, budget: u64) -> Result<(), IqlebError> {
    memory_check(&sized_header(size), false, true, budget)
}

#[test]
fn a_page_declaring_zero_uncompressed_bytes_passes_the_header_check() {
    let compressed = validate_in_snappy_chunk(&sized_header(0), 10, 32).expect("zero is a size");
    assert_eq!(compressed, 64);
}

#[test]
fn a_negative_uncompressed_page_size_is_invalid_data_for_a_codec_without_a_bound() {
    let err = validate_page(
        Path::new("t.parquet"),
        &sized_header(-1),
        988,
        Compression::LZO,
        10,
        32,
    )
    .expect_err("must reject");
    assert_eq!(err.kind(), "invalid-data");
}

#[test]
fn a_negative_uncompressed_page_size_is_invalid_data() {
    let err = validate_in_snappy_chunk(&sized_header(-1), 10, 32).expect_err("must reject");
    assert_eq!(err.kind(), "invalid-data");
}

fn validate_in_codec(codec: Compression, size: u64) -> Result<u64, IqlebError> {
    validate_page(
        Path::new("t.parquet"),
        &sized_header(size as i32),
        988,
        codec,
        10,
        32,
    )
}

#[test]
fn every_codec_accepts_the_largest_expansion_it_can_produce_and_refuses_one_byte_more() {
    let codecs = [
        (Compression::GZIP(Default::default()), 1032),
        (Compression::SNAPPY, 22),
        (Compression::LZ4_RAW, 256),
        (Compression::LZ4, 256),
        (Compression::ZSTD(Default::default()), 1 << 16),
        (Compression::BROTLI(Default::default()), 1 << 21),
    ];
    for (codec, ratio) in codecs {
        let limit = 64 * ratio;
        validate_in_codec(codec, limit).expect("at the bound");
        let err = validate_in_codec(codec, limit + 1).expect_err("one over the bound");
        assert_eq!(err.kind(), "invalid-data", "{codec:?}");
        assert!(
            err.to_string().contains("a page header is damaged"),
            "{err}"
        );
    }
}

fn dictionary_page_memory(
    size: i32,
    values: i32,
    copied: bool,
    budget: u64,
) -> Result<(), IqlebError> {
    let header = PageHeaderLite {
        type_: 2,
        num_values: Some(values),
        ..sized_header(size)
    };
    memory_check(&header, false, copied, budget)
}

#[test]
fn a_budget_above_the_cap_is_the_limit_named_when_the_budget_is_exceeded() {
    let budget = 3 << 30;
    dictionary_page_memory(MAX_PAGE_UNCOMPRESSED_BYTES, 1 << 28, true, budget)
        .expect("at the budget");
    let err = dictionary_page_memory(MAX_PAGE_UNCOMPRESSED_BYTES - 7, (1 << 28) + 1, true, budget)
        .expect_err("one byte over the budget");
    assert_eq!(err.kind(), "needs-memory");
    assert!(err.to_string().contains("limit is 3072 MiB"), "{err}");
}

#[test]
fn a_copied_dictionary_page_is_charged_for_its_buffer_and_the_values_decoded_from_it() {
    let size = 1 << 20;
    let budget = 2 * size as u64 + 4 * (size as u64 - 4);
    dictionary_page_memory(size, 1, true, budget).expect("every copy at the budget");
    let err = dictionary_page_memory(size, 1, true, budget - 1).expect_err("one byte short");
    assert_eq!(err.kind(), "needs-memory");
    assert!(err.to_string().contains("requires 6 MiB"), "{err}");
}

#[test]
fn a_dictionary_page_with_many_entries_is_charged_for_its_offsets_when_they_exceed_the_values() {
    let size = 1 << 20;
    let values = size / 4;
    let charge = size as u64 + 8 * values as u64;
    dictionary_page_memory(size, values, true, charge).expect("at the charge");
    dictionary_page_memory(size, values, true, charge - 1).expect_err("one byte short");
}

#[test]
fn a_fixed_length_dictionary_page_is_not_charged_for_a_second_copy() {
    let size = 1 << 20;
    dictionary_page_memory(size, 1, false, size as u64 + 8).expect("buffer and one offset");
    dictionary_page_memory(size, 1, false, size as u64 + 7).expect_err("one byte short");
}

#[test]
fn a_repeated_data_page_is_charged_for_its_levels_and_entries() {
    let size = 1 << 20;
    let values = 1 << 20;
    let charge = 8 * values as u64;
    let repeated = |values: i32, budget| {
        let mut header = sized_header(size);
        header.num_values = Some(values);
        memory_check(&header, true, true, budget)
    };
    repeated(values, charge).expect("at the charge");
    repeated(values, charge - 1).expect_err("one byte short");
    repeated(1, size as u64).expect("a page of few values is charged its size");
    repeated(1, size as u64 - 1).expect_err("one byte short of the size");
    page_memory(size, size as u64).expect("a flat page is charged its size");
}

#[test]
fn the_smaller_limit_is_named_when_the_cap_and_the_budget_are_both_exceeded() {
    let err = page_memory(MAX_PAGE_UNCOMPRESSED_BYTES + 1, 1 << 20).expect_err("both exceeded");
    assert!(err.to_string().contains("limit is 1 MiB"), "{err}");
}

#[test]
fn a_page_at_the_cap_fits_a_larger_budget() {
    page_memory(MAX_PAGE_UNCOMPRESSED_BYTES, u64::MAX).expect("at the cap");
}

#[test]
fn a_page_one_byte_over_the_cap_needs_memory_even_under_a_larger_budget() {
    let err = page_memory(MAX_PAGE_UNCOMPRESSED_BYTES + 1, u64::MAX).expect_err("over the cap");
    assert_eq!(err.kind(), "needs-memory");
    assert!(err.to_string().contains("limit is 1024 MiB"), "{err}");
}

#[test]
fn a_page_at_the_budget_fits_and_one_byte_over_needs_memory() {
    let budget = 1 << 20;
    page_memory(budget as i32, budget).expect("at the budget");
    let err = page_memory(budget as i32 + 1, budget).expect_err("over the budget");
    assert_eq!(err.kind(), "needs-memory");
}

#[test]
fn an_unsupported_page_type_is_rejected() {
    for type_ in [4, 5, -1, 255] {
        let header = PageHeaderLite {
            type_,
            ..sized_header(64)
        };
        let err = validate_in_snappy_chunk(&header, 10, 32).expect_err("must reject");
        assert_eq!(err.kind(), "invalid-data");
    }
}

#[test]
fn the_supported_page_types_are_accepted() {
    for type_ in [0, 1, 2, 3] {
        let header = PageHeaderLite {
            type_,
            ..sized_header(64)
        };
        assert_eq!(
            validate_in_snappy_chunk(&header, 10, 32).expect("must pass"),
            64
        );
    }
}

#[test]
fn v2_level_lengths_beyond_the_compressed_page_are_rejected() {
    let header = PageHeaderLite {
        type_: 3,
        compressed_page_size: 100,
        v2_levels_byte_length: Some(150),
        ..sized_header(2000)
    };
    let err = validate_in_snappy_chunk(&header, 10, 32).expect_err("must reject");
    assert_eq!(err.kind(), "invalid-data");
}

#[test]
fn v2_level_lengths_within_the_compressed_page_are_accepted() {
    let header = PageHeaderLite {
        type_: 3,
        compressed_page_size: 100,
        v2_levels_byte_length: Some(40),
        ..sized_header(2000)
    };
    validate_in_snappy_chunk(&header, 10, 32).expect("must pass");
}

#[test]
fn a_page_with_more_values_than_its_chunk_is_rejected() {
    for type_ in [0, 1, 3] {
        let header = PageHeaderLite {
            type_,
            num_values: Some(11),
            ..sized_header(64)
        };
        let err = validate_in_snappy_chunk(&header, 10, 32).expect_err("must reject");
        assert_eq!(err.kind(), "invalid-data");
    }
}

#[test]
fn a_dictionary_page_is_bounded_by_its_own_bytes_not_its_chunk() {
    for (physical_type, type_length, entries, bytes) in [
        (PhysicalType::BOOLEAN, 0, 9, 2),
        (PhysicalType::INT32, 0, 5, 20),
        (PhysicalType::FLOAT, 0, 5, 20),
        (PhysicalType::BYTE_ARRAY, 0, 5, 20),
        (PhysicalType::INT64, 0, 5, 40),
        (PhysicalType::DOUBLE, 0, 5, 40),
        (PhysicalType::INT96, 0, 5, 60),
        (PhysicalType::FIXED_LEN_BYTE_ARRAY, 9, 5, 45),
    ] {
        let bits = min_plain_entry_bits(physical_type, type_length);
        let page = |size| PageHeaderLite {
            type_: 2,
            compressed_page_size: size,
            num_values: Some(entries),
            ..sized_header(size)
        };
        let fits = validate_in_snappy_chunk(&page(bytes), 1, bits);
        assert!(
            fits.is_ok(),
            "{physical_type:?}: {entries} entries fit {bytes} bytes"
        );
        let short = validate_in_snappy_chunk(&page(bytes - 1), 1, bits);
        assert_eq!(
            short.map_err(|e| e.kind()),
            Err("invalid-data"),
            "{physical_type:?}"
        );
    }
}

#[test]
fn a_wire_type_mismatch_on_a_hazardous_field_is_rejected() {
    let header_bytes = [0x16u8, 0x00, 0x15, 0x00, 0x15, 0x00, 0x00];
    let mut protocol = SliceProtocol::new(&header_bytes);
    let err = read_page_header(&mut protocol).expect_err("must reject");
    assert_eq!(err.kind, ErrorKind::InvalidData, "{err:?}");
}

#[test]
fn a_v2_header_whose_level_lengths_sum_overflow_i32_is_rejected() {
    let header_bytes: [u8; 29] = [
        0x8c, 0x15, 0x0c, 0x15, 0x04, 0x11, 0x15, 0xe0, 0x0c, 0x15, 0x11, 0x15, 0x80, 0x80, 0x80,
        0x80, 0x10, 0x05, 0x00, 0x05, 0x00, 0x03, 0x15, 0x04, 0x15, 0x0c, 0xb3, 0x00, 0x00,
    ];
    let mut protocol = SliceProtocol::new(&header_bytes);
    match read_page_header(&mut protocol) {
        Err(e) => assert_eq!(e.kind, ErrorKind::InvalidData, "{e:?}"),
        other => panic!("expected a clean protocol rejection, got {other:?}"),
    }
}

#[test]
fn a_negative_v2_level_byte_length_is_rejected() {
    let header = PageHeaderLite {
        type_: 3,
        v2_levels_byte_length: Some(-1),
        ..sized_header(64)
    };
    let err = validate_in_snappy_chunk(&header, 10, 32).expect_err("must reject");
    assert_eq!(err.kind(), "invalid-data");
}

#[test]
fn each_page_type_is_counted_by_its_own_sub_header() {
    for (type_, own, other) in [
        (
            PageType::DATA_PAGE,
            DATA_PAGE_HEADER,
            DICTIONARY_PAGE_HEADER,
        ),
        (
            PageType::DICTIONARY_PAGE,
            DICTIONARY_PAGE_HEADER,
            DATA_PAGE_HEADER,
        ),
        (
            PageType::DATA_PAGE_V2,
            DATA_PAGE_HEADER_V2,
            DATA_PAGE_HEADER,
        ),
    ] {
        let over = encode_page_header(
            type_,
            64,
            64,
            &[sub_header(own, 1000), sub_header(other, 1)],
        );
        assert!(
            walk_header(&over, 10, 32).is_err(),
            "{type_:?}: its own count is over the bound"
        );
        let within = encode_page_header(
            type_,
            64,
            64,
            &[sub_header(own, 1), sub_header(other, 1000)],
        );
        assert_eq!(
            walk_header(&within, 10, 32),
            Ok(64),
            "{type_:?}: another sub-header's count is not its own"
        );
    }
}

#[test]
fn a_data_page_header_v2_on_another_page_type_is_refused() {
    for (type_, sub_headers) in [
        (
            PageType::DATA_PAGE,
            vec![
                sub_header(DATA_PAGE_HEADER, 1),
                sub_header(DATA_PAGE_HEADER_V2, 1),
            ],
        ),
        (
            PageType::INDEX_PAGE,
            vec![sub_header(DATA_PAGE_HEADER_V2, 1)],
        ),
        (
            PageType::DICTIONARY_PAGE,
            vec![
                sub_header(DICTIONARY_PAGE_HEADER, 1),
                sub_header(DATA_PAGE_HEADER_V2, 1),
            ],
        ),
    ] {
        let bytes = encode_page_header(type_, 64, 64, &sub_headers);
        assert!(walk_header(&bytes, 10, 32).is_err(), "{type_:?}");
    }
}

#[test]
fn a_page_without_its_own_sub_header_is_refused() {
    for (type_, sub_headers) in [
        (PageType::DATA_PAGE, vec![]),
        (
            PageType::DATA_PAGE,
            vec![sub_header(DICTIONARY_PAGE_HEADER, 1)],
        ),
        (PageType::DICTIONARY_PAGE, vec![]),
        (
            PageType::DICTIONARY_PAGE,
            vec![sub_header(DATA_PAGE_HEADER, 1)],
        ),
        (PageType::DATA_PAGE_V2, vec![]),
        (
            PageType::DATA_PAGE_V2,
            vec![sub_header(DATA_PAGE_HEADER, 1)],
        ),
    ] {
        let bytes = encode_page_header(type_, 64, 64, &sub_headers);
        assert!(
            walk_header(&bytes, 10, 32).is_err(),
            "{type_:?} with {sub_headers:?}"
        );
    }
}

#[test]
fn a_zero_or_one_byte_fixed_len_dictionary_holds_one_entry_per_byte() {
    for type_length in [0, 1] {
        let bits = min_plain_entry_bits(PhysicalType::FIXED_LEN_BYTE_ARRAY, type_length);
        let page = |size| PageHeaderLite {
            type_: 2,
            compressed_page_size: size,
            num_values: Some(4),
            ..sized_header(size)
        };
        let fits = validate_in_snappy_chunk(&page(4), 1, bits);
        assert!(
            fits.is_ok(),
            "type_length {type_length}: 4 entries fit 4 bytes"
        );
        let short = validate_in_snappy_chunk(&page(3), 1, bits);
        assert_eq!(
            short.map_err(|e| e.kind()),
            Err("invalid-data"),
            "type_length {type_length}: 4 entries overrun 3 bytes"
        );
    }
}

#[test]
fn an_uncompressed_chunk_holds_every_page_to_its_declared_size() {
    for type_ in [0, 1, 2, 3] {
        let page = |uncompressed_page_size| PageHeaderLite {
            type_,
            num_values: Some(1),
            v2_levels_byte_length: (type_ == 3).then_some(0),
            ..sized_header(uncompressed_page_size)
        };
        let in_chunk = |header: &PageHeaderLite, codec| {
            validate_page(Path::new("t.parquet"), header, 988, codec, 10, 32).map_err(|e| e.kind())
        };
        assert_eq!(in_chunk(&page(64), Compression::UNCOMPRESSED), Ok(64));
        for declared in [63, 65] {
            assert_eq!(
                in_chunk(&page(declared), Compression::UNCOMPRESSED),
                Err("invalid-data"),
                "type {type_} declaring {declared} of 64 bytes"
            );
            assert_eq!(
                in_chunk(&page(declared), Compression::SNAPPY),
                Ok(64),
                "type {type_} declaring {declared} of 64 compressed bytes"
            );
        }
    }
}

#[test]
fn an_index_page_needs_no_sub_header() {
    let bytes = encode_page_header(PageType::INDEX_PAGE, 64, 64, &[]);
    assert_eq!(walk_header(&bytes, 10, 32), Ok(64));
}

#[test]
fn an_uncompressed_page_declaring_more_bytes_than_it_holds_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("uncompressed.parquet");
    let values: ArrayRef = Arc::new(StringArray::from(vec!["a", "b", "a"]));
    let batch = RecordBatch::try_from_iter([("s", values)]).unwrap();
    let mut writer =
        ArrowWriter::try_new(File::create(&path).unwrap(), batch.schema(), None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
    let builder = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(
        File::open(&path).unwrap(),
    )
    .unwrap();
    let chunk = builder.metadata().row_group(0).column(0);
    assert_eq!(chunk.compression(), Compression::UNCOMPRESSED);
    let mut file = File::open(&path).unwrap();
    assert!(check_page_headers(&path, &mut file, builder.metadata()).is_ok());

    let written = encode_page_header(PageType::DICTIONARY_PAGE, 10, 10, &[]);
    let overstated = encode_page_header(PageType::DICTIONARY_PAGE, 11, 10, &[]);
    let sizes_end = written.len() - 1;
    let start = chunk.byte_range().0 as usize;
    let mut bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes[start..start + sizes_end], written[..sizes_end]);
    bytes[start..start + sizes_end].copy_from_slice(&overstated[..sizes_end]);
    std::fs::write(&path, &bytes).unwrap();
    let mut file = File::open(&path).unwrap();
    let err = check_page_headers(&path, &mut file, builder.metadata()).expect_err("must reject");
    assert_eq!(err.kind(), "invalid-data");
}
