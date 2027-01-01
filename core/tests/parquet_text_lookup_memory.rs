#![cfg(target_os = "linux")]

use crate::common::capped_child::{assert_passed, cap_address_space_above_overhead, pinned_child};
use crate::common::parquet_footer::{refooted, Thrift};
use iqleb_core::{ConvertOptions, OutputFormat};
use parquet::basic::{Compression, Encoding};
use parquet::data_type::{ByteArray, ByteArrayType};
use parquet::file::properties::{EnabledStatistics, WriterProperties};
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

const CHILD_ENV: &str = "IQLEB_PARQUET_LOOKUP_CHILD";
const HEADROOM: u64 = 128 * 1024 * 1024;
const ROWS: usize = 2048;
const BAD_ROW: usize = 5;
const WRITE_STEP: usize = 8;

fn write_wide_file(path: &Path, value_bytes: usize, bad_row: Option<usize>) {
    let schema = Arc::new(parse_message_type("message m { required binary t (UTF8); }").unwrap());
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::PLAIN)
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let mut writer =
        SerializedFileWriter::new(File::create(path).unwrap(), schema, Arc::new(properties))
            .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    for from in (0..ROWS).step_by(WRITE_STEP) {
        let values: Vec<ByteArray> = (from..from + WRITE_STEP)
            .map(|row| {
                let mut value = vec![b'a'; value_bytes];
                if let Some(bad) = bad_row {
                    if row == bad {
                        value[value_bytes - 2..].copy_from_slice(b"\xe2\x82");
                    }
                    if row == bad + 1 {
                        value[0] = 0xac;
                    }
                }
                ByteArray::from(value)
            })
            .collect();
        column
            .typed::<ByteArrayType>()
            .write_batch(&values, None, None)
            .unwrap();
    }
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
}

fn refused_within_the_headroom(name: &str, value_bytes: usize, footer_sizes: &[Option<i64>]) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_overhead(HEADROOM);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let path = Path::new(&path);
        let error = iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {})
            .expect_err("the file is refused");
        assert_eq!(error.kind(), "read-failed", "{error}");
        assert!(
            error
                .to_string()
                .contains(&format!("isn't valid UTF-8 (row {})", BAD_ROW + 1)),
            "{error}"
        );
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("wide.parquet");
    write_wide_file(&original, value_bytes, Some(BAD_ROW));
    let bytes = std::fs::read(&original).unwrap();
    for (at, size) in footer_sizes.iter().enumerate() {
        let path = dir.path().join(format!("variant{at}.parquet"));
        let variant = match size {
            None => bytes.clone(),
            Some(size) => refooted(&bytes, |footer| {
                footer
                    .field(4)
                    .item(0)
                    .field(1)
                    .item(0)
                    .field(3)
                    .set(6, Thrift::I64(*size));
            }),
        };
        std::fs::write(&path, variant).unwrap();
        let output = pinned_child(name).env(CHILD_ENV, &path).output().unwrap();
        assert_passed(&format!("{name} with footer size {size:?}"), &output);
    }
}

#[test]
fn a_bad_pair_in_rows_of_128_kib_is_named_within_the_headroom() {
    refused_within_the_headroom(
        "parquet_text_lookup_memory::a_bad_pair_in_rows_of_128_kib_is_named_within_the_headroom",
        128 * 1024,
        &[None],
    );
}

#[test]
fn a_bad_pair_in_rows_of_512_kib_is_named_within_the_headroom() {
    refused_within_the_headroom(
        "parquet_text_lookup_memory::a_bad_pair_in_rows_of_512_kib_is_named_within_the_headroom",
        512 * 1024,
        &[None],
    );
}

#[test]
fn a_bad_pair_in_rows_of_2_mib_is_named_within_the_headroom() {
    refused_within_the_headroom(
        "parquet_text_lookup_memory::a_bad_pair_in_rows_of_2_mib_is_named_within_the_headroom",
        2 * 1024 * 1024,
        &[None],
    );
}

#[test]
fn a_misstated_column_size_in_the_footer_does_not_widen_the_lookup() {
    refused_within_the_headroom(
        "parquet_text_lookup_memory::a_misstated_column_size_in_the_footer_does_not_widen_the_lookup",
        512 * 1024,
        &[Some(0), Some(-5), Some(1000), Some(i64::MAX)],
    );
}

#[derive(Clone, Copy)]
enum Shape {
    ListOneRecord,
    ListManyPages,
    ListDictionary,
    Flat,
}

fn write_null_levels_file(path: &Path, shape: Shape, null_levels: usize) {
    let (message, per_record) = match shape {
        Shape::Flat => ("message m { optional binary t (UTF8); }", 1 << 20),
        Shape::ListOneRecord | Shape::ListDictionary => (
            "message m { optional group l (LIST) { repeated group list { optional binary e (UTF8); } } }",
            null_levels,
        ),
        Shape::ListManyPages => (
            "message m { optional group l (LIST) { repeated group list { optional binary e (UTF8); } } }",
            200_000,
        ),
    };
    let max_def: i16 = if matches!(shape, Shape::Flat) { 1 } else { 3 };
    let schema = Arc::new(parse_message_type(message).unwrap());
    let one_page = matches!(shape, Shape::Flat);
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .set_dictionary_enabled(matches!(shape, Shape::ListDictionary))
        .set_encoding(Encoding::PLAIN)
        .set_statistics_enabled(EnabledStatistics::None)
        .set_data_page_row_count_limit(if one_page { usize::MAX } else { 1 })
        .build();
    let mut writer =
        SerializedFileWriter::new(File::create(path).unwrap(), schema, Arc::new(properties))
            .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let list = !matches!(shape, Shape::Flat);
    let mut write = |defs: &[i16], reps: &[i16], values: &[ByteArray]| {
        column
            .typed::<ByteArrayType>()
            .write_batch(values, Some(defs), list.then_some(reps))
            .unwrap();
    };
    let nulls = max_def - 1;
    let pair = [
        ByteArray::from(&b"\xe2\x82"[..]),
        ByteArray::from(&b"\xac"[..]),
    ];
    if matches!(shape, Shape::ListOneRecord | Shape::ListDictionary) {
        let reps: Vec<i16> = (0..null_levels).map(|at| i16::from(at > 0)).collect();
        let mut defs = vec![nulls; null_levels - 2];
        defs.extend([max_def; 2]);
        write(&defs, &reps, &pair);
    } else {
        for _ in 0..null_levels / per_record {
            let reps: Vec<i16> = (0..per_record)
                .map(|at| i16::from(list && at > 0))
                .collect();
            write(&vec![nulls; per_record], &reps, &[]);
        }
        for value in pair {
            write(&[max_def], &[0], &[value]);
        }
    }
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
}

fn null_levels_do_not_outgrow_the_headroom(name: &str, shape: Shape, null_levels: usize) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_overhead(HEADROOM);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let path = Path::new(&path);
        let error = iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {})
            .expect_err("the file is refused");
        let row = null_levels
            / match shape {
                Shape::ListManyPages => 200_000,
                Shape::Flat => 1,
                Shape::ListOneRecord | Shape::ListDictionary => null_levels,
            }
            + 1;
        match shape {
            Shape::ListOneRecord | Shape::ListDictionary => {
                assert_eq!(error.kind(), "read-failed", "{error}");
                assert!(
                    error
                        .to_string()
                        .contains("isn't valid UTF-8 (row group 0)"),
                    "{error}"
                );
            }
            _ => {
                assert_eq!(error.kind(), "read-failed", "{error}");
                assert!(
                    error
                        .to_string()
                        .contains(&format!("isn't valid UTF-8 (row {row})")),
                    "{error}"
                );
            }
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("levels.parquet");
    write_null_levels_file(&path, shape, null_levels);
    let output = pinned_child(name).env(CHILD_ENV, &path).output().unwrap();
    assert_passed(name, &output);
}

#[test]
fn one_list_record_with_millions_of_null_levels_in_one_page_falls_back_to_the_row_group() {
    null_levels_do_not_outgrow_the_headroom(
        "parquet_text_lookup_memory::one_list_record_with_millions_of_null_levels_in_one_page_falls_back_to_the_row_group",
        Shape::ListOneRecord,
        4 << 20,
    );
}

#[test]
fn list_records_spread_over_many_pages_are_named_within_the_headroom() {
    null_levels_do_not_outgrow_the_headroom(
        "parquet_text_lookup_memory::list_records_spread_over_many_pages_are_named_within_the_headroom",
        Shape::ListManyPages,
        12_000_000,
    );
}

#[test]
fn a_flat_column_with_millions_of_null_levels_in_one_page_is_named_within_the_headroom() {
    null_levels_do_not_outgrow_the_headroom(
        "parquet_text_lookup_memory::a_flat_column_with_millions_of_null_levels_in_one_page_is_named_within_the_headroom",
        Shape::Flat,
        64 << 20,
    );
}

#[test]
fn one_list_record_above_the_level_ceiling_falls_back_to_the_row_group_within_the_headroom() {
    null_levels_do_not_outgrow_the_headroom(
        "parquet_text_lookup_memory::one_list_record_above_the_level_ceiling_falls_back_to_the_row_group_within_the_headroom",
        Shape::ListDictionary,
        4 << 20,
    );
}

const CEILING_LEVELS: usize = 2 * 1024 * 1024;
const CEILING_HEADROOM: u64 = 192 * 1024 * 1024;
const EXPECT_ENV: &str = "IQLEB_PARQUET_LOOKUP_EXPECT";

fn write_plain_list_values_file(path: &Path, levels: usize) {
    let schema = Arc::new(
        parse_message_type(
            "message m { optional group l (LIST) { repeated group list { optional binary e (UTF8); } } }",
        )
        .unwrap(),
    );
    let properties = WriterProperties::builder()
        .set_compression(Compression::ZSTD(Default::default()))
        .set_dictionary_enabled(false)
        .set_encoding(Encoding::PLAIN)
        .set_statistics_enabled(EnabledStatistics::None)
        .build();
    let mut writer =
        SerializedFileWriter::new(File::create(path).unwrap(), schema, Arc::new(properties))
            .unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let mut values = vec![ByteArray::from(&b"a"[..]); levels];
    values[levels - 2] = ByteArray::from(&b"\xe2\x82"[..]);
    values[levels - 1] = ByteArray::from(&b"\xac"[..]);
    let reps: Vec<i16> = (0..levels).map(|at| i16::from(at > 0)).collect();
    column
        .typed::<ByteArrayType>()
        .write_batch(&values, Some(&vec![3i16; levels]), Some(&reps))
        .unwrap();
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
}

fn plain_values_around_the_ceiling(name: &str, headroom: u64, levels: &[(usize, &str)]) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_overhead(headroom);
        let options = ConvertOptions {
            to: OutputFormat::Csv,
            ..Default::default()
        };
        let path = Path::new(&path);
        let error = iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {})
            .expect_err("the file is refused");
        assert_eq!(error.kind(), "read-failed", "{error}");
        let expected = std::env::var(EXPECT_ENV).unwrap();
        assert!(error.to_string().contains(&expected), "{error}");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    for (at, (count, expected)) in levels.iter().enumerate() {
        let path = dir.path().join(format!("values{at}.parquet"));
        write_plain_list_values_file(&path, *count);
        let output = pinned_child(name)
            .env(CHILD_ENV, &path)
            .env(EXPECT_ENV, expected)
            .output()
            .unwrap();
        assert_passed(&format!("{name} with {count} levels"), &output);
    }
}

#[test]
fn plain_list_values_around_the_level_ceiling_are_refused_within_the_headroom() {
    plain_values_around_the_ceiling(
        "parquet_text_lookup_memory::plain_list_values_around_the_level_ceiling_are_refused_within_the_headroom",
        CEILING_HEADROOM,
        &[
            (CEILING_LEVELS - 1, "isn't valid UTF-8 (row 1)"),
            (CEILING_LEVELS, "isn't valid UTF-8 (row 1)"),
            (CEILING_LEVELS + 1, "isn't valid UTF-8 (row group 0)"),
            (2 * CEILING_LEVELS, "isn't valid UTF-8 (row group 0)"),
        ],
    );
}
