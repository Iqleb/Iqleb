use arrow::array::StringArray;
use arrow::array::{
    Array, ArrayRef, AsArray, DictionaryArray, Int32Array, ListArray, RecordBatch, StructArray,
};
use arrow::buffer::Buffer;
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Int32Type, Schema, SchemaRef};
use arrow::ipc::reader::FileReader;
use arrow::ipc::writer::{DictionaryHandling, FileWriter, IpcWriteOptions};
use arrow::ipc::{root_as_footer, MetadataVersion};
use std::sync::Arc;

use super::accumulate::{Accumulated, Accumulator, OpenError};
use crate::read::guard::Budget;
use crate::test_support::Xorshift;

#[derive(Clone, Copy)]
enum Wrap {
    List,
    Struct,
}

fn arrow_ipc_reader_family(columns: usize, batches: usize) -> Vec<u8> {
    wrapped_family(Wrap::List, columns, batches)
}

fn wrapped_family(wrap: Wrap, columns: usize, batches: usize) -> Vec<u8> {
    let mut seed = Xorshift(13);
    let words: ArrayRef = Arc::new(StringArray::from_iter_values(
        (0..batches).map(|i| format!("w{i}-{}", seed.next() % 1000)),
    ));
    let inner = DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let item = Arc::new(Field::new("item", inner, true));
    let item = match wrap {
        Wrap::List => item,
        Wrap::Struct => Arc::new(Field::clone(&item).with_nullable(false)),
    };
    let value_type = match wrap {
        Wrap::List => DataType::List(item.clone()),
        Wrap::Struct => DataType::Struct(vec![item.clone()].into()),
    };
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(value_type));
    let fields: Vec<Field> = (0..columns)
        .map(|c| Field::new(format!("c{c}"), kind.clone(), false))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let options = IpcWriteOptions::default().with_dictionary_handling(DictionaryHandling::Delta);
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new_with_options(&mut out, &schema, options).unwrap();
    for batch in 1..=batches {
        let keys = Int32Array::from_iter_values(0..batch as i32);
        let items = DictionaryArray::<Int32Type>::try_new(keys, words.slice(0, batch)).unwrap();
        let items: ArrayRef = Arc::new(items);
        let values: ArrayRef = match wrap {
            Wrap::List => Arc::new(ListArray::new(
                item.clone(),
                OffsetBuffer::from_lengths(std::iter::repeat_n(1, batch)),
                items,
                None,
            )),
            Wrap::Struct => Arc::new(StructArray::new(
                vec![item.clone()].into(),
                vec![items],
                None,
            )),
        };
        let arrays: Vec<ArrayRef> = (0..columns)
            .map(|_| {
                let keys = Int32Array::from(vec![(seed.next() % batch as u64) as i32]);
                Arc::new(DictionaryArray::<Int32Type>::try_new(keys, values.clone()).unwrap())
                    as ArrayRef
            })
            .collect();
        let record = RecordBatch::try_new(schema.clone(), arrays).unwrap();
        writer.write(&record).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out
}

fn opened(bytes: &[u8]) -> (std::fs::File, tempfile::TempDir, Accumulated, u64) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("family.arrow");
    std::fs::write(&path, bytes).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    let (accumulated, work) = Accumulated::open_counted(&file, &Budget::new(&path, u64::MAX))
        .ok()
        .unwrap()
        .unwrap();
    (file, dir, accumulated, work)
}

fn family_work(columns: usize, batches: usize) -> u64 {
    opened(&arrow_ipc_reader_family(columns, batches)).3
}

#[test]
fn join_work_grows_linearly_with_the_message_count() {
    for columns in [1, 3] {
        let at_n = family_work(columns, 20);
        let at_8n = family_work(columns, 160);
        assert!(at_8n <= 9 * at_n, "{columns}: {at_n} then {at_8n}");
    }
}

#[test]
fn join_work_grows_linearly_with_the_column_count() {
    let at_n = family_work(20, 1);
    let at_8n = family_work(160, 1);
    assert!(at_8n <= 9 * at_n, "{at_n} then {at_8n}");
}

fn words_of(batch: &RecordBatch) -> Vec<Vec<String>> {
    batch
        .columns()
        .iter()
        .flat_map(|column| {
            let outer = column.as_dictionary::<Int32Type>();
            let lists = outer.values().as_list::<i32>();
            outer.keys().values().iter().map(move |key| {
                let items = lists.value(*key as usize);
                let items = items.as_dictionary::<Int32Type>();
                let words = items.values().as_string::<i32>();
                (0..items.len())
                    .map(|i| words.value(items.keys().value(i) as usize).to_string())
                    .collect()
            })
        })
        .collect()
}

#[test]
fn family_values_match_the_library_reader() {
    let bytes = arrow_ipc_reader_family(2, 12);
    let expected: Vec<_> = FileReader::try_new(std::io::Cursor::new(&bytes), None)
        .unwrap()
        .map(|batch| words_of(&batch.unwrap()))
        .collect();
    let (file, _dir, accumulated, _) = opened(&bytes);
    let actual: Vec<_> = (0..expected.len())
        .map(|index| words_of(&accumulated.next(&file, index).unwrap().unwrap()))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn family_batches_match_the_library_reader() {
    let bytes = wrapped_family(Wrap::Struct, 2, 12);
    let expected: Vec<_> = FileReader::try_new(std::io::Cursor::new(&bytes), None)
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let (file, _dir, accumulated, _) = opened(&bytes);
    let actual: Vec<_> = (0..expected.len())
        .map(|index| accumulated.next(&file, index).unwrap().unwrap())
        .collect();
    assert_eq!(actual, expected);
}

fn dictionary_messages(bytes: &[u8]) -> (SchemaRef, MetadataVersion, Vec<(Vec<u8>, Buffer)>) {
    let reader = FileReader::try_new(std::io::Cursor::new(bytes), None).unwrap();
    let tail = bytes.len() - 10;
    let length = i32::from_le_bytes(bytes[tail..tail + 4].try_into().unwrap()) as usize;
    let footer = root_as_footer(&bytes[tail - length..tail]).unwrap();
    let messages = footer
        .dictionaries()
        .unwrap()
        .iter()
        .map(|block| {
            let start = block.offset() as usize;
            let body = start + block.metaDataLength() as usize;
            let end = body + block.bodyLength() as usize;
            (
                bytes[start + 8..body].to_vec(),
                Buffer::from(&bytes[body..end]),
            )
        })
        .collect();
    (reader.schema(), footer.version(), messages)
}

fn add(accumulator: &mut Accumulator, message: &(Vec<u8>, Buffer)) -> Result<(), OpenError> {
    accumulator.add(&message.1, &message.0)
}

#[test]
fn a_dictionary_in_use_is_not_replaced() {
    let (schema, version, messages) = dictionary_messages(&arrow_ipc_reader_family(1, 1));
    let budget = Budget::new(std::path::Path::new("family.arrow"), u64::MAX);
    let mut accumulator = Accumulator::new(schema, version, budget);
    let (inner, outer) = (&messages[0], &messages[1]);
    assert!(add(&mut accumulator, inner).is_ok());
    assert!(add(&mut accumulator, inner).is_ok());
    assert!(add(&mut accumulator, outer).is_ok());
    assert!(matches!(
        add(&mut accumulator, inner),
        Err(OpenError::Library(_))
    ));
    assert!(add(&mut accumulator, outer).is_ok());
}

#[test]
fn a_small_budget_refuses_the_seeded_family() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("family.arrow");
    std::fs::write(&path, arrow_ipc_reader_family(2, 40)).unwrap();
    let file = std::fs::File::open(&path).unwrap();
    let refused = Accumulated::open_counted(&file, &Budget::new(&path, 4 * 1024));
    assert!(matches!(refused, Err(OpenError::Refused(_))));
}

fn null_item_file() -> Vec<u8> {
    let words: ArrayRef = Arc::new(StringArray::from_iter_values(["w"]));
    let keys = Int32Array::from(vec![None::<i32>]);
    let items: ArrayRef = Arc::new(DictionaryArray::<Int32Type>::try_new(keys, words).unwrap());
    let item = Arc::new(Field::new("item", items.data_type().clone(), true));
    let list: ArrayRef = Arc::new(ListArray::new(
        item,
        OffsetBuffer::from_lengths([1]),
        items,
        None,
    ));
    let column: ArrayRef =
        Arc::new(DictionaryArray::<Int32Type>::try_new(Int32Array::from(vec![0]), list).unwrap());
    let record = RecordBatch::try_from_iter(vec![("c0", column)]).unwrap();
    let mut out = Vec::new();
    let mut writer = FileWriter::try_new(&mut out, &record.schema()).unwrap();
    writer.write(&record).unwrap();
    writer.finish().unwrap();
    drop(writer);
    out
}

#[allow(deprecated)]
fn numbered(id: i64, values: DataType) -> Field {
    let kind = DataType::Dictionary(Box::new(DataType::Int32), Box::new(values));
    Field::new_dict("item", kind, true, id, false)
}

fn listed(item: Field) -> DataType {
    DataType::List(Arc::new(item))
}

#[test]
fn a_seeded_variant_schema_finishes() {
    let (written, version, messages) = dictionary_messages(&null_item_file());
    let outer_message = messages.last().unwrap();
    #[allow(deprecated)]
    let outer = written.field(0).dict_id().unwrap();
    let other = outer + 1;
    let inner = listed(numbered(outer, DataType::Utf8));
    let schema = Arc::new(Schema::new(vec![numbered(
        outer,
        listed(numbered(other, inner)),
    )]));
    let budget = Budget::new(std::path::Path::new("family.arrow"), u64::MAX);
    let mut accumulator = Accumulator::new(schema, version, budget);
    assert!(add(&mut accumulator, outer_message).is_ok());
    assert!(accumulator.finish().is_ok());
}
