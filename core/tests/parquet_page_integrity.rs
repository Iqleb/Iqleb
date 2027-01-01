use crate::common::parquet_footer::{csv_of, parquet_bytes, refooted, refusal_of, Thrift};
use crate::common::parquet_pages::{
    with_page_checksums, with_page_crcs, with_uncompressed_sizes, DATA_PAGE_V1, DATA_PAGE_V2,
    DICTIONARY_PAGE,
};
use arrow::array::{Float64Array, Int32Array, Int64Array, RecordBatch, StringArray};
use parquet::basic::{Compression, Encoding};
use parquet::file::properties::{EnabledStatistics, WriterProperties, WriterVersion};
use parquet::schema::types::ColumnPath;
use std::sync::Arc;

fn written(
    version: WriterVersion,
    compression: Compression,
    configure: impl FnOnce(
        parquet::file::properties::WriterPropertiesBuilder,
    ) -> parquet::file::properties::WriterPropertiesBuilder,
    strings: Vec<String>,
    numbers: Vec<i32>,
) -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(vec![
        ("s", Arc::new(StringArray::from(strings)) as _),
        ("n", Arc::new(Int32Array::from(numbers)) as _),
    ])
    .unwrap();
    let properties = configure(
        WriterProperties::builder()
            .set_writer_version(version)
            .set_compression(compression)
            .set_statistics_enabled(EnabledStatistics::None),
    )
    .build();
    parquet_bytes(&batch, Some(properties))
}

fn names(count: usize) -> Vec<String> {
    (0..count).map(|i| format!("name_{i}")).collect()
}

fn numbers(count: usize) -> Vec<i32> {
    (0..count as i32).map(|i| 1000 + i * 7 % 13).collect()
}

fn dictionary_file(version: WriterVersion, compression: Compression) -> Vec<u8> {
    written(version, compression, |p| p, names(40), numbers(40))
}

fn column_encoded(
    column: &str,
    encoding: Encoding,
    strings: Vec<String>,
    nums: Vec<i32>,
) -> Vec<u8> {
    written(
        WriterVersion::PARQUET_1_0,
        Compression::UNCOMPRESSED,
        |p| {
            p.set_dictionary_enabled(false)
                .set_column_encoding(ColumnPath::from(column), encoding)
        },
        strings,
        nums,
    )
}

fn assert_damaged_in(refusal: &str, column: &str) {
    assert!(refusal.contains("a data page is damaged"), "{refusal}");
    assert!(
        refusal.contains(&format!("column '{column}' (row group 0)")),
        "{refusal}"
    );
}

#[test]
fn a_page_checksum_that_matches_changes_nothing() {
    for (version, compression) in [
        (WriterVersion::PARQUET_1_0, Compression::UNCOMPRESSED),
        (WriterVersion::PARQUET_1_0, Compression::SNAPPY),
        (WriterVersion::PARQUET_2_0, Compression::UNCOMPRESSED),
        (
            WriterVersion::PARQUET_2_0,
            Compression::ZSTD(Default::default()),
        ),
    ] {
        let bytes = dictionary_file(version, compression);
        let expected = csv_of(&bytes).unwrap();
        let checked = with_page_checksums(&bytes, |_| false);
        assert_ne!(checked, bytes);
        assert_eq!(
            csv_of(&checked).unwrap(),
            expected,
            "{version:?} {compression:?}"
        );
    }
}

#[test]
fn a_wrong_checksum_on_a_version_1_data_page_is_refused() {
    let bytes = dictionary_file(WriterVersion::PARQUET_1_0, Compression::SNAPPY);
    let damaged = with_page_checksums(&bytes, |kind| kind == DATA_PAGE_V1);
    assert_damaged_in(&refusal_of(&damaged), "s");
}

#[test]
fn a_wrong_checksum_on_a_version_2_data_page_is_refused() {
    let bytes = dictionary_file(WriterVersion::PARQUET_2_0, Compression::UNCOMPRESSED);
    let damaged = with_page_checksums(&bytes, |kind| kind == DATA_PAGE_V2);
    assert_damaged_in(&refusal_of(&damaged), "s");
}

#[test]
fn a_wrong_checksum_on_a_dictionary_page_is_refused() {
    let bytes = dictionary_file(WriterVersion::PARQUET_1_0, Compression::UNCOMPRESSED);
    let damaged = with_page_checksums(&bytes, |kind| kind == DICTIONARY_PAGE);
    assert_damaged_in(&refusal_of(&damaged), "s");
}

#[test]
fn a_stored_checksum_of_zero_is_checked_like_any_other() {
    let bytes = dictionary_file(WriterVersion::PARQUET_1_0, Compression::UNCOMPRESSED);
    let mut real = Vec::new();
    let same = with_page_crcs(&bytes, |_, _, sum| {
        real.push(sum);
        sum
    });
    assert!(real.iter().all(|sum| *sum != 0));
    assert_eq!(csv_of(&same).unwrap(), csv_of(&bytes).unwrap());
    let zeroed = with_page_crcs(&bytes, |_, _, _| 0);
    assert_damaged_in(&refusal_of(&zeroed), "s");
}

#[test]
fn the_row_group_of_a_damaged_page_is_named() {
    let bytes = written(
        WriterVersion::PARQUET_1_0,
        Compression::UNCOMPRESSED,
        |p| p.set_max_row_group_row_count(Some(10)),
        names(40),
        numbers(40),
    );
    for group in [1usize, 3] {
        let damaged = with_page_crcs(
            &bytes,
            |index, _, sum| if index == group { sum ^ 1 } else { sum },
        );
        let refusal = refusal_of(&damaged);
        assert!(refusal.contains("a data page is damaged"), "{refusal}");
        assert!(
            refusal.contains(&format!("column 's' (row group {group})")),
            "{refusal}"
        );
    }
}

#[test]
fn a_file_with_no_page_checksum_converts_as_before() {
    let bytes = dictionary_file(WriterVersion::PARQUET_1_0, Compression::SNAPPY);
    assert!(csv_of(&bytes).unwrap().contains("name_39"));
}

#[test]
fn a_column_named_like_another_refusal_is_named_as_is() {
    let batch = RecordBatch::try_from_iter(vec![(
        "the footer is damaged",
        Arc::new(Int32Array::from(vec![1, 2, 3])) as _,
    )])
    .unwrap();
    let bytes = parquet_bytes(&batch, None);
    let damaged = with_page_checksums(&bytes, |kind| kind == DATA_PAGE_V1);
    assert_damaged_in(&refusal_of(&damaged), "the footer is damaged");
}

fn find(bytes: &[u8], needle: &[u8]) -> usize {
    let mut hits = bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle);
    let (at, _) = hits.next().expect("stream header present");
    assert!(hits.next().is_none(), "stream header unique");
    at
}

fn edited(bytes: &[u8], at: usize, from: u8, to: u8) -> Vec<u8> {
    assert_eq!(bytes[at], from);
    let mut out = bytes.to_vec();
    out[at] = to;
    out
}

const NAME_STREAM: [u8; 5] = [0x80, 0x01, 0x04, 0x06, 0x00];

fn delta_byte_array_file() -> Vec<u8> {
    column_encoded("s", Encoding::DELTA_BYTE_ARRAY, names(6), numbers(6))
}

#[test]
fn a_valid_delta_byte_array_page_converts() {
    let csv = csv_of(&delta_byte_array_file()).unwrap();
    for i in 0..6 {
        assert!(csv.contains(&format!("name_{i}")), "{csv}");
    }
}

#[test]
fn a_first_prefix_length_above_zero_is_refused() {
    let bytes = delta_byte_array_file();
    let at = find(&bytes, &NAME_STREAM) + 4;
    assert_damaged_in(&refusal_of(&edited(&bytes, at, 0, 2)), "s");
}

#[test]
fn a_negative_prefix_length_is_refused() {
    let bytes = delta_byte_array_file();
    let header = find(&bytes, &NAME_STREAM);
    assert_damaged_in(&refusal_of(&edited(&bytes, header + 4, 0, 1)), "s");
    assert_damaged_in(&refusal_of(&edited(&bytes, header + 5, 0, 13)), "s");
}

#[test]
fn a_prefix_length_past_the_previous_value_is_refused() {
    let bytes = delta_byte_array_file();
    let header = find(&bytes, &NAME_STREAM);
    assert_damaged_in(&refusal_of(&edited(&bytes, header + 5, 0, 6)), "s");
}

#[test]
fn a_negative_suffix_length_is_refused() {
    let bytes = column_encoded("s", Encoding::DELTA_LENGTH_BYTE_ARRAY, names(6), numbers(6));
    let header = find(&bytes, &[0x80, 0x01, 0x04, 0x06, 0x0c]);
    assert_damaged_in(&refusal_of(&edited(&bytes, header + 5, 0, 15)), "s");
}

#[test]
fn a_delta_binary_packed_page_with_an_impossible_header_is_refused() {
    let bytes = column_encoded("n", Encoding::DELTA_BINARY_PACKED, names(300), numbers(300));
    let count = [0x80, 0x01, 0x04, 0xac, 0x02];
    let header = find(&bytes, &count);
    assert!(csv_of(&bytes).unwrap().contains("1000"));
    assert_damaged_in(&refusal_of(&edited(&bytes, header + 2, 4, 3)), "n");
    let first_value_bytes = 2;
    let widths = header + count.len() + first_value_bytes + 1;
    assert!(bytes[widths] <= 32);
    assert_damaged_in(&refusal_of(&edited(&bytes, widths, bytes[widths], 33)), "n");
}

fn found_all(bytes: &[u8], needle: &[u8]) -> Vec<usize> {
    bytes
        .windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle)
        .map(|(at, _)| at)
        .collect()
}

#[test]
fn the_row_group_of_a_damaged_delta_page_is_named() {
    let bytes = written(
        WriterVersion::PARQUET_1_0,
        Compression::UNCOMPRESSED,
        |p| {
            p.set_max_row_group_row_count(Some(10))
                .set_dictionary_enabled(false)
                .set_column_encoding(ColumnPath::from("s"), Encoding::DELTA_BYTE_ARRAY)
        },
        names(40),
        numbers(40),
    );
    let streams = found_all(&bytes, &[0x80, 0x01, 0x04, 0x0a, 0x00]);
    assert_eq!(streams.len(), 4);
    for group in [1usize, 3] {
        let refusal = refusal_of(&edited(&bytes, streams[group] + 4, 0, 2));
        assert!(refusal.contains("a data page is damaged"), "{refusal}");
        assert!(
            refusal.contains(&format!("column 's' (row group {group})")),
            "{refusal}"
        );
    }
}

#[test]
fn a_dictionary_page_declaring_a_delta_encoding_is_not_walked_as_a_delta_page() {
    let bytes = dictionary_file(WriterVersion::PARQUET_1_0, Compression::UNCOMPRESSED);
    let header = [0x4c, 0x15, 0x50, 0x15, 0x00, 0x12, 0x00, 0x00];
    assert_eq!(bytes[12..20], header);
    let stray_data_page_header = [0x2c, 0x15, 0x50, 0x15, 0x0e, 0x15, 0x00, 0x15, 0x00, 0x00];
    let dictionary_header = [0x2c, 0x15, 0x50, 0x15, 0x00, 0x12, 0x00, 0x00];
    let grown = stray_data_page_header.len() as i64;
    let mut disguised = bytes[..12].to_vec();
    disguised.extend(stray_data_page_header);
    disguised.extend(dictionary_header);
    disguised.extend(&bytes[20..]);
    let disguised = refooted(&disguised, |tree| {
        let group = tree.field(4).item(0);
        shift(group, 2, grown);
        shift(group, 6, grown);
        let columns = group.field(1);
        for index in 0..2 {
            let Thrift::Struct(chunk) = columns.item(index) else {
                unreachable!()
            };
            chunk.retain(|(id, _)| *id != 4 && *id != 5);
        }
        let first = columns.item(0).field(3);
        shift(first, 9, grown);
        shift(first, 6, grown);
        shift(first, 7, grown);
        let second = columns.item(1).field(3);
        shift(second, 9, grown);
        shift(second, 11, grown);
    });
    assert_eq!(csv_of(&disguised).unwrap(), csv_of(&bytes).unwrap());
}

fn shift(tree: &mut Thrift, id: i16, by: i64) {
    let field = tree.field(id);
    let moved = field.int() + by;
    *field = Thrift::I64(moved);
}

#[test]
fn a_wrong_checksum_on_a_later_page_of_a_column_is_refused() {
    let bytes = written(
        WriterVersion::PARQUET_1_0,
        Compression::UNCOMPRESSED,
        |p| {
            p.set_dictionary_enabled(false)
                .set_data_page_row_count_limit(10)
                .set_write_batch_size(10)
        },
        names(40),
        numbers(40),
    );
    let mut seen = 0;
    let damaged = with_page_crcs(&bytes, |_, _, sum| {
        seen += 1;
        if seen == 7 {
            sum ^ 1
        } else {
            sum
        }
    });
    assert!(seen >= 8, "{seen}");
    assert_damaged_in(&refusal_of(&damaged), "n");
}

fn large_delta_byte_array_file(rows: usize, compression: Compression) -> Vec<u8> {
    written(
        WriterVersion::PARQUET_1_0,
        compression,
        |p| {
            p.set_dictionary_enabled(false)
                .set_data_page_size_limit(64 * 1024 * 1024)
                .set_data_page_row_count_limit(rows)
                .set_write_batch_size(rows)
                .set_column_encoding(ColumnPath::from("s"), Encoding::DELTA_BYTE_ARRAY)
        },
        (0..rows)
            .map(|i| format!("{:08x}", (i as u32).wrapping_mul(2_654_435_761)))
            .collect(),
        numbers(rows),
    )
}

fn first_prefix_edited(bytes: &[u8], rows: usize) -> Vec<u8> {
    let mut header = vec![0x80, 0x01, 0x04];
    let mut count = rows as u64;
    while count >= 0x80 {
        header.push((count & 0x7f) as u8 | 0x80);
        count >>= 7;
    }
    header.push(count as u8);
    let at = bytes
        .windows(header.len())
        .position(|w| w == header)
        .unwrap()
        + header.len();
    edited(bytes, at, 0, 2)
}

#[test]
fn a_delta_page_over_two_mebibytes_is_checked_like_a_small_one() {
    let rows = 700_000;
    for compression in [Compression::UNCOMPRESSED, Compression::SNAPPY] {
        let bytes = large_delta_byte_array_file(rows, compression);
        assert!(csv_of(&bytes).unwrap().contains("00000000"));
        assert_damaged_in(&refusal_of(&first_prefix_edited(&bytes, rows)), "s");
    }
}

fn int64_delta_file(count: usize) -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(vec![(
        "n",
        Arc::new(Int64Array::from_iter_values(
            (0..count as i64).map(|i| 1000 + i * 7 % 13),
        )) as _,
    )])
    .unwrap();
    let properties = WriterProperties::builder()
        .set_writer_version(WriterVersion::PARQUET_1_0)
        .set_compression(Compression::UNCOMPRESSED)
        .set_statistics_enabled(EnabledStatistics::None)
        .set_dictionary_enabled(false)
        .set_column_encoding(ColumnPath::from("n"), Encoding::DELTA_BINARY_PACKED)
        .build();
    parquet_bytes(&batch, Some(properties))
}

#[test]
fn a_delta_binary_packed_int64_page_with_an_impossible_header_is_refused() {
    let bytes = int64_delta_file(300);
    let header = find(&bytes, &[0x80, 0x02, 0x04, 0xac, 0x02]);
    assert!(csv_of(&bytes).unwrap().contains("1000"));
    assert_damaged_in(&refusal_of(&edited(&bytes, header + 2, 4, 3)), "n");
}

fn double_file(version: WriterVersion, encoding: Option<Encoding>) -> Vec<u8> {
    let values =
        Float64Array::from_iter_values((0..200).map(|i| 1000.5 + f64::from(i % 17) * 3.25));
    let batch = RecordBatch::try_from_iter(vec![("d", Arc::new(values) as _)]).unwrap();
    let mut properties = WriterProperties::builder()
        .set_writer_version(version)
        .set_compression(Compression::SNAPPY)
        .set_statistics_enabled(EnabledStatistics::None);
    properties = match encoding {
        Some(encoding) => properties
            .set_dictionary_enabled(false)
            .set_column_encoding(ColumnPath::from("d"), encoding),
        None => properties,
    };
    parquet_bytes(&batch, Some(properties.build()))
}

fn assert_page_refused(refusal: &str) {
    assert!(
        refusal.contains("a page header is damaged") || refusal.contains("a data page is damaged"),
        "{refusal}"
    );
}

fn snappy_page_size_cases(kind: i64, version: WriterVersion) {
    for encoding in [
        None,
        Some(Encoding::PLAIN),
        Some(Encoding::BYTE_STREAM_SPLIT),
    ] {
        let bytes = double_file(version, encoding);
        let expected = csv_of(&bytes).unwrap();
        let resized = |shift: i64| {
            with_uncompressed_sizes(
                &bytes,
                |page, size| {
                    if page == kind {
                        size + shift
                    } else {
                        size
                    }
                },
            )
        };
        assert_eq!(csv_of(&resized(0)).unwrap(), expected, "{encoding:?}");
        for shift in [-1, 1] {
            let refusal = refusal_of(&resized(shift));
            assert_page_refused(&refusal);
        }
    }
}

#[test]
fn a_version_1_snappy_page_size_off_by_one_is_refused() {
    snappy_page_size_cases(DATA_PAGE_V1, WriterVersion::PARQUET_1_0);
}

#[test]
fn a_version_2_snappy_page_size_off_by_one_is_refused() {
    snappy_page_size_cases(DATA_PAGE_V2, WriterVersion::PARQUET_2_0);
}

#[test]
fn a_snappy_dictionary_page_size_off_by_one_is_refused() {
    let bytes = double_file(WriterVersion::PARQUET_1_0, None);
    for shift in [-1, 1] {
        let resized = with_uncompressed_sizes(&bytes, |page, size| {
            if page == DICTIONARY_PAGE {
                size + shift
            } else {
                size
            }
        });
        assert_page_refused(&refusal_of(&resized));
    }
}
