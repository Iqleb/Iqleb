use crate::common::options::options_for;
use crate::common::parquet_footer::{csv_of, refusal_of};
use parquet::basic::Compression;
use parquet::data_type::{ByteArray, ByteArrayType, Int32Type};
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use std::sync::Arc;

const LEGACY_INT: &str = "message t { required group l (LIST) { repeated group array (LIST) { repeated int32 array; } } }";
const MODERN_INT: &str = "message t { required group l (LIST) { repeated group list { required group element (LIST) { repeated group list { required int32 element; } } } } }";
const LEGACY_OPTIONAL_INT: &str = "message t { optional group l (LIST) { repeated group array (LIST) { repeated int32 array; } } }";
const MODERN_OPTIONAL_INT: &str = "message t { optional group l (LIST) { repeated group list { required group element (LIST) { repeated group list { required int32 element; } } } } }";
const LEGACY_TEXT: &str = "message t { required group l (LIST) { repeated group array (LIST) { repeated binary array (UTF8); } } }";
const MODERN_TEXT: &str = "message t { required group l (LIST) { repeated group list { required group element (LIST) { repeated group list { required binary element (UTF8); } } } } }";
const LEGACY_THREE_LEVELS: &str = "message t { required group l (LIST) { repeated group array (LIST) { repeated group array (LIST) { repeated int32 array; } } } }";
const MODERN_THREE_LEVELS: &str = "message t { required group l (LIST) { repeated group list { required group element (LIST) { repeated group list { required group element (LIST) { repeated group list { required int32 element; } } } } } } }";
const LEGACY_STRUCTS: &str = "message t { required group l (LIST) { repeated group array (LIST) { repeated group array (LIST) { repeated group array { required int32 a; optional binary b (UTF8); } } } } }";
const MODERN_STRUCTS: &str = "message t { required group l (LIST) { repeated group list { required group element (LIST) { repeated group list { required group element (LIST) { repeated group list { required group element { required int32 a; optional binary b (UTF8); } } } } } } } }";
const LEGACY_OPTIONAL_THREE_LEVELS: &str = "message t { optional group l (LIST) { repeated group array (LIST) { repeated group array (LIST) { repeated int32 array; } } } }";
const MODERN_OPTIONAL_THREE_LEVELS: &str = "message t { optional group l (LIST) { repeated group list { required group element (LIST) { repeated group list { required group element (LIST) { repeated group list { required int32 element; } } } } } } }";
const SINGLE_REPEATED_CHILD: &str =
    "message t { required group l (LIST) { repeated group array (LIST) { repeated int32 x; } } }";
const TWO_FIELD_ELEMENT: &str = "message t { required group l (LIST) { repeated group array (LIST) { required int32 a; required int32 b; } } }";
const BARE_REPEATED_LIST: &str =
    "message t { repeated group l (LIST) { repeated group array (LIST) { repeated int32 array; } } }";
const MALFORMED_INNER: &str = "message t { required group l (LIST) { repeated group array (LIST) { repeated group array (LIST) { required int32 a; required int32 b; } } } }";

enum Column<'a> {
    Int(&'a [i32], &'a [i16], &'a [i16]),
    Text(&'a [&'a str], &'a [i16], &'a [i16]),
}

fn file(schema: &str, columns: &[Column]) -> Vec<u8> {
    let schema = Arc::new(parse_message_type(schema).unwrap());
    let properties = Arc::new(
        WriterProperties::builder()
            .set_compression(Compression::UNCOMPRESSED)
            .set_dictionary_enabled(false)
            .build(),
    );
    let mut bytes = Vec::new();
    let mut writer = SerializedFileWriter::new(&mut bytes, schema, properties).unwrap();
    let mut group = writer.next_row_group().unwrap();
    for column in columns {
        let mut chunk = group.next_column().unwrap().unwrap();
        match column {
            Column::Int(values, defs, reps) => chunk
                .typed::<Int32Type>()
                .write_batch(values, Some(defs), Some(reps))
                .unwrap(),
            Column::Text(values, defs, reps) => chunk
                .typed::<ByteArrayType>()
                .write_batch(
                    &values
                        .iter()
                        .map(|v| ByteArray::from(v.as_bytes()))
                        .collect::<Vec<_>>(),
                    Some(defs),
                    Some(reps),
                )
                .unwrap(),
        };
        chunk.close().unwrap();
    }
    group.close().unwrap();
    writer.close().unwrap();
    bytes
}

fn same_rows(legacy: &str, modern: &str, columns: &[Column]) -> String {
    let expected = csv_of(&file(modern, columns)).unwrap();
    assert_eq!(csv_of(&file(legacy, columns)).unwrap(), expected);
    expected
}

fn ints() -> [Column<'static>; 1] {
    [Column::Int(
        &[1, 2, 3, 4, 5, 6],
        &[2, 2, 2, 0, 1, 2, 1, 2, 2],
        &[0, 2, 1, 0, 0, 0, 1, 1, 2],
    )]
}

#[test]
fn a_list_of_int_lists_written_as_repeated_list_groups_converts() {
    let rows = same_rows(LEGACY_INT, MODERN_INT, &ints());
    assert!(rows.contains("1") && rows.contains("6"), "{rows}");
}

#[test]
fn an_optional_list_of_int_lists_keeps_null_and_empty_apart() {
    let columns = [Column::Int(
        &[1, 2, 3],
        &[3, 3, 3, 0, 1, 2],
        &[0, 2, 1, 0, 0, 0],
    )];
    let rows = same_rows(LEGACY_OPTIONAL_INT, MODERN_OPTIONAL_INT, &columns);
    assert_eq!(rows.lines().count(), 5, "{rows}");
}

#[test]
fn a_list_of_string_lists_with_empty_inner_lists_converts() {
    let columns = [Column::Text(
        &["a", "b", "c", "d"],
        &[2, 2, 1, 2, 0, 2],
        &[0, 2, 1, 1, 0, 0],
    )];
    let rows = same_rows(LEGACY_TEXT, MODERN_TEXT, &columns);
    assert!(rows.contains("a") && rows.contains("d"), "{rows}");
}

#[test]
fn three_levels_of_repeated_list_groups_convert() {
    let columns = [Column::Int(
        &[0, 1, 2, 3, 4],
        &[3, 3, 3, 1, 2, 3, 3, 0],
        &[0, 3, 2, 1, 1, 1, 3, 0],
    )];
    same_rows(LEGACY_THREE_LEVELS, MODERN_THREE_LEVELS, &columns);
}

#[test]
fn an_optional_three_level_list_keeps_null_and_empty_apart() {
    let columns = [Column::Int(
        &[0, 1, 2],
        &[4, 4, 4, 0, 1, 2, 3],
        &[0, 3, 2, 0, 0, 0, 0],
    )];
    same_rows(
        LEGACY_OPTIONAL_THREE_LEVELS,
        MODERN_OPTIONAL_THREE_LEVELS,
        &columns,
    );
}

#[test]
fn lists_of_lists_of_structs_written_as_repeated_list_groups_convert() {
    let columns = [
        Column::Int(&[1, 2, 3], &[3, 3, 3, 1, 0], &[0, 3, 2, 1, 0]),
        Column::Text(&["x", "z"], &[4, 3, 4, 1, 0], &[0, 3, 2, 1, 0]),
    ];
    same_rows(LEGACY_STRUCTS, MODERN_STRUCTS, &columns);
}

#[test]
fn a_repeated_list_group_with_one_repeated_child_still_converts_as_before() {
    let columns = [Column::Int(&[1, 2, 3], &[2, 2, 1, 2], &[0, 2, 1, 1])];
    let rows = csv_of(&file(SINGLE_REPEATED_CHILD, &columns)).unwrap();
    assert!(rows.contains("1") && rows.contains("3"), "{rows}");
}

#[test]
fn a_repeated_list_group_with_two_fields_still_converts_as_a_list_of_structs() {
    let columns = [
        Column::Int(&[1, 2], &[1, 1], &[0, 1]),
        Column::Int(&[3, 4], &[1, 1], &[0, 1]),
    ];
    let rows = csv_of(&file(TWO_FIELD_ELEMENT, &columns)).unwrap();
    assert!(rows.contains("4"), "{rows}");
}

#[test]
fn a_repeated_list_group_outside_a_list_is_refused_naming_the_column() {
    let message = refusal_of(&file(
        BARE_REPEATED_LIST,
        &[Column::Int(&[1, 2], &[3, 3], &[0, 1])],
    ));
    assert!(!message.contains("Arrow:"), "{message}");
    assert!(
        message.contains("'l'") || message.contains("\"l\""),
        "{message}"
    );
}

#[test]
fn a_malformed_inner_repeated_list_group_is_refused_without_the_library_text() {
    let columns = [
        Column::Int(&[1, 2], &[2, 2], &[0, 1]),
        Column::Int(&[3, 4], &[2, 2], &[0, 1]),
    ];
    let message = refusal_of(&file(MALFORMED_INNER, &columns));
    assert!(!message.contains("Arrow:"), "{message}");
}

fn chain_schema(groups: usize) -> String {
    let mut schema = String::from("message t { required group l (LIST) { ");
    for _ in 0..groups {
        schema.push_str("repeated group array (LIST) { ");
    }
    schema.push_str("repeated int32 array; ");
    schema.push_str(&"} ".repeat(groups + 1));
    schema.push('}');
    schema
}

fn chain_file(groups: usize) -> Vec<u8> {
    file(
        &chain_schema(groups),
        &[Column::Int(&[7], &[groups as i16 + 1], &[0])],
    )
}

#[test]
fn a_chain_of_repeated_list_groups_at_the_nesting_limit_converts() {
    let rows = csv_of(&chain_file(30)).unwrap();
    assert!(rows.starts_with("l\n"), "{rows}");
}

#[test]
fn a_chain_of_repeated_list_groups_past_a_depth_limit_is_refused_as_too_deep() {
    for groups in [40, 70] {
        let message = refusal_of(&chain_file(groups));
        assert!(!message.contains("Arrow:"), "{groups}: {message}");
        assert!(message.contains("nest"), "{groups}: {message}");
    }
}

fn arrow_type_of(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let input = crate::common::write_file(dir.path(), "in.parquet", bytes);
    let output = dir.path().join("out.arrow");
    let options = options_for(iqleb_core::OutputFormat::Arrow);
    iqleb_core::convert(&input, &output, &options, |_| {}).unwrap();
    let reader =
        arrow::ipc::reader::FileReader::try_new(std::fs::File::open(&output).unwrap(), None)
            .unwrap();
    format!("{:?}", reader.schema().field(0).data_type())
}

#[test]
fn a_repeated_list_group_with_one_repeated_child_keeps_its_arrow_type() {
    let columns = [Column::Int(&[1, 2, 3], &[2, 2, 1, 2], &[0, 2, 1, 1])];
    assert_eq!(
        arrow_type_of(&file(SINGLE_REPEATED_CHILD, &columns)),
        "List(Field { name: \"x\", data_type: List(Field { name: \"x\", data_type: Int64 }) })"
    );
}

#[test]
fn a_repeated_list_group_named_like_another_refusal_is_still_refused_by_kind() {
    let schema = BARE_REPEATED_LIST.replace(" l (LIST)", " the_footer_is_damaged (LIST)");
    let error =
        csv_of(&file(&schema, &[Column::Int(&[1, 2], &[3, 3], &[0, 1])])).expect_err("refused");
    assert_eq!(error.kind(), "unsupported-parquet-column");
}

const ROOT_REPEATED_LIST: &str = "message t { repeated group l (LIST) { repeated int32 array; } }";
const STRUCT_FIELD_REPEATED_LIST: &str =
    "message t { required group s { repeated group l (LIST) { repeated int32 array; } } }";

fn one_row_ints() -> [Column<'static>; 1] {
    [Column::Int(&[1, 2, 3], &[2, 2, 2], &[0, 2, 0])]
}

#[test]
fn a_root_repeated_list_group_stays_refused_because_pyarrow_26_refuses_it_as_repeated_list_annotated_groups(
) {
    let error = csv_of(&file(ROOT_REPEATED_LIST, &one_row_ints())).expect_err("refused");
    assert_eq!(error.kind(), "unsupported-parquet-column");
    let message = error.to_string();
    assert!(message.contains("repeated LIST"), "{message}");
    assert!(
        message.contains("'l'") || message.contains("\"l\""),
        "{message}"
    );
}

#[test]
fn a_struct_field_repeated_list_group_stays_refused_because_pyarrow_26_refuses_it_as_repeated_list_annotated_groups(
) {
    let error = csv_of(&file(STRUCT_FIELD_REPEATED_LIST, &one_row_ints())).expect_err("refused");
    assert_eq!(error.kind(), "unsupported-parquet-column");
    let message = error.to_string();
    assert!(message.contains("repeated LIST"), "{message}");
}
