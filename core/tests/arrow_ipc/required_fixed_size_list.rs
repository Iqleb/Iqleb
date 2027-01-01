use crate::common;
use arrow::array::{
    Array, ArrayRef, FixedSizeListArray, Int64Array, LargeListArray, ListArray, MapArray,
    RecordBatch, StructArray,
};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::writer::FileWriter;
use common::{convert_to, write_file};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
enum Item {
    List,
    LargeList,
    FixedSizeList,
    Map,
}

const ITEMS: [Item; 4] = [Item::List, Item::LargeList, Item::FixedSizeList, Item::Map];

fn item_column(item: Item, valid: &[bool; 6]) -> ArrayRef {
    let values = Arc::new(Int64Array::from(vec![1, 2, 3, 4]));
    let nulls = Some(NullBuffer::from(valid.to_vec()));
    let counts = [1, 1, 0, 0, 1, 1];
    let inner = Arc::new(Field::new("item", DataType::Int64, false));
    match item {
        Item::List => Arc::new(
            ListArray::try_new(inner, OffsetBuffer::from_lengths(counts), values, nulls).unwrap(),
        ),
        Item::LargeList => Arc::new(
            LargeListArray::try_new(inner, OffsetBuffer::from_lengths(counts), values, nulls)
                .unwrap(),
        ),
        Item::FixedSizeList => {
            let values = Arc::new(Int64Array::from(vec![1, 2, 0, 0, 3, 4]));
            Arc::new(FixedSizeListArray::try_new(inner, 1, values, nulls).unwrap())
        }
        Item::Map => {
            let keys = Arc::new(Int64Array::from(vec![10, 20, 30, 40]));
            let entries = StructArray::from(vec![
                (
                    Arc::new(Field::new("key", DataType::Int64, false)),
                    keys as ArrayRef,
                ),
                (
                    Arc::new(Field::new("value", DataType::Int64, false)),
                    values as ArrayRef,
                ),
            ]);
            let field = Arc::new(Field::new("entries", entries.data_type().clone(), false));
            Arc::new(
                MapArray::try_new(
                    field,
                    OffsetBuffer::from_lengths(counts),
                    entries,
                    nulls,
                    false,
                )
                .unwrap(),
            )
        }
    }
}

fn column_batch(item: Item, valid_slots: &[bool; 3]) -> RecordBatch {
    let valid_items = valid_slots.map(|slot| [slot, slot]).concat();
    let child = item_column(item, &valid_items.try_into().unwrap());
    let field = Arc::new(Field::new("item", child.data_type().clone(), true));
    let nulls = Some(NullBuffer::from(vec![true, false, true]));
    let column = FixedSizeListArray::try_new(field.clone(), 2, child, nulls).unwrap();
    RecordBatch::try_new(
        Arc::new(Schema::new(vec![Field::new(
            "a",
            DataType::FixedSizeList(field, 2),
            true,
        )])),
        vec![Arc::new(column)],
    )
    .unwrap()
}

fn write_ipc(dir: &Path, name: &str, batch: &RecordBatch, required: bool) -> std::path::PathBuf {
    let DataType::FixedSizeList(field, size) = batch.schema().field(0).data_type().clone() else {
        unreachable!()
    };
    let declared = Schema::new(vec![Field::new(
        "a",
        DataType::FixedSizeList(
            Arc::new(field.as_ref().clone().with_nullable(!required)),
            size,
        ),
        true,
    )]);
    let mut bytes = Vec::new();
    let mut writer = FileWriter::try_new(&mut bytes, &declared).unwrap();
    writer.write(batch).unwrap();
    writer.finish().unwrap();
    drop(writer);
    write_file(dir, name, bytes)
}

fn cells(path: &Path, to: OutputFormat) -> String {
    std::fs::read_to_string(convert_to(path, to)).unwrap()
}

#[test]
fn required_items_that_are_null_under_a_null_slot_convert_like_optional_ones() {
    for item in ITEMS {
        let dir = tempfile::tempdir().unwrap();
        let batch = column_batch(item, &[true, false, true]);
        let required = write_ipc(dir.path(), "required.arrow", &batch, true);
        let optional = write_ipc(dir.path(), "optional.arrow", &batch, false);
        let expected = cells(&optional, OutputFormat::Jsonl);
        assert_eq!(
            expected.lines().nth(1).unwrap(),
            r#"{"a":null}"#,
            "{item:?}"
        );
        assert_eq!(cells(&required, OutputFormat::Jsonl), expected, "{item:?}");
        assert_eq!(
            cells(&required, OutputFormat::Csv),
            cells(&optional, OutputFormat::Csv)
        );
        let parquet = convert_to(&required, OutputFormat::Parquet);
        assert_eq!(cells(&parquet, OutputFormat::Jsonl), expected, "{item:?}");
    }
}

#[test]
fn a_required_item_that_is_null_in_a_valid_slot_is_still_refused() {
    for item in ITEMS {
        let dir = tempfile::tempdir().unwrap();
        let batch = column_batch(item, &[true, false, false]);
        let path = write_ipc(dir.path(), "valid_slot.arrow", &batch, true);
        let options = ConvertOptions {
            to: OutputFormat::Jsonl,
            ..Default::default()
        };
        let error = convert(&path, &dir.path().join("out.jsonl"), &options, |_| {})
            .expect_err("must be refused");
        assert!(
            matches!(
                error,
                IqlebError::ValueOutOfRange { .. } | IqlebError::InvalidData { .. }
            ),
            "{item:?}: {error}"
        );
    }
}
