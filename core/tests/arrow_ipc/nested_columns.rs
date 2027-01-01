use super::support::*;
use crate::common;
use crate::common::ipc_file::ipc_file;
use arrow::array::{DictionaryArray, Int32Array, Int64Array, RecordBatch, StringArray};
use arrow::datatypes::{DataType, Field, Int32Type, Schema};
use common::{convert_to, inspect};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;
use std::sync::Arc;

#[test]
fn an_unsupported_arrow_column_is_not_reported_as_a_parquet_column() {
    use arrow::array::{ArrayRef, UnionArray};
    use arrow::buffer::ScalarBuffer;
    use arrow::datatypes::{UnionFields, UnionMode};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("union.arrow");

    let union_fields = UnionFields::try_new(
        vec![0_i8, 1],
        vec![
            Field::new("n", DataType::Int32, false),
            Field::new("s", DataType::Utf8, false),
        ],
    )
    .unwrap();
    let children: Vec<ArrayRef> = vec![
        Arc::new(Int32Array::from(vec![7])),
        Arc::new(StringArray::from(vec!["alpha"])),
    ];
    let choice = UnionArray::try_new(
        union_fields.clone(),
        ScalarBuffer::from(vec![0_i8, 1]),
        Some(ScalarBuffer::from(vec![0_i32, 0])),
        children,
    )
    .unwrap();

    let schema = Arc::new(Schema::new(vec![Field::new(
        "choice",
        DataType::Union(union_fields, UnionMode::Dense),
        false,
    )]));
    let batch = RecordBatch::try_new(schema, vec![Arc::new(choice) as ArrayRef]).unwrap();

    std::fs::write(&path, ipc_file(&batch)).unwrap();

    let err = iqleb_core::inspect(&path, None).unwrap_err();
    assert!(matches!(err, IqlebError::UnsupportedArrowColumn { .. }));
    assert_eq!(err.kind(), "unsupported-arrow-column");
    assert!(err.to_string().contains("choice"));
    assert!(!err.to_string().to_lowercase().contains("parquet"));
}

fn write_arrow(path: &Path, column: &str, array: arrow::array::ArrayRef) {
    let batch = RecordBatch::try_from_iter(vec![(column, array)]).unwrap();
    std::fs::write(path, ipc_file(&batch)).unwrap();
}

#[test]
fn a_struct_with_time_and_dictionary_members_keeps_its_nulls() {
    use arrow::array::{ArrayRef, StructArray, Time64MicrosecondArray};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("members.arrow");
    let payload = StructArray::from(vec![
        (
            Arc::new(Field::new(
                "at",
                DataType::Time64(arrow::datatypes::TimeUnit::Microsecond),
                true,
            )),
            Arc::new(Time64MicrosecondArray::from(vec![
                Some(32_400_000_000),
                None,
            ])) as ArrayRef,
        ),
        (
            Arc::new(Field::new(
                "label",
                DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8)),
                true,
            )),
            Arc::new(DictionaryArray::<Int32Type>::from_iter([Some("red"), None])) as ArrayRef,
        ),
        (
            Arc::new(Field::new("note", DataType::Utf8, true)),
            Arc::new(StringArray::from(vec![None, Some("x")])) as ArrayRef,
        ),
    ]);
    write_arrow(&path, "payload", Arc::new(payload));

    assert_eq!(
        jsonl_cells(&path, "payload"),
        vec![
            serde_json::json!(r#"{"at":"09:00:00","label":"red","note":null}"#),
            serde_json::json!(r#"{"at":null,"label":null,"note":"x"}"#),
        ]
    );
}

#[test]
fn a_union_inside_a_nested_column_is_refused_by_the_column_name() {
    use arrow::array::{Array, ArrayRef, Int64Array, StructArray, UnionArray};
    use arrow::buffer::ScalarBuffer;
    use arrow::datatypes::UnionFields;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested_union.arrow");
    let union_fields = UnionFields::try_new(
        vec![0_i8, 1],
        vec![
            Field::new("i", DataType::Int64, true),
            Field::new("s", DataType::Utf8, true),
        ],
    )
    .unwrap();
    let choice = UnionArray::try_new(
        union_fields,
        ScalarBuffer::from(vec![0_i8, 1]),
        None,
        vec![
            Arc::new(Int64Array::from(vec![Some(7), None])),
            Arc::new(StringArray::from(vec![None, Some("seven")])),
        ],
    )
    .unwrap();
    let payload = StructArray::from(vec![
        (
            Arc::new(Field::new("u", choice.data_type().clone(), true)),
            Arc::new(choice) as ArrayRef,
        ),
        (
            Arc::new(Field::new("n", DataType::Int64, true)),
            Arc::new(Int64Array::from(vec![1, 2])) as ArrayRef,
        ),
    ]);
    write_arrow(&path, "payload", Arc::new(payload));

    for to in [
        OutputFormat::Jsonl,
        OutputFormat::Csv,
        OutputFormat::Parquet,
    ] {
        let output = path.with_extension(to.extension());
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        let err = convert(&path, &output, &options, |_| {}).unwrap_err();
        assert_eq!(err.kind(), "unsupported-arrow-column", "{to:?}: {err}");
        assert!(err.to_string().contains("'payload'"), "{to:?}: {err}");
        assert!(!output.exists(), "{to:?}");
    }
    let err = iqleb_core::inspect(&path, None).unwrap_err();
    assert_eq!(err.kind(), "unsupported-arrow-column", "{err}");
    assert!(err.to_string().contains("'payload'"), "{err}");
}

#[test]
fn top_level_list_view_columns_convert_as_nested_lists() {
    use arrow::array::{ArrayRef, LargeListViewArray, ListViewArray};
    use arrow::buffer::{NullBuffer, ScalarBuffer};

    let dir = tempfile::tempdir().unwrap();
    let values: ArrayRef = Arc::new(Int64Array::from(vec![1, 2, 3]));
    let field = Arc::new(Field::new("item", DataType::Int64, true));
    let nulls = Some(NullBuffer::from(vec![true, true, false, true]));
    let list_view = ListViewArray::new(
        field.clone(),
        ScalarBuffer::from(vec![0_i32, 2, 0, 2]),
        ScalarBuffer::from(vec![2_i32, 0, 0, 1]),
        values.clone(),
        nulls.clone(),
    );
    let large = LargeListViewArray::new(
        field,
        ScalarBuffer::from(vec![0_i64, 2, 0, 2]),
        ScalarBuffer::from(vec![2_i64, 0, 0, 1]),
        values,
        nulls,
    );
    for (name, array) in [
        ("list_view", Arc::new(list_view) as ArrayRef),
        ("large_list_view", Arc::new(large) as ArrayRef),
    ] {
        let path = dir.path().join(format!("{name}.arrow"));
        write_arrow(&path, "v", array);
        assert_eq!(
            jsonl_cells(&path, "v"),
            vec![
                serde_json::json!([1, 2]),
                serde_json::json!([]),
                serde_json::Value::Null,
                serde_json::json!([3]),
            ],
            "{name}"
        );
        assert_eq!(
            inspect(&path).columns.len(),
            1,
            "{name} must be inspectable"
        );
    }
}

#[test]
fn top_level_run_end_encoded_columns_convert_as_their_values() {
    use arrow::array::{ArrayRef, RunArray};
    use arrow::datatypes::Int32Type;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ree.arrow");
    let runs = RunArray::<Int32Type>::try_new(
        &Int32Array::from(vec![2, 3]),
        &StringArray::from(vec!["a", "b"]),
    )
    .unwrap();
    write_arrow(&path, "v", Arc::new(runs) as ArrayRef);
    assert_eq!(
        jsonl_cells(&path, "v"),
        vec![
            serde_json::json!("a"),
            serde_json::json!("a"),
            serde_json::json!("b"),
        ]
    );
    let parquet = convert_to(&path, OutputFormat::Parquet);
    assert_eq!(parquet_rows(&parquet), 3);
    let schema = arrow_schema(&convert_to(&parquet, OutputFormat::Arrow));
    assert_eq!(schema.field(0).data_type(), &DataType::Utf8);
}
