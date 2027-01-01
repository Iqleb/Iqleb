use arrow::array::{
    Array, ArrayRef, AsArray, GenericListArray, GenericStringArray, OffsetSizeTrait, RecordBatch,
};
use arrow::datatypes::DataType;

fn starts_inside_char(first: u8) -> bool {
    (first as i8) < -0x40
}

fn split_value<O: OffsetSizeTrait>(array: &GenericStringArray<O>) -> Option<usize> {
    let data = array.value_data();
    let offsets = array.value_offsets();
    let filled = |row: &usize| offsets[*row] < offsets[*row + 1];
    let rest = (0..array.len()).find(|row| {
        filled(row) && starts_inside_char(data[offsets[*row].as_usize()]) && array.is_valid(*row)
    })?;
    Some((0..rest).rev().find(filled).unwrap_or(rest))
}

fn row_of<O: OffsetSizeTrait>(offsets: &[O], element: usize) -> usize {
    offsets.partition_point(|offset| offset.as_usize() <= element) - 1
}

fn in_list<O: OffsetSizeTrait>(list: &GenericListArray<O>, name: &str) -> Option<(String, usize)> {
    let (name, element) = invalid_value(list.values(), name)?;
    Some((name, row_of(list.value_offsets(), element)))
}

fn invalid_value(array: &ArrayRef, name: &str) -> Option<(String, usize)> {
    let owned = |row| (name.to_owned(), row);
    match array.data_type() {
        DataType::Utf8 => split_value(array.as_string::<i32>()).map(owned),
        DataType::LargeUtf8 => split_value(array.as_string::<i64>()).map(owned),
        DataType::Utf8View => {
            let bytes = array.as_string_view().clone().to_binary_view();
            (0..bytes.len())
                .find(|&row| bytes.is_valid(row) && std::str::from_utf8(bytes.value(row)).is_err())
                .map(owned)
        }
        DataType::Struct(fields) => array
            .as_struct()
            .columns()
            .iter()
            .zip(fields)
            .find_map(|(child, field)| invalid_value(child, &format!("{name}.{}", field.name()))),
        DataType::List(_) => in_list(array.as_list::<i32>(), name),
        DataType::LargeList(_) => in_list(array.as_list::<i64>(), name),
        DataType::FixedSizeList(_, size) => {
            let (name, element) = invalid_value(array.as_fixed_size_list().values(), name)?;
            Some((name, element / (*size as usize).max(1)))
        }
        DataType::Map(..) => {
            let map = array.as_map();
            let (name, element) =
                invalid_value(map.keys(), name).or_else(|| invalid_value(map.values(), name))?;
            Some((name, row_of(map.value_offsets(), element)))
        }
        _ => None,
    }
}

pub(super) fn invalid_text(batch: &RecordBatch) -> Option<(String, usize)> {
    batch
        .schema()
        .fields()
        .iter()
        .zip(batch.columns())
        .find_map(|(field, column)| invalid_value(column, field.name()))
}

#[cfg(test)]
mod tests;
