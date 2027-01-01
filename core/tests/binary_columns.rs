use crate::common;
use crate::common::ipc_file::ipc_file;
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{
    Array, ArrayRef, BinaryArray, BinaryBuilder, BinaryViewArray, FixedSizeBinaryArray, Int64Array,
    LargeBinaryArray, ListArray, ListBuilder, RecordBatch,
};
use arrow::datatypes::DataType;
use arrow::ipc::reader::FileReader;
use calamine::{open_workbook_auto, Data, Reader};
use common::{convert_to, inspect};
use iqleb_core::OutputFormat;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use rusqlite::{params, Connection};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn large_value() -> Vec<u8> {
    (0..128 * 1024).map(|i| (i % 251) as u8).collect()
}

fn fixture_values() -> Vec<Option<Vec<u8>>> {
    vec![
        Some(vec![0x00, 0xff, 0x61]),
        Some(Vec::new()),
        None,
        Some(large_value()),
    ]
}

fn payload_batch(payload: ArrayRef) -> RecordBatch {
    let ids = Arc::new(Int64Array::from(vec![1, 2, 3, 4])) as ArrayRef;
    RecordBatch::try_from_iter_with_nullable(vec![("id", ids, false), ("payload", payload, true)])
        .unwrap()
}

fn as_slices(values: &[Option<Vec<u8>>]) -> impl Iterator<Item = Option<&[u8]>> {
    values.iter().map(Option::as_deref)
}

fn batch(values: &[Option<Vec<u8>>]) -> RecordBatch {
    payload_batch(Arc::new(as_slices(values).collect::<BinaryArray>()))
}

fn write_parquet(path: &Path, values: &[Option<Vec<u8>>]) {
    write_batch_parquet(path, batch(values));
}

fn write_batch_parquet(path: &Path, batch: RecordBatch) {
    std::fs::write(path, parquet_bytes(&batch, None)).unwrap();
}

fn write_batch_arrow(path: &Path, batch: RecordBatch) {
    std::fs::write(path, ipc_file(&batch)).unwrap();
}

fn large_binary_batch(values: &[Option<Vec<u8>>]) -> RecordBatch {
    payload_batch(Arc::new(as_slices(values).collect::<LargeBinaryArray>()))
}

fn fixed_binary_batch() -> (RecordBatch, Vec<Option<Vec<u8>>>) {
    let expected = vec![
        Some(vec![0x00, 0xff, 0x61]),
        Some(vec![0x00, 0x00, 0x00]),
        None,
        Some(vec![1, 2, 3]),
    ];
    let payload =
        FixedSizeBinaryArray::try_from_sparse_iter_with_size(as_slices(&expected), 3).unwrap();
    (payload_batch(Arc::new(payload)), expected)
}

fn binary_view_batch(values: &[Option<Vec<u8>>]) -> RecordBatch {
    payload_batch(Arc::new(as_slices(values).collect::<BinaryViewArray>()))
}

fn write_sqlite(path: &Path, values: &[Option<Vec<u8>>]) {
    let mut conn = Connection::open(path).unwrap();
    conn.execute_batch("CREATE TABLE blobs (id INTEGER, payload BLOB);")
        .unwrap();
    let tx = conn.transaction().unwrap();
    for (idx, value) in values.iter().enumerate() {
        tx.execute(
            "INSERT INTO blobs VALUES (?1, ?2)",
            params![(idx + 1) as i64, value],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    conn.close().unwrap();
}

fn assert_batch_bytes(batch: &RecordBatch, expected: &[Option<Vec<u8>>]) {
    assert_eq!(batch.schema().field(0).data_type(), &DataType::Int64);
    assert_eq!(batch.schema().field(1).data_type(), &DataType::Binary);
    let ids = batch
        .column(0)
        .as_any()
        .downcast_ref::<Int64Array>()
        .unwrap();
    let payload = batch
        .column(1)
        .as_any()
        .downcast_ref::<BinaryArray>()
        .unwrap();
    assert_eq!(ids.values(), &[1, 2, 3, 4]);
    assert_eq!(payload.len(), expected.len());
    for (row, value) in expected.iter().enumerate() {
        match value {
            Some(bytes) => {
                assert!(payload.is_valid(row), "row {row} unexpectedly null");
                assert_eq!(payload.value(row), bytes, "row {row} bytes changed");
            }
            None => assert!(payload.is_null(row), "row {row} should stay null"),
        }
    }
}

fn read_arrow(path: &Path) -> RecordBatch {
    let file = File::open(path).unwrap();
    let mut reader = FileReader::try_new(file, None).unwrap();
    let batch = reader.next().unwrap().unwrap();
    assert!(reader.next().is_none());
    batch
}

fn read_parquet(path: &Path) -> RecordBatch {
    let file = File::open(path).unwrap();
    let mut reader = ParquetRecordBatchReaderBuilder::try_new(file)
        .unwrap()
        .build()
        .unwrap();
    let batch = reader.next().unwrap().unwrap();
    assert!(reader.next().is_none());
    batch
}

#[test]
fn sqlite_blobs_reach_parquet_and_arrow_ipc_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let values = fixture_values();
    let sqlite = dir.path().join("sqlite-bytes.sqlite");
    write_sqlite(&sqlite, &values);

    let info = inspect(&sqlite);
    assert_eq!(info.columns[1].ui_type.to_string(), "binary");
    assert_eq!(info.sample[0][1].as_deref(), Some("base64:AP9h"));
    assert_eq!(info.sample[1][1].as_deref(), Some("base64:"));
    assert_eq!(info.sample[2][1], None);
    assert_eq!(info.columns[1].stats.null_count, Some(1));
    assert_eq!(info.columns[1].stats.min, None);
    assert_eq!(info.columns[1].stats.distinct, None);

    let parquet = convert_to(&sqlite, OutputFormat::Parquet);
    assert_batch_bytes(&read_parquet(&parquet), &values);

    let arrow = convert_to(&sqlite, OutputFormat::Arrow);
    assert_batch_bytes(&read_arrow(&arrow), &values);
}

#[test]
fn parquet_and_arrow_ipc_binary_readers_keep_exact_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let values = fixture_values();

    let parquet_input = dir.path().join("parquet-source.parquet");
    write_parquet(&parquet_input, &values);
    let parquet_info = inspect(&parquet_input);
    assert_eq!(parquet_info.columns[1].ui_type.to_string(), "binary");
    assert_eq!(parquet_info.sample[0][1].as_deref(), Some("base64:AP9h"));
    assert_eq!(parquet_info.sample[1][1].as_deref(), Some("base64:"));
    assert_eq!(parquet_info.sample[2][1], None);
    assert_eq!(parquet_info.columns[1].stats.null_count, Some(1));
    assert_eq!(parquet_info.columns[1].stats.min, None);
    assert_eq!(parquet_info.columns[1].stats.max, None);
    assert_eq!(parquet_info.columns[1].stats.distinct, None);
    let arrow_output = convert_to(&parquet_input, OutputFormat::Arrow);
    assert_batch_bytes(&read_arrow(&arrow_output), &values);

    let arrow_input = dir.path().join("arrow-source.arrow");
    write_batch_arrow(&arrow_input, batch(&values));
    let parquet_output = convert_to(&arrow_input, OutputFormat::Parquet);
    assert_batch_bytes(&read_parquet(&parquet_output), &values);

    let large_parquet = dir.path().join("large-binary-source.parquet");
    write_batch_parquet(&large_parquet, large_binary_batch(&values));
    let arrow_output = convert_to(&large_parquet, OutputFormat::Arrow);
    assert_batch_bytes(&read_arrow(&arrow_output), &values);

    let large_arrow = dir.path().join("large-binary-source.arrow");
    write_batch_arrow(&large_arrow, large_binary_batch(&values));
    let parquet_output = convert_to(&large_arrow, OutputFormat::Parquet);
    assert_batch_bytes(&read_parquet(&parquet_output), &values);

    let (fixed, fixed_values) = fixed_binary_batch();
    let fixed_parquet = dir.path().join("fixed-binary-source.parquet");
    write_batch_parquet(&fixed_parquet, fixed);
    let arrow_output = convert_to(&fixed_parquet, OutputFormat::Arrow);
    assert_batch_bytes(&read_arrow(&arrow_output), &fixed_values);

    let fixed_arrow = dir.path().join("fixed-binary-source.arrow");
    let (fixed, fixed_values) = fixed_binary_batch();
    write_batch_arrow(&fixed_arrow, fixed);
    let parquet_output = convert_to(&fixed_arrow, OutputFormat::Parquet);
    assert_batch_bytes(&read_parquet(&parquet_output), &fixed_values);

    let view_arrow = dir.path().join("view-binary-source.arrow");
    write_batch_arrow(&view_arrow, binary_view_batch(&values));
    let parquet_output = convert_to(&view_arrow, OutputFormat::Parquet);
    assert_batch_bytes(&read_parquet(&parquet_output), &values);
}

#[test]
fn a_nested_binary_leaf_stays_binary_and_renders_with_the_same_tag() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("nested-binary.parquet");

    let mut lists = ListBuilder::new(BinaryBuilder::new());
    lists.values().append_value([0x00, 0xff]);
    lists.values().append_value([]);
    lists.append(true);
    lists.append(false);
    let lists = Arc::new(lists.finish()) as ArrayRef;
    let batch = RecordBatch::try_from_iter(vec![("payloads", lists)]).unwrap();
    write_batch_parquet(&input, batch);

    let info = inspect(&input);
    assert_eq!(info.columns[0].ui_type.to_string(), "nested");
    assert_eq!(
        info.sample[0][0].as_deref(),
        Some(r#"["base64:AP8=","base64:"]"#)
    );
    assert_eq!(info.sample[1][0], None);

    let arrow = convert_to(&input, OutputFormat::Arrow);
    let native = read_arrow(&arrow);
    let native_schema = native.schema();
    let DataType::List(item) = native_schema.field(0).data_type() else {
        panic!(
            "binary list should stay nested: {:?}",
            native_schema.field(0)
        );
    };
    assert_eq!(item.data_type(), &DataType::Binary);
    let native_lists = native
        .column(0)
        .as_any()
        .downcast_ref::<ListArray>()
        .unwrap();
    assert!(native_lists.is_valid(0));
    assert!(native_lists.is_null(1));
    let native_values = native_lists
        .values()
        .as_any()
        .downcast_ref::<BinaryArray>()
        .unwrap();
    assert_eq!(native_values.value(0), &[0x00, 0xff]);
    assert!(native_values.value(1).is_empty());

    let json = convert_to(&input, OutputFormat::Json);
    let rows: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap();
    assert_eq!(
        rows[0]["payloads"],
        serde_json::json!(["base64:AP8=", "base64:"])
    );
    assert!(rows[1]["payloads"].is_null());
}

fn small_parquet(dir: &Path) -> (PathBuf, Vec<Option<Vec<u8>>>) {
    let values = vec![
        Some(vec![0x00, 0xff, 0x61]),
        Some(Vec::new()),
        None,
        Some(b"hello".to_vec()),
    ];
    let path = dir.join("text-boundary.parquet");
    write_parquet(&path, &values);
    (path, values)
}

#[test]
fn text_and_xlsx_outputs_use_one_tagged_representation() {
    let dir = tempfile::tempdir().unwrap();
    let (input, _) = small_parquet(dir.path());
    let expected = ["base64:AP9h", "base64:", "", "base64:aGVsbG8="];

    let json = convert_to(&input, OutputFormat::Json);
    let rows: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(json).unwrap()).unwrap();
    assert_eq!(rows[0]["payload"], expected[0]);
    assert_eq!(rows[1]["payload"], expected[1]);
    assert!(rows[2]["payload"].is_null());
    assert_eq!(rows[3]["payload"], expected[3]);

    let jsonl = convert_to(&input, OutputFormat::Jsonl);
    let rows: Vec<serde_json::Value> = std::fs::read_to_string(jsonl)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(rows[0]["payload"], expected[0]);
    assert_eq!(rows[1]["payload"], expected[1]);
    assert!(rows[2]["payload"].is_null());

    let csv = convert_to(&input, OutputFormat::Csv);
    let csv_text = std::fs::read_to_string(csv).unwrap();
    let csv_rows: Vec<&str> = csv_text
        .lines()
        .skip(1)
        .map(|line| line.split_once(',').unwrap().1)
        .collect();
    assert_eq!(csv_rows, expected);

    let xlsx = convert_to(&input, OutputFormat::Xlsx);
    let mut workbook = open_workbook_auto(xlsx).unwrap();
    let range = workbook.worksheet_range_at(0).unwrap().unwrap();
    assert_eq!(range.get((1, 1)), Some(&Data::String(expected[0].into())));
    assert_eq!(range.get((2, 1)), Some(&Data::String(expected[1].into())));
    assert!(matches!(range.get((3, 1)), None | Some(Data::Empty)));
    assert_eq!(range.get((4, 1)), Some(&Data::String(expected[3].into())));
}

#[test]
fn a_value_beyond_the_preallocation_ceiling_is_encoded_whole() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("wide-binary.parquet");
    let value: Vec<u8> = vec![0xff; (1 << 20) + 1];
    let payload = Arc::new(BinaryArray::from(vec![Some(value.as_slice())])) as ArrayRef;
    let batch = RecordBatch::try_from_iter(vec![("payload", payload)]).unwrap();
    write_batch_parquet(&input, batch);

    let csv = std::fs::read_to_string(convert_to(&input, OutputFormat::Csv)).unwrap();

    let cell = csv.lines().nth(1).unwrap();
    assert_eq!(cell.len(), "base64:".len() + value.len().div_ceil(3) * 4);
    assert!(cell.starts_with("base64:////"));
}
