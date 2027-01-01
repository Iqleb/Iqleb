use crate::common::options::options_for;
use crate::common::parquet_footer::{csv_of, parquet_bytes, refooted, refusal_of, Thrift};
use arrow::array::{
    Array, ArrayRef, FixedSizeBinaryArray, FixedSizeBinaryBuilder, Int32Array,
    IntervalDayTimeArray, LargeListBuilder, ListArray, ListBuilder, MapBuilder, RecordBatch,
    StringArray, StringBuilder, StructArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, IntervalDayTime, Schema};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat};
use parquet::arrow::ArrowWriter;
use parquet::basic::Compression;
use parquet::data_type::{ByteArray, ByteArrayType, Int32Type};
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::sync::Arc;

const MODERN_LIST_OF_MAP: &str = "message t { required group l (LIST) { repeated group list { required group element (MAP) { repeated group key_value { required binary key (UTF8); optional int32 value; } } } } }";
const LEGACY_LIST_OF_MAP: &str = "message t { required group l (LIST) { repeated group array (MAP) { repeated group map (MAP_KEY_VALUE) { required binary key (UTF8); optional int32 value; } } } }";
const OPTIONAL_MODERN_LIST_OF_MAP: &str = "message t { optional group l (LIST) { repeated group list { required group element (MAP) { repeated group key_value { required binary key (UTF8); optional int32 value; } } } } }";
const OPTIONAL_LEGACY_LIST_OF_MAP: &str = "message t { optional group l (LIST) { repeated group array (MAP) { repeated group map (MAP_KEY_VALUE) { required binary key (UTF8); optional int32 value; } } } }";
const MAP_ANNOTATED_KEY_VALUE: &str = "message t { required group m (MAP) { repeated group key_value (MAP) { required int32 key; optional int32 value; } } }";
const PLAIN_KEY_VALUE: &str = "message t { required group m (MAP) { repeated group key_value { required int32 key; optional int32 value; } } }";
const MAP_ANNOTATED_LIST_WRAPPER: &str = "message t { required group l (LIST) { repeated group list (MAP) { required int32 element; } } }";
const PLAIN_LIST_WRAPPER: &str =
    "message t { required group l (LIST) { repeated group list { required int32 element; } } }";
const BARE_REPEATED_MAP: &str = "message t { required int32 id; repeated group m (MAP) { repeated group map (MAP_KEY_VALUE) { required binary key (UTF8); optional int32 value; } } }";

fn properties() -> Arc<WriterProperties> {
    Arc::new(
        WriterProperties::builder()
            .set_compression(Compression::UNCOMPRESSED)
            .set_dictionary_enabled(false)
            .build(),
    )
}

fn list_of_map(schema: &str) -> Vec<u8> {
    list_of_map_levels(schema, [2, 2, 2, 0, 1], [3, 3, 3, 0, 1], [0, 2, 1, 0, 0])
}

fn list_of_map_levels<const N: usize>(
    schema: &str,
    key_defs: [i16; N],
    value_defs: [i16; N],
    reps: [i16; N],
) -> Vec<u8> {
    let schema = Arc::new(parse_message_type(schema).unwrap());
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, properties()).unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut key = group.next_column().unwrap().unwrap();
    let keys = ["a", "b", "c"].map(|k| ByteArray::from(k.as_bytes()));
    key.typed::<ByteArrayType>()
        .write_batch(&keys, Some(&key_defs), Some(&reps))
        .unwrap();
    key.close().unwrap();
    let mut value = group.next_column().unwrap().unwrap();
    value
        .typed::<Int32Type>()
        .write_batch(&[1, 2, 3], Some(&value_defs), Some(&reps))
        .unwrap();
    value.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn int_columns(schema: &str, columns: &[(&[i32], &[i16], &[i16])]) -> Vec<u8> {
    let schema = Arc::new(parse_message_type(schema).unwrap());
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, properties()).unwrap();
    let mut group = writer.next_row_group().unwrap();
    for (values, defs, reps) in columns {
        let mut column = group.next_column().unwrap().unwrap();
        column
            .typed::<Int32Type>()
            .write_batch(values, Some(defs), Some(reps))
            .unwrap();
        column.close().unwrap();
    }
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn bare_repeated_map() -> Vec<u8> {
    let schema = Arc::new(parse_message_type(BARE_REPEATED_MAP).unwrap());
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, properties()).unwrap();
    let mut group = writer.next_row_group().unwrap();
    let mut id = group.next_column().unwrap().unwrap();
    id.typed::<Int32Type>()
        .write_batch(&[1], None, None)
        .unwrap();
    id.close().unwrap();
    let mut key = group.next_column().unwrap().unwrap();
    key.typed::<ByteArrayType>()
        .write_batch(&[], Some(&[0]), Some(&[0]))
        .unwrap();
    key.close().unwrap();
    let mut value = group.next_column().unwrap().unwrap();
    value
        .typed::<Int32Type>()
        .write_batch(&[], Some(&[0]), Some(&[0]))
        .unwrap();
    value.close().unwrap();
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn written(batch: &RecordBatch) -> Vec<u8> {
    parquet_bytes(batch, Some((*properties()).clone()))
}

fn notes_of(bytes: &[u8]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let input = crate::common::write_file(dir.path(), "in.parquet", bytes);
    let options = options_for(OutputFormat::Csv);
    convert(&input, &dir.path().join("out.csv"), &options, |_| {})
        .unwrap()
        .notes
}

fn mark_unknown_interval(footer: &mut Thrift, index: usize) {
    let element = footer.field(2).item(index);
    element.set(6, Thrift::I32(21));
    let unknown = vec![(11, Thrift::Struct(vec![]))];
    element.set(10, Thrift::Struct(unknown));
}

fn assert_noted_unknown(notes: &[String], column: &str) {
    let note = format!("{column} UNKNOWN -> nulls");
    assert!(notes.iter().any(|n| n.contains(&note)), "{notes:?}");
}

fn empty_frame() -> Vec<u8> {
    let columns = ["a", "b", "c"].map(|name| {
        let empty = Int32Array::from(Vec::<Option<i32>>::new());
        (name, Arc::new(empty) as _)
    });
    let bytes = written(&RecordBatch::try_from_iter(columns).unwrap());
    refooted(&bytes, |footer| {
        for index in 1..=3 {
            footer.field(2).item(index).set(6, Thrift::I32(24));
        }
    })
}

fn spark_interval() -> Vec<u8> {
    let column = FixedSizeBinaryArray::try_from_iter(std::iter::once([1u8; 12])).unwrap();
    let schema = Schema::new(vec![Field::new(
        "duration",
        DataType::FixedSizeBinary(12),
        true,
    )]);
    let bytes = written(&RecordBatch::try_new(Arc::new(schema), vec![Arc::new(column)]).unwrap());
    refooted(&bytes, |footer| {
        mark_unknown_interval(footer, 1);
    })
}

#[test]
fn a_two_level_list_of_maps_converts_like_the_three_level_layout() {
    let expected = csv_of(&list_of_map(MODERN_LIST_OF_MAP)).unwrap();
    assert!(expected.contains("\"a\""), "{expected}");
    assert_eq!(csv_of(&list_of_map(LEGACY_LIST_OF_MAP)).unwrap(), expected);
}

#[test]
fn a_repeated_map_outside_a_list_is_refused_naming_the_column() {
    let message = refusal_of(&bare_repeated_map());
    assert!(!message.contains("Arrow:"), "{message}");
    assert!(
        message.contains("'m'") || message.contains("\"m\""),
        "{message}"
    );
}

#[test]
fn a_pandas_frame_with_no_rows_keeps_its_column_names() {
    let dir = tempfile::tempdir().unwrap();
    let input = crate::common::write_file(dir.path(), "in.parquet", empty_frame());
    let output = dir.path().join("out.csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss: true,
        ..Default::default()
    };
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "a,b,c\n");
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn an_interval_annotated_unknown_reads_as_nulls_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = crate::common::write_file(dir.path(), "in.parquet", spark_interval());
    let output = dir.path().join("out.csv");
    let options = options_for(OutputFormat::Csv);
    let report = convert(&input, &output, &options, |_| {}).unwrap();
    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "duration\n\"\"\n"
    );
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert_noted_unknown(&report.notes, "duration");
    assert_eq!(
        report.note_details[0].kind,
        iqleb_core::NoteKind::ValueDetailLost
    );
    let strict = ConvertOptions {
        fail_on_loss: true,
        ..options
    };
    let refused = convert(&input, &dir.path().join("strict.csv"), &strict, |_| {}).unwrap_err();
    assert!(
        matches!(refused, IqlebError::FidelityLoss { .. }),
        "{refused}"
    );
}

#[test]
fn an_optional_outer_list_of_maps_converts_like_the_three_level_layout() {
    let levels = |schema| {
        list_of_map_levels(
            schema,
            [3, 3, 3, 0, 1, 2],
            [4, 4, 4, 0, 1, 2],
            [0, 2, 1, 0, 0, 0],
        )
    };
    let expected = csv_of(&levels(OPTIONAL_MODERN_LIST_OF_MAP)).unwrap();
    assert!(expected.contains("\"a\""), "{expected}");
    assert_eq!(
        csv_of(&levels(OPTIONAL_LEGACY_LIST_OF_MAP)).unwrap(),
        expected
    );
}

#[test]
fn a_map_annotated_key_value_group_converts_as_before() {
    let map = |schema| {
        int_columns(
            schema,
            &[
                (&[1, 2], &[1, 1, 0], &[0, 1, 0]),
                (&[10, 20], &[2, 2, 0], &[0, 1, 0]),
            ],
        )
    };
    let expected = csv_of(&map(PLAIN_KEY_VALUE)).unwrap();
    assert_eq!(csv_of(&map(MAP_ANNOTATED_KEY_VALUE)).unwrap(), expected);
}

#[test]
fn a_map_annotated_list_wrapper_without_a_repeated_child_converts_as_before() {
    let list = |schema| int_columns(schema, &[(&[1, 2], &[1, 1, 0], &[0, 1, 0])]);
    let expected = csv_of(&list(PLAIN_LIST_WRAPPER)).unwrap();
    assert_eq!(csv_of(&list(MAP_ANNOTATED_LIST_WRAPPER)).unwrap(), expected);
}

#[test]
fn a_footer_length_beyond_the_file_is_refused_without_allocating_it() {
    let mut bytes = b"PAR1".to_vec();
    bytes.extend_from_slice(&0xFFFF_FF7Eu32.to_le_bytes());
    bytes.extend_from_slice(b"PAR1");
    let message = refusal_of(&bytes);
    assert!(
        message.contains("shorter than its footer says"),
        "{message}"
    );
}

#[test]
fn a_footer_with_twenty_annotated_columns_is_repaired() {
    let names: Vec<String> = (0..20).map(|n| format!("c{n}")).collect();
    let columns = names.iter().map(|name| {
        let empty = Int32Array::from(Vec::<Option<i32>>::new());
        (name.as_str(), Arc::new(empty) as _)
    });
    let bytes = written(&RecordBatch::try_from_iter(columns).unwrap());
    let bytes = refooted(&bytes, |footer| {
        for index in 1..=20 {
            footer.field(2).item(index).set(6, Thrift::I32(24));
        }
    });
    assert_eq!(csv_of(&bytes).unwrap(), format!("{}\n", names.join(",")));
}

#[test]
fn an_unknown_interval_nested_in_a_list_is_noted_under_the_top_level_column() {
    let values = FixedSizeBinaryArray::try_from_iter(std::iter::once([1u8; 12])).unwrap();
    let item = Arc::new(Field::new("item", DataType::FixedSizeBinary(12), true));
    let list = ListArray::new(
        item.clone(),
        OffsetBuffer::from_lengths([1]),
        Arc::new(values),
        None,
    );
    let schema = Schema::new(vec![Field::new("my_list", DataType::List(item), true)]);
    let bytes = written(&RecordBatch::try_new(Arc::new(schema), vec![Arc::new(list)]).unwrap());
    let bytes = refooted(&bytes, |footer| {
        mark_unknown_interval(footer, 3);
    });
    assert_noted_unknown(&notes_of(&bytes), "my_list");
}

#[test]
fn a_plain_interval_beside_a_repaired_column_is_not_noted_as_unknown() {
    let empty = Int32Array::from(Vec::<Option<i32>>::new());
    let duration = FixedSizeBinaryBuilder::new(12).finish();
    let schema = Schema::new(vec![
        Field::new("a", DataType::Int32, true),
        Field::new("duration", DataType::FixedSizeBinary(12), true),
    ]);
    let batch =
        RecordBatch::try_new(Arc::new(schema), vec![Arc::new(empty), Arc::new(duration)]).unwrap();
    let bytes = refooted(&written(&batch), |footer| {
        footer.field(2).item(1).set(6, Thrift::I32(24));
        footer.field(2).item(2).set(6, Thrift::I32(21));
    });
    let notes = notes_of(&bytes);
    assert!(notes.iter().all(|n| !n.contains("UNKNOWN")), "{notes:?}");
}

#[test]
fn an_unknown_interval_after_other_columns_is_noted_under_its_own_name() {
    let id = Int32Array::from(vec![1]);
    let duration = FixedSizeBinaryArray::try_from_iter(std::iter::once([1u8; 12])).unwrap();
    let schema = Schema::new(vec![
        Field::new("id", DataType::Int32, true),
        Field::new("duration", DataType::FixedSizeBinary(12), true),
    ]);
    let batch =
        RecordBatch::try_new(Arc::new(schema), vec![Arc::new(id), Arc::new(duration)]).unwrap();
    let bytes = refooted(&written(&batch), |footer| {
        mark_unknown_interval(footer, 2);
    });
    assert_noted_unknown(&notes_of(&bytes), "duration");
}

fn later_thrift_fields() -> Vec<(i16, Thrift)> {
    vec![
        (11, Thrift::Bool(true)),
        (12, Thrift::Bool(false)),
        (13, Thrift::Byte(0x80)),
        (14, Thrift::I16(-300)),
        (15, Thrift::I32(100_000)),
        (16, Thrift::I64(1 << 40)),
        (17, Thrift::Double(vec![0xFF; 8])),
        (18, Thrift::Binary(vec![0x0C; 3])),
        (
            19,
            Thrift::Struct(vec![
                (1, Thrift::Byte(32)),
                (2, Thrift::Bool(true)),
                (40, Thrift::Binary(vec![0x0C; 3])),
            ]),
        ),
    ]
}

fn structs_nested(levels: usize) -> Thrift {
    (1..levels).fold(Thrift::Struct(vec![]), |inner, _| {
        Thrift::Struct(vec![(1, inner)])
    })
}

fn spark_interval_carrying(fields: Vec<(i16, Thrift)>) -> Vec<u8> {
    refooted(&spark_interval(), |footer| {
        let element = footer.field(2).item(1);
        for (id, value) in fields {
            element.set(id, value);
        }
    })
}

#[test]
fn a_repaired_column_keeps_fields_of_every_thrift_type_the_reader_does_not_know() {
    let bytes = spark_interval_carrying(later_thrift_fields());
    assert_eq!(csv_of(&bytes).unwrap(), "duration\n\"\"\n");
}

#[test]
fn a_repaired_column_may_carry_a_field_fifteen_ids_after_its_last_one() {
    let bytes = spark_interval_carrying(vec![(25, Thrift::I32(1))]);
    assert_eq!(csv_of(&bytes).unwrap(), "duration\n\"\"\n");
}

#[test]
fn a_repaired_column_is_refused_when_its_next_field_is_sixteen_ids_away() {
    refusal_of(&spark_interval_carrying(vec![(26, Thrift::I32(1))]));
    refusal_of(&spark_interval_carrying(vec![(
        26,
        Thrift::Binary(vec![0]),
    )]));
}

#[test]
fn a_repaired_column_may_carry_eight_nested_structs_but_not_nine() {
    let allowed = spark_interval_carrying(vec![(11, structs_nested(8))]);
    assert_eq!(csv_of(&allowed).unwrap(), "duration\n\"\"\n");
    refusal_of(&spark_interval_carrying(vec![(11, structs_nested(9))]));
}

#[test]
fn a_schema_root_with_a_long_form_field_header_still_repairs_its_columns() {
    let bytes = refooted(&spark_interval(), |footer| {
        let Thrift::Struct(fields) = footer.field(2).item(0) else {
            panic!("not a struct");
        };
        fields.insert(0, (40, Thrift::I32(1)));
    });
    assert_eq!(csv_of(&bytes).unwrap(), "duration\n\"\"\n");
}

#[test]
fn a_column_marked_as_always_null_reads_as_nulls_even_where_values_are_stored() {
    let column = Arc::new(Int32Array::from(vec![5])) as _;
    let batch = RecordBatch::try_from_iter_with_nullable([("a", column, true)]).unwrap();
    let bytes = refooted(&written(&batch), |footer| {
        footer.field(2).item(1).set(6, Thrift::I32(24));
    });
    assert_eq!(csv_of(&bytes).unwrap(), "a\n\"\"\n");
}

#[test]
fn an_unknown_interval_after_a_struct_column_is_noted_under_its_own_name() {
    let x = Arc::new(Field::new("x", DataType::Int32, true));
    let nested = StructArray::from(vec![(x, Arc::new(Int32Array::from(vec![1])) as _)]);
    let duration = FixedSizeBinaryArray::try_from_iter(std::iter::once([1u8; 12])).unwrap();
    let batch = RecordBatch::try_from_iter_with_nullable([
        ("s", Arc::new(nested) as _, true),
        ("duration", Arc::new(duration) as _, true),
    ])
    .unwrap();
    let bytes = refooted(&written(&batch), |footer| {
        mark_unknown_interval(footer, 3);
    });
    assert_noted_unknown(&notes_of(&bytes), "duration");
}

#[test]
fn a_schema_list_that_does_not_declare_structs_is_not_repaired() {
    let bytes = refooted(&spark_interval(), |footer| {
        let Thrift::List(code, _) = footer.field(2) else {
            panic!("not a list");
        };
        *code = 11;
    });
    refusal_of(&bytes);
}

fn hinted_interval_beside_dictionaries(rows: &RecordBatch, hinted: Vec<Field>) -> Vec<u8> {
    let encoded = parquet::arrow::encode_arrow_schema(&Schema::new(hinted));
    let properties = WriterProperties::builder()
        .set_key_value_metadata(Some(vec![parquet::file::metadata::KeyValue::new(
            parquet::arrow::ARROW_SCHEMA_META_KEY.to_string(),
            encoded,
        )]))
        .build();
    let options = parquet::arrow::arrow_writer::ArrowWriterOptions::new()
        .with_properties(properties)
        .with_skip_arrow_metadata(true);
    let mut bytes = Vec::new();
    let mut writer = ArrowWriter::try_new_with_options(&mut bytes, rows.schema(), options).unwrap();
    writer.write(rows).unwrap();
    writer.close().unwrap();
    bytes
}

#[test]
fn dictionaries_are_read_as_values_beside_an_interval_recorded_as_another_type() {
    let text = || Arc::new(StringArray::from(vec!["a", "b"]));
    let dictionary = || DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8));
    let item = |data_type| Arc::new(Field::new("item", data_type, true));
    let mut list = ListBuilder::new(StringBuilder::new());
    let mut large = LargeListBuilder::new(StringBuilder::new());
    let mut map = MapBuilder::new(None, StringBuilder::new(), StringBuilder::new());
    for word in ["a", "b"] {
        list.values().append_value(word);
        list.append(true);
        large.values().append_value(word);
        large.append(true);
        map.keys().append_value("k");
        map.values().append_value(word);
        map.append(true).unwrap();
    }
    let record = StructArray::from(vec![(
        Arc::new(Field::new("x", DataType::Utf8, true)),
        text() as ArrayRef,
    )]);
    let span = IntervalDayTimeArray::from(vec![IntervalDayTime::new(1, 0); 2]);
    let map = map.finish();
    let DataType::Map(entries, sorted) = map.data_type().clone() else {
        panic!("not a map");
    };
    let hinted_entries = DataType::Struct(
        vec![
            Field::new("keys", DataType::Utf8, false),
            Field::new("values", dictionary(), true),
        ]
        .into(),
    );
    let columns: Vec<(&str, ArrayRef, DataType)> = vec![
        (
            "record",
            Arc::new(record),
            DataType::Struct(vec![Field::new("x", dictionary(), true)].into()),
        ),
        (
            "list",
            Arc::new(list.finish()),
            DataType::List(item(dictionary())),
        ),
        (
            "large",
            Arc::new(large.finish()),
            DataType::LargeList(item(dictionary())),
        ),
        (
            "map",
            Arc::new(map),
            DataType::Map(
                Arc::new(entries.as_ref().clone().with_data_type(hinted_entries)),
                sorted,
            ),
        ),
    ];
    for (name, column, hinted) in columns {
        let rows = RecordBatch::try_from_iter_with_nullable([
            (name, column, true),
            ("span", Arc::new(span.clone()) as ArrayRef, true),
        ])
        .unwrap();
        let bytes = hinted_interval_beside_dictionaries(
            &rows,
            vec![
                Field::new(name, hinted, true),
                Field::new("span", DataType::FixedSizeBinary(12), true),
            ],
        );
        let csv = csv_of(&bytes).unwrap();
        assert!(csv.contains('b') && csv.contains("P1D"), "{name}: {csv}");
    }
}
