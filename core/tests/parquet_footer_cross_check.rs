use crate::common;
use crate::common::csv_text::csv_text as converted;
use crate::common::parquet_footer::{footer_range, parquet_bytes, reframed, with_file_rows};

use arrow::array::{
    ArrayRef, BooleanArray, FixedSizeBinaryArray, Float32Array, Float64Array, Int32Array,
    Int64Array, ListArray, RecordBatch, StringArray,
};
use arrow::datatypes::Int32Type;
use parquet::basic::Compression;
use parquet::data_type::{Int96, Int96Type};
use parquet::file::metadata::{ParquetMetaData, RowGroupMetaData};
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::sync::Arc;

fn plain() -> WriterProperties {
    WriterProperties::builder()
        .set_compression(Compression::UNCOMPRESSED)
        .set_dictionary_enabled(false)
        .build()
}

fn flat_batch(rows: i64) -> RecordBatch {
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("id", Arc::new(Int64Array::from_iter_values(0..rows))),
        (
            "f",
            Arc::new(Float64Array::from_iter_values(
                (0..rows).map(|i| i as f64 / 3.0),
            )),
        ),
        (
            "s",
            Arc::new(StringArray::from_iter_values(
                (0..rows).map(|i| format!("s{}", i % 5)),
            )),
        ),
        (
            "g",
            Arc::new(Float32Array::from_iter_values(
                (0..rows).map(|i| i as f32 / 4.0),
            )),
        ),
    ];
    RecordBatch::try_from_iter(columns).unwrap()
}

fn nested_batch() -> RecordBatch {
    let items = ListArray::from_iter_primitive::<Int32Type, _, _>(
        (0..30).map(|i| Some((0..i % 4).map(Some).collect::<Vec<_>>())),
    );
    let columns: Vec<(&str, ArrayRef)> = vec![
        ("id", Arc::new(Int64Array::from_iter_values(0..30))),
        ("items", Arc::new(items)),
        (
            "flag",
            Arc::new(BooleanArray::from_iter((0..30).map(|i| Some(i % 3 == 0)))),
        ),
        (
            "fixed",
            Arc::new(
                FixedSizeBinaryArray::try_from_iter(
                    (0..30u8)
                        .map(|i| vec![i; 4])
                        .collect::<Vec<_>>()
                        .into_iter(),
                )
                .unwrap(),
            ),
        ),
        (
            "sparse",
            Arc::new(Int32Array::from_iter(
                (0..30).map(|i| (i % 2 == 0).then_some(i)),
            )),
        ),
    ];
    RecordBatch::try_from_iter(columns).unwrap()
}

fn list_only_batch() -> RecordBatch {
    let items = ListArray::from_iter_primitive::<Int32Type, _, _>(
        (0..5).map(|i| Some((0..i).map(Some).collect::<Vec<_>>())),
    );
    RecordBatch::try_from_iter(vec![("items", Arc::new(items) as ArrayRef)]).unwrap()
}

fn int96_bytes() -> Vec<u8> {
    let schema = Arc::new(parse_message_type("message m { required int96 t; }").unwrap());
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, Arc::new(plain())).unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut column = group.next_column().unwrap().unwrap();
    let values = (0..12u32)
        .map(|i| {
            let mut value = Int96::new();
            value.set_data(i, 0, 2_459_000 + i);
            value
        })
        .collect::<Vec<_>>();
    column
        .typed::<Int96Type>()
        .write_batch(&values, None, None)
        .unwrap();
    column.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn fixtures() -> Vec<(&'static str, Vec<u8>)> {
    let multi_group = WriterProperties::builder()
        .set_max_row_group_row_count(Some(7))
        .build();
    vec![
        ("flat", parquet_bytes(&flat_batch(50), Some(plain()))),
        ("empty", parquet_bytes(&flat_batch(0), Some(plain()))),
        (
            "grouped",
            parquet_bytes(&flat_batch(30), Some(multi_group.clone())),
        ),
        ("nested", parquet_bytes(&nested_batch(), Some(plain()))),
        (
            "nested_grouped",
            parquet_bytes(&nested_batch(), Some(multi_group)),
        ),
        ("int96", int96_bytes()),
    ]
}

fn cells(csv: &str) -> String {
    csv.split_once('\n')
        .map_or_else(String::new, |(_, rows)| rows.to_string())
}

#[test]
fn valid_files_of_every_shape_still_convert() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in fixtures() {
        let path = common::write_file(dir.path(), &format!("{name}.parquet"), &bytes);
        converted(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        iqleb_core::inspect(&path, None).unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[test]
fn no_footer_byte_damage_changes_the_converted_cells_without_a_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let mut changed = Vec::new();
    for (name, bytes) in fixtures()
        .into_iter()
        .filter(|(name, _)| !name.starts_with("nested"))
    {
        let reference =
            cells(&converted(&common::write_file(dir.path(), "ref.parquet", &bytes)).unwrap());
        for offset in footer_range(&bytes) {
            for mutate in [|_| 0x00u8, |_| 0xFF, |b| b ^ 0x55] {
                let mut damaged = bytes.clone();
                damaged[offset] = mutate(damaged[offset]);
                if damaged == bytes {
                    continue;
                }
                let path = common::write_file(dir.path(), "bad.parquet", &damaged);
                if converted(&path).is_ok_and(|out| cells(&out) != reference) {
                    changed.push((name, offset));
                }
            }
        }
    }
    assert!(changed.is_empty(), "{changed:?}");
}

fn with_group(
    metadata: ParquetMetaData,
    index: usize,
    edit: impl FnOnce(RowGroupMetaData) -> RowGroupMetaData,
) -> ParquetMetaData {
    let mut groups = metadata.row_groups().to_vec();
    groups[index] = edit(groups[index].clone());
    ParquetMetaData::new(metadata.file_metadata().clone(), groups)
}

fn with_values(group: RowGroupMetaData, column: usize, values: i64) -> RowGroupMetaData {
    let mut columns = group.columns().to_vec();
    columns[column] = columns[column]
        .clone()
        .into_builder()
        .set_num_values(values)
        .build()
        .unwrap();
    group
        .into_builder()
        .set_column_metadata(columns)
        .build()
        .unwrap()
}

fn with_rows(group: RowGroupMetaData, rows: i64) -> RowGroupMetaData {
    group.into_builder().set_num_rows(rows).build().unwrap()
}

fn assert_footer_damaged(name: &str, bytes: &[u8]) {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "bad.parquet", bytes);
    let error = converted(&path)
        .err()
        .unwrap_or_else(|| panic!("{name}: converted"));
    let suffix = "expected Parquet: the footer is damaged";
    assert!(error.to_string().ends_with(suffix), "{name}: {error}");
    assert_eq!(error.kind(), "invalid-data", "{name}");
    let inspected = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(inspected.to_string(), error.to_string(), "{name}");
}

#[test]
fn disagreeing_row_and_value_counts_are_refused_as_a_damaged_footer() {
    let flat = parquet_bytes(&flat_batch(50), Some(plain()));
    let grouped = parquet_bytes(
        &flat_batch(30),
        Some(
            WriterProperties::builder()
                .set_max_row_group_row_count(Some(7))
                .build(),
        ),
    );
    let nested = parquet_bytes(&nested_batch(), Some(plain()));
    assert_footer_damaged("file rows above the groups", &with_file_rows(&flat, 50, 51));
    assert_footer_damaged("file rows zero", &with_file_rows(&flat, 50, 0));
    assert_footer_damaged(
        "group rows apart from the file total",
        &reframed(&grouped, |m| with_group(m, 1, |g| with_rows(g, 6))),
    );
    assert_footer_damaged(
        "one value more than rows in a flat column",
        &reframed(&flat, |m| with_group(m, 0, |g| with_values(g, 1, 51))),
    );
    assert_footer_damaged(
        "one value fewer than rows in a flat column",
        &reframed(&flat, |m| with_group(m, 0, |g| with_values(g, 1, 49))),
    );
    assert_footer_damaged(
        "fewer values than rows in a list column",
        &reframed(&nested, |m| with_group(m, 0, |g| with_values(g, 1, 29))),
    );
    assert_footer_damaged(
        "negative rows",
        &reframed(&parquet_bytes(&list_only_batch(), Some(plain())), |m| {
            with_group(m, 0, |g| with_rows(g, -1))
        }),
    );
}
