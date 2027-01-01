use super::*;
use arrow::array::{
    ArrayRef, BinaryArray, BinaryViewArray, FixedSizeBinaryArray, LargeBinaryArray,
};
use std::sync::Arc;

#[test]
fn binary_cells_borrow_the_batch_and_preserve_nulls() {
    let payload = b"binary payload beyond the inline view size".as_slice();
    let values = [None, Some(payload)];
    let arrays: [ArrayRef; 4] = [
        Arc::new(BinaryArray::from_iter(values)),
        Arc::new(LargeBinaryArray::from_iter(values)),
        Arc::new(BinaryViewArray::from_iter(values)),
        Arc::new(
            FixedSizeBinaryArray::try_from_sparse_iter_with_size(
                values.into_iter(),
                payload.len() as i32,
            )
            .unwrap(),
        ),
    ];
    for array in arrays {
        let batch = RecordBatch::try_from_iter([("data", array)]).unwrap();
        let column = Column::of(batch.schema().field(0));
        let input = Path::new("source.arrow");
        assert!(matches!(
            column.cell(&batch, 0, 0, input).unwrap(),
            Cell::Value(Value::Null)
        ));
        let Cell::Bytes(bytes) = column.cell(&batch, 0, 1, input).unwrap() else {
            panic!("expected binary data");
        };
        assert_eq!(bytes, payload);
        assert!(std::ptr::eq(
            bytes,
            crate::binary::value(batch.column(0).as_ref(), 1)
        ));
    }
}
