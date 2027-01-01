use crate::common;
use crate::common::ipc_file::ipc_file;
use crate::common::options::options_for;
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{
    ArrayRef, Int64Array, ListBuilder, RecordBatch, StructArray, UInt64Array, UInt64Builder,
};
use arrow::datatypes::{DataType, Field};
use arrow::ipc::reader::FileReader;
use calamine::{open_workbook_auto, Data, Reader};
use common::{convert_to, inspect};
use iqleb_core::{convert, verify_output, CsvOptions, OutputFormat, StatsSource};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use parquet::file::properties::WriterProperties;
use serde_json::{json, Value};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn top_level() -> RecordBatch {
    RecordBatch::try_from_iter(vec![
        (
            "id",
            Arc::new(Int64Array::from(vec![1, 2, 3, 4])) as ArrayRef,
        ),
        (
            "v",
            Arc::new(UInt64Array::from(vec![
                Some(42),
                Some(1 << 63),
                Some(u64::MAX),
                None,
            ])) as ArrayRef,
        ),
    ])
    .unwrap()
}

fn nested() -> RecordBatch {
    let mut ids = ListBuilder::new(UInt64Builder::new());
    ids.values().append_slice(&[42, 1 << 63, u64::MAX]);
    ids.append(true);
    let meta = StructArray::from(vec![(
        Arc::new(Field::new("big", DataType::UInt64, true)),
        Arc::new(UInt64Array::from(vec![u64::MAX])) as ArrayRef,
    )]);
    RecordBatch::try_from_iter(vec![
        ("ids", Arc::new(ids.finish()) as ArrayRef),
        ("meta", Arc::new(meta) as ArrayRef),
    ])
    .unwrap()
}

fn sources(dir: &Path, batch: &RecordBatch) -> [PathBuf; 2] {
    let parquet = dir.join("pq.parquet");
    let properties = WriterProperties::builder()
        .set_max_row_group_row_count(Some(2))
        .build();
    std::fs::write(&parquet, parquet_bytes(batch, Some(properties))).unwrap();

    let arrow = dir.join("ipc.arrow");
    std::fs::write(&arrow, ipc_file(batch)).unwrap();
    [parquet, arrow]
}

fn read_back(path: &Path) -> RecordBatch {
    let file = File::open(path).unwrap();
    let batches: Vec<RecordBatch> = if path.extension().unwrap() == "parquet" {
        ParquetRecordBatchReaderBuilder::try_new(file)
            .unwrap()
            .build()
            .unwrap()
            .map(Result::unwrap)
            .collect()
    } else {
        FileReader::try_new(file, None)
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    arrow::compute::concat_batches(&batches[0].schema(), &batches).unwrap()
}

fn parquet_copy(input: &Path) -> PathBuf {
    let copy = input.with_file_name("copy.parquet");
    let options = options_for(OutputFormat::Parquet);
    convert(input, &copy, &options, |_| {}).expect("Parquet to Parquet should succeed");
    copy
}

#[test]
fn uint64_past_the_signed_range_writes_exact_digits_to_text_outputs() {
    let dir = tempfile::tempdir().unwrap();
    for input in sources(dir.path(), &top_level()) {
        let csv = convert_to(&input, OutputFormat::Csv);
        assert_eq!(
            std::fs::read_to_string(&csv).unwrap(),
            "id,v\n1,42\n2,9223372036854775808\n3,18446744073709551615\n4,\n",
            "{input:?}"
        );

        let jsonl = convert_to(&input, OutputFormat::Jsonl);
        assert_eq!(
            std::fs::read_to_string(&jsonl).unwrap(),
            "{\"id\":1,\"v\":42}\n\
             {\"id\":2,\"v\":9223372036854775808}\n\
             {\"id\":3,\"v\":18446744073709551615}\n\
             {\"id\":4,\"v\":null}\n",
            "{input:?}"
        );

        let json = convert_to(&input, OutputFormat::Json);
        let rows: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
        assert_eq!(
            rows,
            [
                json!({"id": 1, "v": 42}),
                json!({"id": 2, "v": 1u64 << 63}),
                json!({"id": 3, "v": u64::MAX}),
                json!({"id": 4, "v": null}),
            ],
            "{input:?}"
        );

        for (output, to) in [
            (csv, OutputFormat::Csv),
            (jsonl, OutputFormat::Jsonl),
            (json, OutputFormat::Json),
        ] {
            verify_output(
                &input,
                &output,
                to,
                4,
                None,
                &CsvOptions::default(),
                &Default::default(),
            )
            .unwrap_or_else(|e| panic!("{output:?} should verify: {e}"));
        }
    }
}

#[test]
fn uint64_keeps_its_type_and_exact_values_in_parquet_and_arrow_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let batch = top_level();
    let [parquet, arrow] = sources(dir.path(), &batch);
    for output in [
        parquet_copy(&parquet),
        convert_to(&parquet, OutputFormat::Arrow),
        convert_to(&arrow, OutputFormat::Parquet),
    ] {
        assert_eq!(
            read_back(&output).column_by_name("v"),
            batch.column_by_name("v"),
            "{output:?}"
        );
    }
}

#[test]
fn xlsx_keeps_uint64_past_fifteen_digits_as_text() {
    let dir = tempfile::tempdir().unwrap();
    for input in sources(dir.path(), &top_level()) {
        let xlsx = convert_to(&input, OutputFormat::Xlsx);
        let mut workbook = open_workbook_auto(&xlsx).unwrap();
        let range = workbook.worksheet_range_at(0).unwrap().unwrap();
        assert_eq!(range.get((1, 1)), Some(&Data::Float(42.0)), "{input:?}");
        assert_eq!(
            range.get((2, 1)),
            Some(&Data::String("9223372036854775808".to_string())),
            "{input:?}"
        );
        assert_eq!(
            range.get((3, 1)),
            Some(&Data::String("18446744073709551615".to_string())),
            "{input:?}"
        );
        assert!(
            matches!(range.get((4, 1)), None | Some(Data::Empty)),
            "{input:?}"
        );
    }
}

#[test]
fn inspect_labels_uint64_an_integer_with_exact_samples_and_extremes() {
    let dir = tempfile::tempdir().unwrap();
    let [parquet, arrow] = sources(dir.path(), &top_level());
    for (input, source, distinct) in [
        (parquet, StatsSource::Metadata, None),
        (arrow, StatsSource::Scan, Some(3)),
    ] {
        let info = inspect(&input);
        let v = &info.columns[1];
        assert_eq!(v.ui_type.to_string(), "integer", "{input:?}");
        let samples: Vec<Option<&str>> = info.sample.iter().map(|row| row[1].as_deref()).collect();
        assert_eq!(
            samples,
            [
                Some("42"),
                Some("9223372036854775808"),
                Some("18446744073709551615"),
                None
            ],
            "{input:?}"
        );
        assert_eq!(info.stats_scope.source, source, "{input:?}");
        assert_eq!(v.stats.null_count, Some(1), "{input:?}");
        assert_eq!(v.stats.min.as_deref(), Some("42"), "{input:?}");
        assert_eq!(
            v.stats.max.as_deref(),
            Some("18446744073709551615"),
            "{input:?}"
        );
        assert_eq!(v.stats.distinct, distinct, "{input:?}");
    }
}

#[test]
fn nested_uint64_leaves_past_the_signed_range_convert_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let batch = nested();
    let [parquet, arrow] = sources(dir.path(), &batch);
    for input in [&parquet, &arrow] {
        let jsonl = convert_to(input, OutputFormat::Jsonl);
        assert_eq!(
            std::fs::read_to_string(&jsonl).unwrap(),
            "{\"ids\":[42,9223372036854775808,18446744073709551615],\
             \"meta\":{\"big\":18446744073709551615}}\n",
            "{input:?}"
        );

        let json = convert_to(input, OutputFormat::Json);
        let rows: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
        assert_eq!(
            rows,
            [json!({"ids": [42, 1u64 << 63, u64::MAX], "meta": {"big": u64::MAX}})],
            "{input:?}"
        );

        let csv = convert_to(input, OutputFormat::Csv);
        assert_eq!(
            std::fs::read_to_string(&csv).unwrap(),
            "ids,meta\n\
             \"[42,9223372036854775808,18446744073709551615]\",\
             \"{\"\"big\"\":18446744073709551615}\"\n",
            "{input:?}"
        );

        let xlsx = convert_to(input, OutputFormat::Xlsx);
        let mut workbook = open_workbook_auto(&xlsx).unwrap();
        let range = workbook.worksheet_range_at(0).unwrap().unwrap();
        assert_eq!(
            range.get((1, 0)),
            Some(&Data::String(
                "[42,9223372036854775808,18446744073709551615]".into()
            )),
            "{input:?}"
        );
        assert_eq!(
            range.get((1, 1)),
            Some(&Data::String(r#"{"big":18446744073709551615}"#.into())),
            "{input:?}"
        );
    }

    for output in [
        parquet_copy(&parquet),
        convert_to(&parquet, OutputFormat::Arrow),
        convert_to(&arrow, OutputFormat::Parquet),
    ] {
        let copy = read_back(&output);
        for name in ["ids", "meta"] {
            assert_eq!(
                copy.column_by_name(name),
                batch.column_by_name(name),
                "{output:?} {name}"
            );
        }
    }
}
