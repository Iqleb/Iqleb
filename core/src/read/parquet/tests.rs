use arrow::array::{ArrayRef, RecordBatch};
use arrow::datatypes::{DataType, Field, Schema};
use parquet::errors::ParquetError;
use std::path::Path;
use std::sync::Arc;

use super::errors::footer_error;
use super::normalize::{normalize_batch, plan_for, unsupported, Normalize};
use super::row_group_cumulative_sums;
use crate::nested::MAX_NESTED_DEPTH;
use crate::read::nested_leaf::normalize_nested;
use crate::IqlebError;

fn footer_refusal(error: ParquetError) -> String {
    footer_error(Path::new("f.parquet"), error).to_string()
}

#[test]
fn footer_errors_are_worded_by_variant_and_unsupported_ones_keep_their_text() {
    let damaged = |text: &str| format!("'f.parquet' isn't valid — expected Parquet: {text}");
    assert_eq!(
        footer_refusal(ParquetError::General("x".into())),
        damaged("the footer is damaged")
    );
    assert_eq!(
        footer_refusal(ParquetError::EOF("x".into())),
        damaged("the file is shorter than its footer says")
    );
    assert_eq!(
        footer_refusal(ParquetError::ArrowError(
            "Unable to decode ARROW:schema".into()
        )),
        damaged("the embedded Arrow schema is damaged")
    );
    for text in [
        "incompatible arrow schema, expected field named a got b",
        "the message is not Arrow Schema",
    ] {
        assert_eq!(
            footer_refusal(ParquetError::ArrowError(text.into())),
            damaged("the embedded Arrow schema is damaged")
        );
    }
    let utf8 = String::from_utf8(vec![0xff]).unwrap_err();
    assert_eq!(
        footer_refusal(ParquetError::External(Box::new(utf8))),
        damaged("the footer is damaged")
    );
    let invalid = vec![0xff];
    let str_utf8 = std::str::from_utf8(&invalid).unwrap_err();
    assert_eq!(
        footer_refusal(ParquetError::External(Box::new(str_utf8))),
        damaged("the footer is damaged")
    );
    for kept in [
        ParquetError::NYI("encryption".into()),
        ParquetError::ArrowError("Unable to convert parquet INT32 logical type".into()),
        ParquetError::External(Box::new(std::io::Error::other("disk"))),
    ] {
        let text = kept.to_string();
        assert!(footer_refusal(kept).ends_with(&text));
    }
}

#[test]
fn normalize_batch_error_preserves_source_path() {
    let path = Path::new("fixture.parquet");
    let schema = Arc::new(Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("b", DataType::Int64, true),
    ]));
    let batch = RecordBatch::try_from_iter(vec![(
        "a",
        Arc::new(arrow::array::Int64Array::from(vec![1])) as ArrayRef,
    )])
    .unwrap();
    let err = normalize_batch(path, &schema, &[Normalize::Keep], false, batch).unwrap_err();

    match &err {
        IqlebError::ReadFailed { path: err_path, .. } => {
            assert_eq!(err_path, &path.display().to_string());
            assert!(err.to_string().contains(&path.display().to_string()));
        }
        other => panic!("expected ReadFailed, got {other:?}"),
    }
}

#[test]
fn row_group_sums_saturate_instead_of_overflowing() {
    let huge = (i64::MAX, i64::MAX);
    let (rows, bytes) = row_group_cumulative_sums([huge, huge, huge].into_iter());

    assert_eq!(rows.len(), 3);
    assert_eq!(bytes.len(), 3);
    assert_eq!(
        rows[1],
        2 * i64::MAX as u64,
        "no overflow yet at two row groups"
    );
    assert_eq!(
        rows[2],
        u64::MAX,
        "third row group saturates instead of overflowing"
    );
    assert_eq!(
        bytes[2],
        u64::MAX,
        "third row group saturates instead of overflowing"
    );
}

fn nested_list_type_at_depth(depth: u32) -> DataType {
    let mut dt = DataType::Int64;
    for _ in 0..depth {
        dt = DataType::List(Arc::new(Field::new("item", dt, true)));
    }
    dt
}

#[test]
fn a_schema_at_the_ceiling_still_normalizes() {
    let dt = nested_list_type_at_depth(MAX_NESTED_DEPTH);
    let normalized = normalize_nested(&dt, "a", 0, unsupported)
        .expect("nesting at exactly the ceiling must normalize, not refuse");
    assert_eq!(
        normalized,
        Some(dt),
        "a plain nested List of Int64 must normalize to itself unchanged"
    );
}

#[test]
fn a_schema_past_the_ceiling_is_refused_instead_of_overflowing_the_stack() {
    let dt = nested_list_type_at_depth(3000);
    let err = normalize_nested(&dt, "a", 0, unsupported)
        .expect_err("nesting past the ceiling must be refused, not crash or silently pass");
    assert_eq!(err.kind(), "schema-too-deep", "{err}");
    assert!(
        err.to_string().contains("Column 'a'"),
        "the refusal should name the offending column: {err}"
    );
}

fn union_of_int_and_text() -> DataType {
    DataType::Union(
        arrow::datatypes::UnionFields::try_new(
            vec![0_i8, 1],
            vec![
                Field::new("i", DataType::Int64, true),
                Field::new("s", DataType::Utf8, true),
            ],
        )
        .unwrap(),
        arrow::datatypes::UnionMode::Sparse,
    )
}

#[test]
fn a_union_anywhere_inside_a_nested_column_is_refused_by_the_column_name() {
    let decimal = Field::new("amount", DataType::Decimal128(10, 2), true);
    let union = Field::new("u", union_of_int_and_text(), true);
    for dt in [
        DataType::Struct(vec![union.clone(), decimal.clone()].into()),
        DataType::Struct(vec![decimal.clone(), union.clone()].into()),
        DataType::List(Arc::new(union.clone())),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new("lv", DataType::ListView(Arc::new(union.clone())), true),
            ]
            .into(),
        ),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new_dictionary("d", DataType::Int32, union_of_int_and_text(), true),
            ]
            .into(),
        ),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new(
                    "r",
                    DataType::RunEndEncoded(
                        Arc::new(Field::new("run_ends", DataType::Int32, false)),
                        Arc::new(union.clone()),
                    ),
                    true,
                ),
            ]
            .into(),
        ),
        DataType::Map(
            Arc::new(Field::new(
                "entries",
                DataType::Struct(
                    vec![Field::new("key", DataType::Utf8, false), union.clone()].into(),
                ),
                false,
            )),
            false,
        ),
    ] {
        let err = plan_for(&Field::new("payload", dt.clone(), true))
            .err()
            .unwrap_or_else(|| panic!("{dt} was planned"));
        assert_eq!(err.kind(), "unsupported-parquet-column", "{dt}: {err}");
        assert!(err.to_string().contains("'payload'"), "{dt}: {err}");
    }
}

#[test]
fn a_column_past_the_ceiling_is_refused_even_after_a_leaf_that_falls_back() {
    let decimal = Field::new("amount", DataType::Decimal128(10, 2), true);
    let deep = Field::new(
        "deep",
        nested_list_type_at_depth(MAX_NESTED_DEPTH + 4),
        true,
    );
    for dt in [
        DataType::Struct(vec![decimal.clone(), deep.clone()].into()),
        DataType::Struct(
            vec![
                decimal.clone(),
                Field::new("lv", DataType::ListView(Arc::new(deep.clone())), true),
            ]
            .into(),
        ),
        DataType::Map(
            Arc::new(Field::new(
                "entries",
                DataType::Struct(vec![decimal.clone(), deep.clone()].into()),
                false,
            )),
            false,
        ),
    ] {
        let err = plan_for(&Field::new("payload", dt.clone(), true))
            .err()
            .unwrap_or_else(|| panic!("{dt} was planned"));
        assert_eq!(err.kind(), "schema-too-deep", "{dt}: {err}");
    }
}
