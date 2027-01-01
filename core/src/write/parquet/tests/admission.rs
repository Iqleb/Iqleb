use super::*;

#[test]
fn delayed_first_row_group_bounds_admission() {
    use std::sync::{Condvar, Mutex};
    use std::time::Duration;

    const DEADLOCK_GUARD: Duration = Duration::from_secs(600);

    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_gate = gate.clone();
    let (started_tx, started_rx) = std::sync::mpsc::channel();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let credits = Credits::new(Limits {
        items: 4,
        bytes: ENCODE_MEMORY_BYTES - METADATA_BYTES - 2 * MAX_BATCH_BYTES,
    });
    let worker_credits = credits.clone();
    let thread = std::thread::spawn(move || {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("delayed.parquet");
        let schema = test_schema();
        let schema_for_batches = schema.clone();
        let source = source_of(
            schema,
            (0..64).map(move |_| Ok(test_batches(&schema_for_batches).remove(0))),
        );
        let result = write_controlled(
            source,
            Destination {
                path: &path,
                display: &path,
            },
            Codec::None,
            37,
            &mut ProgressThrottle::new(|_: Progress| {}, None, 0, None),
            EncodeControl {
                jobs: 4,
                result_capacity: 1,
                credits: Some(worker_credits),
                metadata_bytes: None,
                before_encode: Some(Arc::new(move |index| {
                    started_tx.send(index).unwrap();
                    if index == 0 {
                        let (lock, wake) = &*worker_gate;
                        let mut released = lock.lock().unwrap();
                        while !*released {
                            released = wake.wait(released).unwrap();
                        }
                    }
                })),
            },
        );
        done_tx.send(result).unwrap();
    });
    let release = crate::convert::admission::ReleaseGate(gate);
    let mut seen = Vec::new();
    while !(0..4).all(|i| seen.contains(&i)) {
        seen.push(started_rx.recv_timeout(DEADLOCK_GUARD).unwrap());
    }
    let escaped = started_rx.recv_timeout(Duration::from_millis(200)).ok();
    let stalled = credits.snapshot();
    drop(release);
    done_rx
        .recv_timeout(DEADLOCK_GUARD)
        .expect("row-group retirement stalled")
        .unwrap();
    thread.join().unwrap();
    assert_eq!(stalled.0, 4);
    assert!(stalled.1 <= ENCODE_MEMORY_BYTES - METADATA_BYTES - 2 * MAX_BATCH_BYTES);
    let (live_count, live_bytes, peak_count, peak_bytes) = credits.snapshot();
    assert_eq!((live_count, live_bytes), (0, 0));
    assert_eq!(peak_count, 4);
    assert!(peak_bytes <= ENCODE_MEMORY_BYTES - METADATA_BYTES - 2 * MAX_BATCH_BYTES);
    assert!(
        seen.iter().all(|&i| i < 4) && escaped.is_none(),
        "row groups escaped the window: {seen:?}, {escaped:?}"
    );
}

#[test]
fn wide_unique_strings_fit_with_dictionary_workspace_and_row_splitting() {
    use arrow::array::ArrayRef;
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let fields = (0..2049)
        .map(|col| Field::new(format!("c{col}"), DataType::Utf8, false))
        .collect::<Vec<_>>();
    let schema = Arc::new(Schema::new(fields));
    let columns = (0..2049)
        .map(|col| {
            Arc::new(StringArray::from(
                (0..256)
                    .map(|row| format!("column-{col:04}-row-{row:04}"))
                    .collect::<Vec<_>>(),
            )) as ArrayRef
        })
        .collect();
    let batch = RecordBatch::try_new(schema.clone(), columns).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for jobs in [0, 4] {
        let path = dir.path().join(format!("unique-{jobs}.parquet"));
        write_jobs(
            &path,
            vec![batch.clone()],
            schema.clone(),
            Codec::Snappy,
            8192,
            jobs,
        );
        let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap()).unwrap();
        assert!(builder.metadata().num_row_groups() > 1);
        let reader = builder.build().unwrap();
        let batches = reader.collect::<Result<Vec<_>, _>>().unwrap();
        assert_eq!(
            arrow::compute::concat_batches(&schema, &batches).unwrap(),
            batch
        );
    }
}

fn assert_admitted_batch_round_trips(batch: RecordBatch) {
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let schema = batch.schema();
    let admission = ENCODE_MEMORY_BYTES - METADATA_BYTES - 2 * MAX_BATCH_BYTES;
    let dir = tempfile::tempdir().unwrap();
    for jobs in [0, 2] {
        let path = dir.path().join(format!("wide-{jobs}.parquet"));
        let credits = Credits::new(Limits {
            items: jobs.max(1),
            bytes: admission,
        });
        let source = source_of(schema.clone(), std::iter::once(Ok(batch.clone())));
        write_controlled(
            source,
            Destination {
                path: &path,
                display: &path,
            },
            Codec::Snappy,
            1 << 20,
            &mut ProgressThrottle::new(|_: Progress| {}, None, 0, None),
            EncodeControl {
                jobs,
                result_capacity: jobs.max(1),
                credits: Some(credits.clone()),
                metadata_bytes: None,
                before_encode: None,
            },
        )
        .unwrap();
        let (live_count, live_bytes, _, peak_bytes) = credits.snapshot();
        assert_eq!((live_count, live_bytes), (0, 0));
        assert!(peak_bytes <= admission, "{peak_bytes} > {admission}");
        let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap()).unwrap();
        assert!(builder.metadata().num_row_groups() > 1);
        let batches = builder
            .build()
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            arrow::compute::concat_batches(&schema, &batches).unwrap(),
            batch
        );
    }
}

#[test]
fn a_two_thousand_column_batch_is_cut_into_row_groups_that_fit() {
    use arrow::array::ArrayRef;

    let columns = 2000;
    let rows = 2048;
    let mut fields = vec![Field::new("id", DataType::Int64, false)];
    fields.extend((0..columns).map(|col| Field::new(format!("c{col}"), DataType::Float64, false)));
    let mut arrays: Vec<ArrayRef> = vec![Arc::new(arrow::array::Int64Array::from_iter_values(
        0..rows as i64,
    ))];
    arrays.extend((0..columns).map(|col| {
        Arc::new(Float64Array::from_iter_values(
            (0..rows).map(|row| ((row * 31 + col) % 10_000) as f64 / 10_000.0),
        )) as ArrayRef
    }));
    let batch = RecordBatch::try_new(Arc::new(Schema::new(fields)), arrays).unwrap();
    assert!(batch_bytes(&batch) >= 30 * MIB);
    assert_admitted_batch_round_trips(batch);
}

#[test]
fn a_wide_embedding_batch_is_cut_into_row_groups_that_fit() {
    use arrow::array::{ArrayRef, FixedSizeListArray};

    let rows = 15000;
    let dims = 1024;
    let item = Arc::new(Field::new("item", DataType::Float32, false));
    let values = Float32Array::from_iter_values((0..rows * dims).map(|i| (i % 997) as f32));
    let list = FixedSizeListArray::new(item.clone(), dims, Arc::new(values), None);
    let schema = Arc::new(Schema::new(vec![Field::new(
        "embedding",
        DataType::FixedSizeList(item, dims),
        false,
    )]));
    let batch = RecordBatch::try_new(schema, vec![Arc::new(list) as ArrayRef]).unwrap();
    assert_admitted_batch_round_trips(batch);
}

#[test]
fn nested_schema_uses_physical_leaf_count_for_encoding() {
    use arrow::array::{Array, ArrayRef, StructArray};
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let fields = (0..32)
        .map(|col| Field::new(format!("c{col}"), DataType::Utf8, true))
        .collect::<Vec<_>>();
    let arrays = (0..32)
        .map(|col| {
            Arc::new(StringArray::from(vec![Some(format!("value-{col}")), None])) as ArrayRef
        })
        .collect();
    let nested = StructArray::new(fields.into(), arrays, None);
    let schema = Arc::new(Schema::new(vec![Field::new(
        "nested",
        nested.data_type().clone(),
        false,
    )]));
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(nested)]).unwrap();
    let dir = tempfile::tempdir().unwrap();
    for jobs in [0, 4] {
        let path = dir.path().join(format!("nested-{jobs}.parquet"));
        write_jobs(
            &path,
            vec![batch.clone()],
            schema.clone(),
            Codec::Snappy,
            8192,
            jobs,
        );
        let mut reader = ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap())
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(reader.next().unwrap().unwrap(), batch);
        assert!(reader.next().is_none());
    }
}

#[test]
fn row_group_charge_counts_values_inside_a_single_list_row() {
    use arrow::array::{Array, BooleanBuilder, ListBuilder};

    let mut list = ListBuilder::new(BooleanBuilder::new());
    for _ in 0..100_000 {
        list.values().append_value(true);
    }
    list.append(true);
    let array = list.finish();
    let schema = Arc::new(Schema::new(vec![Field::new(
        "values",
        array.data_type().clone(),
        false,
    )]));
    let batch = RecordBatch::try_new(schema, vec![Arc::new(array)]).unwrap();
    assert_eq!(batch.num_rows(), 1);
    assert!(group_batch_bytes(&batch) >= 100_000 * 16);
}

#[test]
fn row_group_charge_counts_empty_ancestors_for_each_nested_leaf() {
    use arrow::array::new_null_array;

    let fields = vec![
        Field::new("a", DataType::Boolean, true),
        Field::new("b", DataType::Boolean, true),
    ];
    let data_type = DataType::List(Arc::new(Field::new(
        "item",
        DataType::Struct(fields.into()),
        true,
    )));
    let array = new_null_array(&data_type, 1024);
    let schema = Arc::new(Schema::new(vec![Field::new("values", data_type, true)]));
    let batch = RecordBatch::try_new(schema, vec![array]).unwrap();
    assert!(group_batch_bytes(&batch) >= 1024 * 2 * 16);
}

#[test]
fn a_schema_without_room_for_one_row_is_refused_naming_its_columns() {
    let dir = tempfile::tempdir().unwrap();
    for width in [4046usize, 4047, 4096] {
        let schema = Arc::new(Schema::new(
            (0..width)
                .map(|col| Field::new(format!("c{col}"), DataType::Int64, false))
                .collect::<Vec<_>>(),
        ));
        let batch = RecordBatch::try_new(
            schema.clone(),
            (0..width)
                .map(|_| Arc::new(arrow::array::Int64Array::from(vec![1i64])) as _)
                .collect(),
        )
        .unwrap();
        let path = dir.path().join(format!("one-{width}.parquet"));
        let source = source_of(schema, std::iter::once(Ok(batch)));
        let result = write_plain(source, &path, 1024);
        match result {
            Ok(()) => assert!(path.exists()),
            Err(error) => {
                assert_eq!(error.kind(), "needs-memory", "{width}: {error}");
                assert!(
                    error.to_string().contains(&format!("{width} columns")),
                    "{error}"
                );
                assert!(!path.exists(), "{width}: a refused write left {path:?}");
            }
        }
    }
}

fn write_schema_only(
    dir: &std::path::Path,
    width: usize,
) -> (std::path::PathBuf, Result<(), IqlebError>) {
    let schema = Arc::new(Schema::new(
        (0..width)
            .map(|col| Field::new(format!("c{col}"), DataType::Int64, true))
            .collect::<Vec<_>>(),
    ));
    let path = dir.join(format!("schema-{width}.parquet"));
    let source = source_of(schema, std::iter::empty());
    let result = write_plain(source, &path, 1024);
    (path, result)
}

#[test]
fn tables_of_thousands_of_columns_are_admitted_with_the_default_budget() {
    use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

    let dir = tempfile::tempdir().unwrap();
    for width in [5_000usize, 6_000, 20_000, 50_000] {
        let (path, result) = write_schema_only(dir.path(), width);
        result.unwrap_or_else(|error| panic!("{width}: {error}"));
        let builder = ParquetRecordBatchReaderBuilder::try_new(File::open(path).unwrap()).unwrap();
        assert_eq!(builder.schema().fields().len(), width);
    }
}

#[test]
fn a_table_beyond_the_encoder_workspace_is_refused_without_a_budget_hint() {
    let dir = tempfile::tempdir().unwrap();
    let (path, result) = write_schema_only(dir.path(), 400_000);
    let error = result.unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    let message = error.to_string();
    assert!(message.contains("limit is"), "{message}");
    assert!(!message.contains("IQLEB_MEMORY_BUDGET_MB"), "{message}");
    assert!(!path.exists());
}

fn string_rows(rows: usize, width: usize) -> BatchSource {
    let schema = Arc::new(Schema::new(vec![Field::new("c", DataType::Utf8, false)]));
    let value = "x".repeat(width);
    let column = arrow::array::StringArray::from(vec![value.as_str(); rows]);
    let batch = RecordBatch::try_new(schema.clone(), vec![Arc::new(column)]).unwrap();
    source_of(schema, std::iter::once(Ok(batch)))
}

fn write_string_rows(
    dir: &std::path::Path,
    rows: usize,
    width: usize,
) -> (std::path::PathBuf, Result<(), IqlebError>) {
    let path = dir.join(format!("strings-{rows}-{width}.parquet"));
    let result = write_plain(string_rows(rows, width), &path, 1 << 20);
    (path, result)
}

#[test]
fn a_batch_above_the_input_limit_is_split_by_rows_and_written_whole() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 12;
    let (path, result) = write_string_rows(dir.path(), rows, MAX_BATCH_BYTES / 10);
    result.unwrap();
    let reader = parquet::file::reader::SerializedFileReader::new(File::open(path).unwrap());
    use parquet::file::reader::FileReader;
    assert_eq!(
        reader.unwrap().metadata().file_metadata().num_rows(),
        rows as i64
    );
}

#[test]
fn a_single_row_above_the_input_limit_is_refused_naming_the_stage() {
    let dir = tempfile::tempdir().unwrap();
    let (_, result) = write_string_rows(dir.path(), 1, MAX_BATCH_BYTES + MIB);
    let error = result.unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(error.to_string().contains("Parquet input batch"), "{error}");
}

fn ten_rows() -> RecordBatch {
    let column = arrow::array::StringArray::from(vec!["x".repeat(100); 10]);
    RecordBatch::try_from_iter([("c", Arc::new(column) as arrow::array::ArrayRef)]).unwrap()
}

fn piece_rows(batch: RecordBatch, limit: usize) -> Vec<usize> {
    crate::convert::admission::bounded_to(
        std::path::Path::new("t.parquet"),
        std::iter::once(Ok(batch)),
        limit,
    )
    .map(|piece| piece.unwrap().num_rows())
    .collect()
}

#[test]
fn a_batch_exactly_at_the_limit_is_not_split_and_one_byte_below_is() {
    let bytes = batch_bytes(&ten_rows());
    assert_eq!(piece_rows(ten_rows(), bytes), vec![10]);
    assert_eq!(piece_rows(ten_rows(), bytes - 1).iter().sum::<usize>(), 10);
    assert!(piece_rows(ten_rows(), bytes - 1).len() > 1);
}

#[test]
fn an_oversized_batch_is_cut_into_the_fewest_equal_pieces_of_half_the_limit() {
    let bytes = batch_bytes(&ten_rows());
    let limit = 2 * bytes.div_ceil(4);
    assert_eq!(piece_rows(ten_rows(), limit), vec![3, 3, 3, 1]);
}

#[test]
fn two_oversized_rows_become_two_pieces_and_a_lone_row_passes_through() {
    let two = ten_rows().slice(0, 2);
    assert_eq!(piece_rows(two, 16), vec![1, 1]);
    assert_eq!(piece_rows(ten_rows().slice(0, 1), 16), vec![1]);
}
