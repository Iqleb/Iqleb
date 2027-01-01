use super::support::*;
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, ColumnInfo, OutputFormat, UiType};

fn nested_at_depth(open: &str, close: &str, extension: &str, depth: usize) -> Vec<u8> {
    let value = open.repeat(depth) + "1" + &close.repeat(depth);
    let record = format!(r#"{{"a":{value}}}"#);
    if extension == "json" {
        format!("[{record}]").into_bytes()
    } else {
        format!("{record}\n").into_bytes()
    }
}

fn for_each_inspected_column(depth: usize, check: impl Fn(&str, &ColumnInfo)) {
    for (open, close, kind) in [("[", "]", "List"), (r#"{"a":"#, "}", "Struct")] {
        for extension in ["json", "jsonl"] {
            let label = format!("{kind}, .{extension}");
            let case = place(&nested_at_depth(open, close, extension, depth), extension);
            let info = inspect(&case.path, None).unwrap_or_else(|e| {
                panic!("{label} at {depth} levels must inspect, not crash or error, got {e}")
            });
            assert_eq!(
                info.columns.len(),
                1,
                "{label}: expected the single 'a' column"
            );
            check(&label, &info.columns[0]);
        }
    }
}

#[test]
fn a_deeply_nested_json_value_past_the_crash_floor_converts_instead_of_overflowing_the_stack() {
    let bytes = nested_at_depth("[", "]", "json", 124);
    let case = place(&bytes, "json");
    let out = case.path.with_extension("out.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(&case.path, &out, &options, |_| {})
        .expect("124 levels of nesting must convert, not crash or error");
    assert_eq!(report.rows, 1, "the single record must still convert");
}

#[test]
fn a_value_at_the_ceiling_still_decodes_as_a_real_nested_column() {
    for_each_inspected_column(32, |label, column| {
        assert_eq!(
            column.ui_type,
            UiType::Nested,
            "{label}: real-world-shaped nesting must still decode as a genuine nested \
             column, not blanket-degrade to text — that would trivially satisfy the crash \
             floor test below by disabling the feature instead of fixing the crash"
        );
    });
}

#[test]
fn arrows_json_decoder_crash_floor_is_never_let_through() {
    for_each_inspected_column(59, |label, column| {
        assert_ne!(
            column.ui_type,
            UiType::Nested,
            "{label}: a value nested at Arrow's own measured crash floor (59) must not \
             reach Arrow's JSON decoder as a real nested column — MAX_INFERENCE_DEPTH must \
             stay under this depth, not just under infer_value_type's own crash floor"
        );
    });
}

fn nested_list_parquet_at_depth(depth: u32) -> Case {
    use arrow::array::{ArrayRef, Int64Array, ListArray, RecordBatch};
    use arrow::buffer::OffsetBuffer;
    use arrow::datatypes::{Field, Schema};
    use parquet::arrow::ArrowWriter;
    use std::sync::Arc;

    let mut array: ArrayRef = Arc::new(Int64Array::from(vec![Some(1i64)]));
    for _ in 0..depth {
        let field = Arc::new(Field::new("item", array.data_type().clone(), true));
        let offsets = OffsetBuffer::new(vec![0i32, 1i32].into());
        array = Arc::new(ListArray::new(field, offsets, array, None));
    }
    let schema = Arc::new(Schema::new(vec![Field::new(
        "a",
        array.data_type().clone(),
        true,
    )]));
    let batch = RecordBatch::try_new(schema.clone(), vec![array]).expect("build nested batch");

    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("seed.parquet");
    let file = std::fs::File::create(&path).expect("create seed");
    let mut writer = ArrowWriter::try_new(file, schema, None).expect("open parquet writer");
    writer.write(&batch).expect("write nested batch");
    writer.close().expect("close parquet writer");
    Case { _dir: dir, path }
}

#[test]
fn a_parquet_sourced_nested_schema_past_the_ceiling_is_refused_cleanly() {
    let case = nested_list_parquet_at_depth(40);

    let err = inspect(&case.path, None)
        .expect_err("40 levels of Parquet-sourced nesting must be refused, not crash or succeed");
    assert_eq!(err.kind(), "schema-too-deep", "{err}");
    assert!(
        err.to_string().contains("Column 'a'"),
        "the refusal should name the offending column: {err}"
    );

    let out = case.path.with_extension("out.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let err = convert(&case.path, &out, &options, |_| {})
        .expect_err("40 levels of Parquet-sourced nesting must be refused, not crash or succeed");
    assert_eq!(err.kind(), "schema-too-deep", "{err}");
}

#[test]
fn a_parquet_sourced_nesting_at_the_ceiling_still_converts() {
    let case = nested_list_parquet_at_depth(32);

    let info = inspect(&case.path, None).unwrap_or_else(|e| {
        panic!(
            "32 levels of nesting is at the ceiling, not past it — must \
                                     inspect cleanly, got {e}"
        )
    });
    assert_eq!(info.columns.len(), 1, "expected the single 'a' column");
    assert_eq!(
        info.columns[0].ui_type,
        UiType::Nested,
        "nesting at the ceiling must still inspect as a genuine nested column"
    );

    let out = case.path.with_extension("out.jsonl");
    let options = options_for(OutputFormat::Jsonl);
    let report = convert(&case.path, &out, &options, |_| {}).unwrap_or_else(|e| {
        panic!(
            "32 levels of nesting is at the ceiling, not past it — must \
                                     convert cleanly, got {e}"
        )
    });
    assert_eq!(report.rows, 1, "the single record must convert");
}
