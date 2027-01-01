use crate::common::ipc_file::ipc_file;
use crate::common::parquet_footer::parquet_bytes;
use arrow::array::{ArrayRef, Decimal128Array, Int8Array, ListArray, RecordBatch};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field};
use iqleb_core::inspect;
use std::sync::Arc;

fn lists(values: ArrayRef) -> ArrayRef {
    Arc::new(ListArray::new(
        Arc::new(Field::new("element", values.data_type().clone(), true)),
        OffsetBuffer::from_lengths([2, 0, 0]),
        values,
        Some(NullBuffer::from(vec![true, true, false])),
    ))
}

#[test]
fn ipc_and_parquet_widen_nested_integers_and_report_decimal_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let amounts = Decimal128Array::from(vec![Some(150), None])
        .with_precision_and_scale(10, 2)
        .unwrap();
    let batch = RecordBatch::try_from_iter([
        (
            "n",
            lists(Arc::new(Int8Array::from(vec![Some(-127), None]))),
        ),
        ("cost", lists(Arc::new(amounts))),
    ])
    .unwrap();
    for (name, bytes) in [
        ("input.arrow", ipc_file(&batch)),
        ("input.parquet", parquet_bytes(&batch, None)),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let info = inspect(&path, None).unwrap();
        let widened = DataType::List(Arc::new(Field::new("element", DataType::Int64, true)));
        assert_eq!(info.columns[0].arrow_type, widened.to_string(), "{name}");
        assert_eq!(info.columns[1].arrow_type, "Utf8", "{name}");
        assert_eq!(
            info.sample,
            [
                [
                    Some("[-127,null]".to_string()),
                    Some("[1.50,null]".to_string())
                ],
                [Some("[]".to_string()), Some("[]".to_string())],
                [None, None],
            ],
            "{name}"
        );
        assert_eq!(
            info.notes,
            ["Changed column types: cost nested -> JSON text (decimal128(10, 2))"],
            "{name}"
        );
    }
}
