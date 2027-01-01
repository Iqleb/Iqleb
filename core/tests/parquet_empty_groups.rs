use crate::common;
use crate::common::options::options_for;
use crate::common::parquet_footer::{refooted, Thrift};

use iqleb_core::{ConvertOptions, IqlebError, OutputFormat};
use parquet::basic::{LogicalType, Repetition};
use parquet::data_type::{FixedLenByteArray, FixedLenByteArrayType, Int32Type};
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::types::{Type, TypePtr};
use std::path::Path;
use std::sync::Arc;

const ISSUE_FILE: [u8; 119] = [
    80, 65, 82, 49, 21, 0, 21, 28, 21, 28, 44, 21, 4, 21, 0, 21, 6, 21, 6, 0, 0, 2, 0, 0, 0, 4, 1,
    1, 0, 0, 0, 2, 0, 0, 0, 21, 2, 25, 60, 53, 0, 24, 6, 115, 99, 104, 101, 109, 97, 21, 4, 0, 21,
    2, 37, 2, 24, 2, 105, 100, 0, 53, 2, 24, 1, 101, 0, 22, 4, 25, 28, 25, 28, 38, 8, 28, 21, 2,
    25, 37, 0, 6, 25, 24, 2, 105, 100, 21, 0, 22, 4, 22, 62, 22, 62, 38, 8, 0, 0, 22, 62, 22, 4, 0,
    40, 4, 109, 107, 112, 113, 0, 76, 0, 0, 0, 80, 65, 82, 49,
];

fn int32(name: &str) -> TypePtr {
    Arc::new(
        Type::primitive_type_builder(name, parquet::basic::Type::INT32)
            .with_repetition(Repetition::OPTIONAL)
            .build()
            .unwrap(),
    )
}

fn group(name: &str, fields: Vec<TypePtr>) -> TypePtr {
    Arc::new(
        Type::group_type_builder(name)
            .with_repetition(Repetition::OPTIONAL)
            .with_fields(fields)
            .build()
            .unwrap(),
    )
}

type Leaf<'a> = (&'a [i32], &'a [i16], Option<&'a [i16]>);

fn write(fields: Vec<TypePtr>, columns: &[Leaf]) -> Vec<u8> {
    let schema = Arc::new(
        Type::group_type_builder("schema")
            .with_fields(fields)
            .build()
            .unwrap(),
    );
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(
        &mut bytes,
        schema,
        Arc::new(WriterProperties::builder().build()),
    )
    .unwrap();
    let mut row_group = writer.next_row_group().unwrap();
    for (values, levels, repetition) in columns {
        let mut column = row_group.next_column().unwrap().unwrap();
        column
            .typed::<Int32Type>()
            .write_batch(values, Some(levels), *repetition)
            .unwrap();
        column.close().unwrap();
    }
    row_group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn convert(path: &Path, to: OutputFormat) -> Result<iqleb_core::ConvertReport, IqlebError> {
    let options = options_for(to);
    let output = path.with_extension(format!("out.{}", to.extension()));
    iqleb_core::convert(path, &output, &options, |_| {})
}

fn text_of(path: &Path, to: OutputFormat) -> String {
    convert(path, to).expect("the file converts");
    std::fs::read_to_string(path.with_extension(format!("out.{}", to.extension()))).unwrap()
}

#[test]
fn an_empty_group_column_is_kept_as_a_column_of_nulls() {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(dir.path(), "empty_group.parquet", ISSUE_FILE);
    assert_eq!(text_of(&path, OutputFormat::Csv), "id,e\n1,\n2,\n");
    let lines = text_of(&path, OutputFormat::Jsonl);
    assert_eq!(lines.lines().count(), 2, "{lines}");
    assert!(lines.contains("\"id\":1"), "{lines}");
    let names: Vec<String> = common::inspect(&path)
        .columns
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(names, ["id", "e"]);
    for to in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Xlsx,
    ] {
        convert(&path, to).expect("the file converts");
    }
}

#[test]
fn an_empty_group_inside_a_struct_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let fields = vec![
        int32("id"),
        group("s", vec![int32("a"), group("e", vec![])]),
    ];
    let bytes = write(fields, &[(&[1, 2], &[1, 1], None), (&[5], &[2, 0], None)]);
    let path = common::write_file(dir.path(), "inside.parquet", bytes);
    let lines = text_of(&path, OutputFormat::Jsonl);
    assert!(lines.contains("\"a\":5"), "{lines}");
    assert_eq!(
        text_of(&path, OutputFormat::Csv),
        "id,s\n1,\"{\"\"a\"\":5,\"\"e\"\":null}\"\n2,\n"
    );
}

#[test]
fn a_nested_empty_group_column_is_kept_with_its_shape() {
    let dir = tempfile::tempdir().unwrap();
    let fields = vec![
        int32("id"),
        group("nested", vec![group("inner", vec![])]),
        int32("last"),
    ];
    let bytes = write(fields, &[(&[1], &[1], None), (&[7], &[1], None)]);
    let path = common::write_file(dir.path(), "nested.parquet", bytes);
    let names: Vec<String> = common::inspect(&path)
        .columns
        .iter()
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(names, ["id", "nested", "last"]);
    assert_eq!(text_of(&path, OutputFormat::Csv), "id,nested,last\n1,,7\n");
}

#[test]
fn a_file_whose_only_column_is_an_empty_group_converts() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write(vec![group("e", vec![])], &[]);
    let path = common::write_file(dir.path(), "only.parquet", bytes);
    assert_eq!(text_of(&path, OutputFormat::Csv), "e\n");
}

#[test]
fn an_empty_group_that_cannot_be_kept_is_named_in_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write(vec![int32("id"), list_only()], &[(&[1], &[1], None)]);
    let path = common::write_file(dir.path(), "dropped.parquet", bytes);
    let report = convert(&path, OutputFormat::Csv).unwrap();
    assert_eq!(
        report.notes,
        ["Lost detail in columns: tags empty group left out (no values stored)"]
    );
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss: true,
        ..Default::default()
    };
    let output = path.with_extension("strict.csv");
    let error = iqleb_core::convert(&path, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss");

    let bytes = write(vec![list_only()], &[]);
    let path = common::write_file(dir.path(), "only_dropped.parquet", bytes);
    let error = convert(&path, OutputFormat::Csv).unwrap_err();
    assert!(!error.to_string().contains("contains no data"), "{error}");
    assert!(error.to_string().contains("empty group"), "{error}");
    assert!(
        error
            .fields()
            .contains(&("detailTag", "read-refused".to_string())),
        "{error}"
    );
}

fn list_only() -> TypePtr {
    let entries = repeated("list", vec![group("element", vec![])]);
    collection("tags", LogicalType::List, entries)
}

fn repeated(name: &str, fields: Vec<TypePtr>) -> TypePtr {
    Arc::new(
        Type::group_type_builder(name)
            .with_repetition(Repetition::REPEATED)
            .with_fields(fields)
            .build()
            .unwrap(),
    )
}

#[test]
fn an_empty_group_inside_a_kept_list_is_named_in_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let element = group("element", vec![int32("a"), group("e", vec![])]);
    let list = collection("l", LogicalType::List, repeated("list", vec![element]));
    let bytes = write(
        vec![int32("id"), list],
        &[(&[1, 2], &[1, 1], None), (&[5], &[4, 0], Some(&[0, 0]))],
    );
    let path = common::write_file(dir.path(), "kept_list.parquet", bytes);
    let report = convert(&path, OutputFormat::Csv).unwrap();
    assert_eq!(
        report.notes,
        ["Lost detail in columns: l empty group left out (no values stored)"]
    );
}

#[test]
fn a_repeated_empty_group_is_named_in_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write(
        vec![int32("id"), repeated("e", vec![])],
        &[(&[1], &[1], None)],
    );
    let path = common::write_file(dir.path(), "repeated.parquet", bytes);
    let report = convert(&path, OutputFormat::Csv).unwrap();
    assert_eq!(
        report.notes,
        ["Lost detail in columns: e empty group left out (no values stored)"]
    );
}

#[test]
fn a_list_without_an_empty_group_adds_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let entries = repeated("list", vec![int32("element")]);
    let list = collection("l", LogicalType::List, entries);
    let bytes = write(
        vec![int32("id"), list],
        &[(&[1, 2], &[1, 1], None), (&[5], &[3, 0], Some(&[0, 0]))],
    );
    let path = common::write_file(dir.path(), "plain_list.parquet", bytes);
    assert!(convert(&path, OutputFormat::Csv).unwrap().notes.is_empty());
}

#[test]
fn two_empty_groups_with_the_same_name_still_convert_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = write(
        vec![int32("id"), group("e", vec![]), group("e", vec![])],
        &[(&[1], &[1], None)],
    );
    let path = common::write_file(dir.path(), "twice.parquet", bytes);
    let report = convert(&path, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(path.with_extension("out.csv")).unwrap(),
        "id\n1\n"
    );
    assert_eq!(report.notes.len(), 1, "{:?}", report.notes);
    assert!(
        report.notes[0].contains("empty group left out"),
        "{:?}",
        report.notes
    );
}

#[test]
fn an_annotated_empty_group_is_left_out_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let logical = Arc::new(
        Type::group_type_builder("j")
            .with_repetition(Repetition::OPTIONAL)
            .with_logical_type(Some(LogicalType::Json))
            .build()
            .unwrap(),
    );
    let converted = Arc::new(
        Type::group_type_builder("k")
            .with_repetition(Repetition::OPTIONAL)
            .with_converted_type(parquet::basic::ConvertedType::JSON)
            .build()
            .unwrap(),
    );
    let bytes = write(vec![int32("id"), logical, converted], &[(&[1], &[1], None)]);
    let path = common::write_file(dir.path(), "annotated.parquet", bytes);
    let report = convert(&path, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(path.with_extension("out.csv")).unwrap(),
        "id\n1\n"
    );
    assert_eq!(
        report.notes,
        ["Lost detail in columns: j empty group left out (no values stored); k empty group left out (no values stored)"]
    );
}

#[test]
fn an_empty_group_with_a_logical_type_and_no_converted_type_is_left_out_with_a_note() {
    let uuid = Arc::new(
        Type::group_type_builder("u")
            .with_repetition(Repetition::OPTIONAL)
            .with_logical_type(Some(LogicalType::Uuid))
            .build()
            .unwrap(),
    );
    assert_eq!(
        uuid.get_basic_info().converted_type(),
        parquet::basic::ConvertedType::NONE
    );
    assert_left_out_with_note(
        uuid,
        &[(&[1], &[1], None)],
        "id\n1\n",
        "Lost detail in columns: u empty group left out (no values stored)",
    );
}

#[test]
fn footer_statistics_stay_with_their_columns_beside_a_root_empty_group() {
    let dir = tempfile::tempdir().unwrap();
    let rows = 10_000;
    let nested: Vec<i32> = (1..=rows).collect();
    let plain: Vec<i32> = (100_000..100_000 + rows).collect();
    let nested_levels = vec![2i16; rows as usize];
    let plain_levels = vec![1i16; rows as usize];
    let fields = vec![group("e", vec![]), group("s", vec![int32("x")]), int32("c")];
    let bytes = write(
        fields,
        &[
            (&nested, &nested_levels, None),
            (&plain, &plain_levels, None),
        ],
    );
    let path = common::write_file(dir.path(), "stats.parquet", bytes);
    let info = common::inspect(&path);
    let column = info.columns.iter().find(|c| c.name == "c").unwrap();
    assert_eq!(column.stats.min.as_deref(), Some("100000"));
    assert_eq!(column.stats.max.as_deref(), Some("109999"));
}

#[test]
fn an_unknown_interval_repaired_beside_an_empty_group_keeps_both_columns() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Arc::new(
        parquet::schema::parser::parse_message_type(
            "message m { optional fixed_len_byte_array(12) duration (INTERVAL); optional group e {} }",
        )
        .unwrap(),
    );
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(
        &mut bytes,
        schema,
        Arc::new(WriterProperties::builder().build()),
    )
    .unwrap();
    let mut row_group = writer.next_row_group().unwrap();
    let mut column = row_group.next_column().unwrap().unwrap();
    column
        .typed::<FixedLenByteArrayType>()
        .write_batch(&[FixedLenByteArray::from(vec![1u8; 12])], Some(&[1]), None)
        .unwrap();
    column.close().unwrap();
    row_group.close().unwrap();
    writer.close().unwrap();
    let bytes = refooted(&bytes, |footer| {
        footer
            .field(2)
            .item(1)
            .set(10, Thrift::Struct(vec![(11, Thrift::Struct(vec![]))]));
    });
    let path = common::write_file(dir.path(), "unknown_interval.parquet", bytes);
    let report = convert(&path, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(path.with_extension("out.csv")).unwrap(),
        "duration,e\n,\n"
    );
    assert!(
        report
            .notes
            .iter()
            .any(|note| note.contains("duration UNKNOWN -> nulls")),
        "{:?}",
        report.notes
    );
}

fn collection(name: &str, logical: LogicalType, inner: TypePtr) -> TypePtr {
    Arc::new(
        Type::group_type_builder(name)
            .with_repetition(Repetition::OPTIONAL)
            .with_logical_type(Some(logical))
            .with_fields(vec![inner])
            .build()
            .unwrap(),
    )
}

fn assert_left_out_with_note(shape: TypePtr, columns: &[Leaf], kept: &str, note: &str) {
    let dir = tempfile::tempdir().unwrap();
    let path = common::write_file(
        dir.path(),
        "shape.parquet",
        write(vec![int32("id"), shape], columns),
    );
    let report = convert(&path, OutputFormat::Csv).unwrap();
    assert_eq!(report.notes, [note]);
    assert_eq!(text_of(&path, OutputFormat::Csv), kept);
}

#[test]
fn a_map_whose_value_is_an_empty_group_is_left_out_with_a_note() {
    let key = Arc::new(
        Type::primitive_type_builder("key", parquet::basic::Type::INT32)
            .with_repetition(Repetition::REQUIRED)
            .build()
            .unwrap(),
    );
    let entries = repeated("key_value", vec![key, group("value", vec![])]);
    assert_left_out_with_note(
        collection("m", LogicalType::Map, entries),
        &[
            (&[1, 2, 3], &[1, 1, 1], None),
            (&[7, 8], &[2, 2, 0, 1], Some(&[0, 1, 0, 0])),
        ],
        "id\n1\n2\n3\n",
        "Lost detail in columns: m empty group left out (no values stored)",
    );
}

#[test]
fn a_list_of_lists_of_empty_groups_is_left_out_with_a_note() {
    let inner = collection(
        "element",
        LogicalType::List,
        repeated("list", vec![group("element", vec![])]),
    );
    assert_left_out_with_note(
        collection("nn", LogicalType::List, repeated("list", vec![inner])),
        &[(&[1, 2, 3], &[1, 1, 1], None)],
        "id\n1\n2\n3\n",
        "Lost detail in columns: nn empty group left out (no values stored)",
    );
}

#[test]
fn a_list_of_empty_groups_inside_a_struct_leaves_the_struct_fields_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let shape = group("s", vec![int32("a"), list_only()]);
    let bytes = write(
        vec![int32("id"), shape],
        &[(&[1, 2, 3], &[1, 1, 1], None), (&[4, 5], &[2, 2, 0], None)],
    );
    let path = common::write_file(dir.path(), "in_struct.parquet", bytes);
    let report = convert(&path, OutputFormat::Jsonl).unwrap();
    assert_eq!(
        report.notes,
        ["Lost detail in columns: s.tags empty group left out (no values stored)"]
    );
    let lines = text_of(&path, OutputFormat::Jsonl);
    assert!(lines.contains("\"a\":4"), "{lines}");
}

#[test]
fn a_kept_empty_group_inside_an_empty_group_stays_optional() {
    let dir = tempfile::tempdir().unwrap();
    let fields = vec![int32("id"), group("nested", vec![group("inner", vec![])])];
    let bytes = write(fields, &[(&[1], &[1], None)]);
    let path = common::write_file(dir.path(), "optional.parquet", bytes);
    convert(&path, OutputFormat::Parquet).expect("the file converts");
    let output = std::fs::File::open(path.with_extension("out.parquet")).unwrap();
    let schema = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(output)
        .unwrap()
        .schema()
        .clone();
    let arrow::datatypes::DataType::Struct(children) =
        schema.field_with_name("nested").unwrap().data_type()
    else {
        panic!("not a struct: {schema:?}");
    };
    assert!(children[0].is_nullable());
}
