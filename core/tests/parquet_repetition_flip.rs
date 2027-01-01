use crate::common;
use crate::common::csv_text::csv_text as converted;
use crate::common::parquet_footer::{footer_range, parquet_bytes};

use arrow::array::{
    ArrayRef, BooleanArray, Float64Array, Int32Array, Int64Array, ListArray, RecordBatch,
    StringArray,
};
use arrow::datatypes::Int32Type;
use parquet::basic::Compression;
use parquet::file::properties::{WriterProperties, WriterVersion};
use std::sync::Arc;

const ROWS: i64 = 50;

fn optional_batch() -> RecordBatch {
    let columns: [(&str, ArrayRef, bool); 5] = [
        (
            "id",
            Arc::new(Int64Array::from_iter(
                (0..ROWS).map(|i| (i % 7 != 3).then_some(i)),
            )),
            true,
        ),
        (
            "f",
            Arc::new(Float64Array::from_iter(
                (0..ROWS).map(|i| (i % 5 != 1).then_some(i as f64 / 3.0)),
            )),
            true,
        ),
        (
            "s",
            Arc::new(StringArray::from_iter(
                (0..ROWS).map(|i| (i % 4 != 2).then(|| format!("s{}", i % 5))),
            )),
            true,
        ),
        (
            "b",
            Arc::new(BooleanArray::from_iter(
                (0..ROWS).map(|i| (i % 6 != 0).then_some(i % 2 == 0)),
            )),
            true,
        ),
        (
            "n",
            Arc::new(Int32Array::from_iter(
                (0..ROWS).map(|i| (i % 3 != 0).then_some(i as i32)),
            )),
            true,
        ),
    ];
    RecordBatch::try_from_iter_with_nullable(columns).unwrap()
}

fn nested_batch() -> RecordBatch {
    let items = ListArray::from_iter_primitive::<Int32Type, _, _>((0..ROWS).map(|i| {
        (i % 5 != 0).then(|| {
            (0..i % 4)
                .map(|v| (v % 2 == 0).then_some(v as i32))
                .collect::<Vec<_>>()
        })
    }));
    RecordBatch::try_from_iter(vec![("items", Arc::new(items) as ArrayRef)]).unwrap()
}

fn written(
    batch: &RecordBatch,
    compression: Compression,
    dictionary: bool,
    version: WriterVersion,
) -> Vec<u8> {
    let properties = WriterProperties::builder()
        .set_compression(compression)
        .set_dictionary_enabled(dictionary)
        .set_writer_version(version)
        .set_data_page_row_count_limit(16)
        .build();
    parquet_bytes(batch, Some(properties))
}

fn repetition_bytes(bytes: &[u8]) -> Vec<usize> {
    let footer = footer_range(bytes);
    let region = &bytes[footer.clone()];
    (0..region.len().saturating_sub(3))
        .filter(|&at| {
            region[at] == 0x25
                && region[at + 1] <= 0x04
                && region[at + 2] == 0x18
                && region[at + 3] <= 0x30
        })
        .map(|at| footer.start + at + 1)
        .collect()
}

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    for (codec_name, compression) in [
        ("none", Compression::UNCOMPRESSED),
        ("snappy", Compression::SNAPPY),
        ("gzip", Compression::GZIP(Default::default())),
        ("zstd", Compression::ZSTD(Default::default())),
    ] {
        for dictionary in [false, true] {
            for (version_name, version) in [
                ("v1", WriterVersion::PARQUET_1_0),
                ("v2", WriterVersion::PARQUET_2_0),
            ] {
                for (shape, batch) in [("flat", optional_batch()), ("list", nested_batch())] {
                    found.push((
                        format!("{shape}-{codec_name}-dict{dictionary}-{version_name}"),
                        written(&batch, compression, dictionary, version),
                    ));
                }
            }
        }
    }
    found
}

#[test]
fn flipping_a_column_between_required_and_optional_never_changes_cells_silently() {
    let dir = tempfile::tempdir().unwrap();
    let mut silent = Vec::new();
    for (name, bytes) in fixtures() {
        let reference = converted(&common::write_file(dir.path(), "ref.parquet", &bytes)).unwrap();
        for at in repetition_bytes(&bytes) {
            for repetition in [0x00u8, 0x04] {
                let mut damaged = bytes.clone();
                if damaged[at] == repetition {
                    continue;
                }
                damaged[at] = repetition;
                let path = common::write_file(dir.path(), "bad.parquet", &damaged);
                if converted(&path).is_ok_and(|out| out != reference) {
                    silent.push((name.clone(), at, repetition));
                }
            }
        }
    }
    assert!(silent.is_empty(), "{silent:?}");
}

#[test]
fn an_optional_column_edited_to_required_is_refused_as_a_damaged_footer() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = written(
        &optional_batch(),
        Compression::UNCOMPRESSED,
        false,
        WriterVersion::PARQUET_1_0,
    );
    let positions = repetition_bytes(&bytes);
    assert_eq!(positions.len(), 5);
    for at in positions {
        let mut damaged = bytes.clone();
        damaged[at] = 0;
        let path = common::write_file(dir.path(), "bad.parquet", &damaged);
        let error = converted(&path).unwrap_err();
        assert!(
            error
                .to_string()
                .ends_with("expected Parquet: the footer is damaged"),
            "{at}: {error}"
        );
        assert_eq!(error.kind(), "invalid-data");
        assert_eq!(
            iqleb_core::inspect(&path, None).unwrap_err().to_string(),
            error.to_string()
        );
    }
}

fn assert_converts_to_the_same_cells(name: &str, bytes: &[u8], expected_rows: usize) {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "ok.parquet", bytes);
    let csv = converted(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(csv.lines().count(), expected_rows + 1, "{name}");
    iqleb_core::inspect(&path, None).unwrap_or_else(|error| panic!("{name}: {error}"));
}

#[test]
fn valid_files_with_unusual_but_legal_pages_still_convert() {
    let accents = StringArray::from_iter(
        (0..ROWS).map(|i| (i % 3 != 0).then(|| format!("h\u{e9}llo-\u{65e5}\u{672c}-{i}"))),
    );
    let accented =
        RecordBatch::try_from_iter_with_nullable(vec![("t", Arc::new(accents) as ArrayRef, true)])
            .unwrap();
    let wide = Int64Array::from_iter((0..400_000i64).map(|i| (i % 11 != 0).then_some(i)));
    let wide =
        RecordBatch::try_from_iter_with_nullable(vec![("w", Arc::new(wide) as ArrayRef, true)])
            .unwrap();
    let all_null = Int64Array::from_iter((0..ROWS).map(|_| None));
    let all_null =
        RecordBatch::try_from_iter_with_nullable(vec![("n", Arc::new(all_null) as ArrayRef, true)])
            .unwrap();
    let brotli = WriterProperties::builder()
        .set_compression(Compression::BROTLI(Default::default()))
        .build();
    let delta = WriterProperties::builder()
        .set_dictionary_enabled(false)
        .set_encoding(parquet::basic::Encoding::DELTA_LENGTH_BYTE_ARRAY)
        .build();
    let one_big_page = WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .set_data_page_size_limit(64 * 1024 * 1024)
        .set_data_page_row_count_limit(1_000_000)
        .build();
    for (name, bytes, rows) in [
        (
            "brotli",
            parquet_bytes(&optional_batch(), Some(brotli)),
            ROWS as usize,
        ),
        (
            "delta",
            parquet_bytes(&accented, Some(delta)),
            ROWS as usize,
        ),
        ("accents", parquet_bytes(&accented, None), ROWS as usize),
        (
            "page over the cap",
            parquet_bytes(&wide, Some(one_big_page)),
            400_000,
        ),
        ("all null", parquet_bytes(&all_null, None), ROWS as usize),
        (
            "padded writer",
            parquet_bytes(
                &optional_batch(),
                Some(
                    WriterProperties::builder()
                        .set_created_by("fastparquet-python version 2026.5.0 (build 0)".into())
                        .build(),
                ),
            ),
            ROWS as usize,
        ),
    ] {
        assert_converts_to_the_same_cells(name, &bytes, rows);
    }
}

#[test]
fn a_column_named_like_another_refusal_is_not_mistaken_for_one() {
    let names = [
        "the footer is damaged",
        "a data page is damaged",
        "invalid page size",
    ];
    let batch = RecordBatch::try_from_iter_with_nullable(names.map(|name| {
        let values = Int64Array::from_iter((0..ROWS).map(|i| (i % 7 != 3).then_some(i)));
        (name, Arc::new(values) as ArrayRef, true)
    }))
    .unwrap();
    let bytes = written(
        &batch,
        Compression::UNCOMPRESSED,
        false,
        WriterVersion::PARQUET_1_0,
    );
    assert_converts_to_the_same_cells("named columns", &bytes, ROWS as usize);
    let dir = tempfile::tempdir().unwrap();
    for at in repetition_bytes(&bytes) {
        let mut damaged = bytes.clone();
        damaged[at] = 0;
        let path = common::write_file(dir.path(), "bad.parquet", &damaged);
        let message = converted(&path).unwrap_err().to_string();
        assert!(
            message.ends_with("expected Parquet: the footer is damaged"),
            "{message}"
        );
        for name in &names[1..] {
            assert!(!message.contains(name), "{message}");
        }
    }
}
