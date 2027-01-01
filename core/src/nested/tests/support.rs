use super::*;

pub(super) fn rendered_directly(array: &ArrayRef, row: usize) -> String {
    let crumb = Crumb {
        name: "payload",
        parent: None,
    };
    let mut out = Vec::new();
    write_json(
        array.as_ref(),
        row,
        0,
        &crumb,
        Path::new("input.parquet"),
        &mut out,
    )
    .expect("the fixture renders");
    String::from_utf8(out).expect("rendered json is utf-8")
}

pub(super) fn nested_list_array_at_depth(depth: u32) -> ArrayRef {
    use arrow::buffer::OffsetBuffer;

    let mut array: ArrayRef = Arc::new(Int64Array::from(vec![Some(1i64)]));
    for _ in 0..depth {
        let field = Arc::new(Field::new("item", array.data_type().clone(), true));
        let offsets = OffsetBuffer::new(vec![0i32, 1i32].into());
        array = Arc::new(ListArray::new(field, offsets, array, None));
    }
    array
}
