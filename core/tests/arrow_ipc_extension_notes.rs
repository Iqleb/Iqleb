use crate::common::ipc_file::ipc_file;
use arrow::array::{
    Array, ArrayRef, BinaryArray, DictionaryArray, Int32Array, ListArray, MapArray, RecordBatch,
    StringArray, StructArray,
};
use arrow::buffer::OffsetBuffer;
use arrow::datatypes::{DataType, Field, Fields, Int8Type, Schema};
use iqleb_core::{convert, inspect, ConvertOptions, IqlebError, OutputFormat};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

fn tagged(field: Field, name: &str) -> Field {
    field.with_metadata(HashMap::from([
        ("ARROW:extension:name".to_string(), name.to_string()),
        ("ARROW:extension:metadata".to_string(), String::new()),
    ]))
}

fn binary(bytes: &[&[u8]]) -> ArrayRef {
    Arc::new(BinaryArray::from_iter_values(bytes.iter().copied()))
}

fn variant_struct() -> (Fields, ArrayRef) {
    let fields = Fields::from(vec![
        Field::new("metadata", DataType::Binary, false),
        Field::new("value", DataType::Binary, false),
    ]);
    let array = StructArray::new(
        fields.clone(),
        vec![binary(&[b"\x01\x00\x00"]), binary(&[b"\x0c\x2a"])],
        None,
    );
    (fields, Arc::new(array))
}

fn batch_of(columns: Vec<(Field, ArrayRef)>) -> RecordBatch {
    let schema = Schema::new(
        columns
            .iter()
            .map(|(field, _)| field.clone())
            .collect::<Vec<_>>(),
    );
    RecordBatch::try_new(
        Arc::new(schema),
        columns.into_iter().map(|(_, array)| array).collect(),
    )
    .unwrap()
}

fn tagged_batch() -> RecordBatch {
    let (fields, group) = variant_struct();
    batch_of(vec![
        (
            tagged(
                Field::new("var", DataType::Struct(fields), false),
                "arrow.parquet.variant",
            ),
            group,
        ),
        (
            tagged(Field::new("geom", DataType::Binary, false), "geoarrow.wkb"),
            binary(&[b"\x01\x01"]),
        ),
    ])
}

fn convert_notes(bytes: &[u8], dir: &Path, fail_on_loss: bool) -> Result<Vec<String>, IqlebError> {
    let input = crate::common::write_file(dir, "in.arrow", bytes);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        fail_on_loss,
        ..Default::default()
    };
    convert(&input, &dir.join("out.csv"), &options, |_| {}).map(|report| report.notes)
}

fn note(changes: &[&str]) -> String {
    format!("Lost detail in columns: {}", changes.join("; "))
}

#[test]
fn extension_columns_are_noted_with_the_extension_name() {
    let dir = tempfile::tempdir().unwrap();
    let notes = convert_notes(&ipc_file(&tagged_batch()), dir.path(), false).unwrap();
    assert_eq!(
        notes,
        [note(&[
            "var arrow.parquet.variant extension -> stored values (extension meaning not applied)",
            "geom geoarrow.wkb extension -> stored values (extension meaning not applied)",
        ])]
    );
}

#[test]
fn fail_on_loss_refuses_an_extension_column() {
    let dir = tempfile::tempdir().unwrap();
    let error = convert_notes(&ipc_file(&tagged_batch()), dir.path(), true).unwrap_err();
    assert!(
        matches!(&error, IqlebError::FidelityLoss { kinds, .. } if kinds == "valueDetailLost"),
        "{error}"
    );
}

#[test]
fn inspect_lists_the_extension_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = crate::common::write_file(dir.path(), "in.arrow", ipc_file(&tagged_batch()));
    let info = inspect(&input, None).unwrap();
    assert_eq!(info.notes.len(), 1, "{:?}", info.notes);
    assert!(info.notes[0].contains("geoarrow.wkb"), "{:?}", info.notes);
}

#[test]
fn a_zero_row_file_is_still_noted() {
    let dir = tempfile::tempdir().unwrap();
    let schema = Arc::new(Schema::new(vec![tagged(
        Field::new("geom", DataType::Binary, true),
        "geoarrow.wkb",
    )]));
    let empty = RecordBatch::new_empty(schema);
    let notes = convert_notes(&ipc_file(&empty), dir.path(), false).unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
}

#[test]
fn an_extension_inside_a_struct_list_or_map_is_noted_under_its_top_level_column() {
    let dir = tempfile::tempdir().unwrap();
    let leaf = tagged(Field::new("item", DataType::Binary, true), "geoarrow.wkb");
    let inner = binary(&[b"\x01"]);
    let list_type = DataType::List(Arc::new(leaf.clone()));
    let list = ListArray::new(
        Arc::new(leaf.clone()),
        OffsetBuffer::from_lengths([1]),
        inner.clone(),
        None,
    );
    let wrapper_fields = Fields::from(vec![leaf.clone().with_name("g")]);
    let wrapper = StructArray::new(wrapper_fields.clone(), vec![inner.clone()], None);
    let entries_fields = Fields::from(vec![
        Field::new("keys", DataType::Utf8, false),
        leaf.clone().with_name("values"),
    ]);
    let entries = StructArray::new(
        entries_fields.clone(),
        vec![Arc::new(StringArray::from(vec!["k"])) as ArrayRef, inner],
        None,
    );
    let entries_field = Arc::new(Field::new(
        "entries",
        DataType::Struct(entries_fields),
        false,
    ));
    let map_type = DataType::Map(entries_field.clone(), false);
    let map = MapArray::new(
        entries_field,
        OffsetBuffer::from_lengths([1]),
        entries,
        None,
        false,
    );
    let batch = batch_of(vec![
        (Field::new("lst", list_type, true), Arc::new(list)),
        (
            Field::new("st", DataType::Struct(wrapper_fields), true),
            Arc::new(wrapper),
        ),
        (Field::new("mp", map_type, true), Arc::new(map)),
        (
            Field::new("plain", DataType::Int32, true),
            Arc::new(Int32Array::from(vec![1])),
        ),
    ]);
    let notes = convert_notes(&ipc_file(&batch), dir.path(), false).unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    let text = &notes[0];
    for column in ["lst", "st", "mp"] {
        assert!(
            text.contains(&format!("{column} geoarrow.wkb extension")),
            "{text}"
        );
    }
    assert!(!text.contains("plain"), "{text}");
}

#[test]
fn only_the_first_extension_of_a_column_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let fields = Fields::from(vec![
        tagged(Field::new("a", DataType::Binary, true), "first.ext"),
        tagged(Field::new("b", DataType::Binary, true), "second.ext"),
    ]);
    let group = StructArray::new(fields.clone(), vec![binary(&[b"x"]), binary(&[b"y"])], None);
    let batch = batch_of(vec![(
        tagged(Field::new("s", DataType::Struct(fields), true), "outer.ext"),
        Arc::new(group),
    )]);
    let notes = convert_notes(&ipc_file(&batch), dir.path(), false).unwrap();
    assert_eq!(
        notes,
        [note(&[
            "s outer.ext extension -> stored values (extension meaning not applied)"
        ])]
    );
}

#[test]
fn a_dictionary_encoded_extension_column_is_noted() {
    let dir = tempfile::tempdir().unwrap();
    let keys = arrow::array::Int8Array::from(vec![0, 0]);
    let values = Arc::new(StringArray::from(vec!["a"])) as ArrayRef;
    let dict = DictionaryArray::<Int8Type>::try_new(keys, values).unwrap();
    let batch = batch_of(vec![(
        tagged(
            Field::new(
                "d",
                DataType::Dictionary(Box::new(DataType::Int8), Box::new(DataType::Utf8)),
                true,
            ),
            "my.text",
        ),
        Arc::new(dict),
    )]);
    let notes = convert_notes(&ipc_file(&batch), dir.path(), false).unwrap();
    assert_eq!(
        notes,
        [note(&[
            "d my.text extension -> stored values (extension meaning not applied)"
        ])]
    );
}

#[test]
fn fields_without_a_usable_extension_name_add_no_note() {
    let dir = tempfile::tempdir().unwrap();
    let only_metadata = Field::new("m", DataType::Binary, true).with_metadata(HashMap::from([(
        "ARROW:extension:metadata".to_string(),
        "{}".to_string(),
    )]));
    let empty_name = tagged(Field::new("e", DataType::Binary, true), "");
    let other = Field::new("o", DataType::Binary, true)
        .with_metadata(HashMap::from([("owner".to_string(), "x".to_string())]));
    let batch = batch_of(vec![
        (only_metadata, binary(&[b"1"])),
        (empty_name, binary(&[b"2"])),
        (other, binary(&[b"3"])),
    ]);
    assert!(convert_notes(&ipc_file(&batch), dir.path(), false)
        .unwrap()
        .is_empty());
}

#[test]
fn an_extension_name_is_shortened_past_forty_characters() {
    let dir = tempfile::tempdir().unwrap();
    for (length, shown) in [(40, 40), (41, 40)] {
        let name = "x".repeat(length);
        let batch = batch_of(vec![(
            tagged(Field::new("c", DataType::Binary, true), &name),
            binary(&[b"1"]),
        )]);
        let notes = convert_notes(&ipc_file(&batch), dir.path(), false).unwrap();
        let ellipsis = if length > shown { "…" } else { "" };
        assert_eq!(
            notes,
            [note(&[&format!(
                "c {}{ellipsis} extension -> stored values (extension meaning not applied)",
                "x".repeat(shown)
            )])]
        );
    }
}

#[test]
fn the_converted_bytes_are_unchanged_by_the_note() {
    let dir = tempfile::tempdir().unwrap();
    convert_notes(&ipc_file(&tagged_batch()), dir.path(), false).unwrap();
    let csv = std::fs::read_to_string(dir.path().join("out.csv")).unwrap();
    assert_eq!(
        csv,
        "var,geom\n\"{\"\"metadata\"\":\"\"base64:AQAA\"\",\"\"value\"\":\"\"base64:DCo=\"\"}\",base64:AQE=\n"
    );
}

fn only_note(batch: &RecordBatch, dir: &Path) -> String {
    let notes = convert_notes(&ipc_file(batch), dir, false).unwrap();
    assert_eq!(notes.len(), 1, "{notes:?}");
    notes[0].clone()
}

#[test]
fn the_first_child_extension_is_named_when_the_column_itself_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let fields = Fields::from(vec![
        tagged(Field::new("a", DataType::Binary, true), "first.ext"),
        tagged(Field::new("b", DataType::Binary, true), "second.ext"),
        tagged(Field::new("c", DataType::Binary, true), "third.ext"),
    ]);
    let group = StructArray::new(
        fields.clone(),
        vec![binary(&[b"x"]), binary(&[b"y"]), binary(&[b"z"])],
        None,
    );
    let batch = batch_of(vec![(
        Field::new("s", DataType::Struct(fields), true),
        Arc::new(group),
    )]);
    assert_eq!(
        only_note(&batch, dir.path()),
        note(&["s first.ext extension -> stored values (extension meaning not applied)"])
    );
}

#[test]
fn every_list_kind_is_searched_for_an_extension() {
    let dir = tempfile::tempdir().unwrap();
    let leaf = Arc::new(tagged(
        Field::new("item", DataType::Binary, true),
        "geoarrow.wkb",
    ));
    let values = binary(&[b"\x01"]);
    let large = arrow::array::LargeListArray::new(
        leaf.clone(),
        arrow::buffer::OffsetBuffer::from_lengths([1]),
        values.clone(),
        None,
    );
    let fixed = arrow::array::FixedSizeListArray::new(leaf.clone(), 1, values.clone(), None);
    let batch = batch_of(vec![
        (
            Field::new("large", DataType::LargeList(leaf.clone()), true),
            Arc::new(large),
        ),
        (
            Field::new("fixed", DataType::FixedSizeList(leaf, 1), true),
            Arc::new(fixed),
        ),
    ]);
    let text = only_note(&batch, dir.path());
    for column in ["large", "fixed"] {
        assert!(
            text.contains(&format!("{column} geoarrow.wkb extension")),
            "{text}"
        );
    }
}

#[test]
fn a_run_end_encoded_extension_column_is_noted() {
    let dir = tempfile::tempdir().unwrap();
    let values = Arc::new(tagged(
        Field::new("values", DataType::Binary, true),
        "geoarrow.wkb",
    ));
    let ends = Arc::new(Field::new("run_ends", DataType::Int32, false));
    let data_type = DataType::RunEndEncoded(ends, values);
    let array = arrow::array::make_array(
        arrow::array::ArrayData::builder(data_type.clone())
            .len(2)
            .add_child_data(Int32Array::from(vec![2]).to_data())
            .add_child_data(BinaryArray::from_iter_values([b"\x01".as_slice()]).to_data())
            .build()
            .unwrap(),
    );
    let batch = batch_of(vec![(Field::new("r", data_type, true), array)]);
    assert_eq!(
        only_note(&batch, dir.path()),
        note(&["r geoarrow.wkb extension -> stored values (extension meaning not applied)"])
    );
}

#[test]
fn a_type_change_is_listed_before_the_extension_of_the_same_column() {
    let dir = tempfile::tempdir().unwrap();
    let values =
        arrow::array::FixedSizeBinaryArray::try_from_iter([[0u8; 16]].into_iter()).unwrap();
    let batch = batch_of(vec![(
        tagged(
            Field::new("u", DataType::FixedSizeBinary(16), true),
            "arrow.uuid",
        ),
        Arc::new(values),
    )]);
    let notes = convert_notes(&ipc_file(&batch), dir.path(), false).unwrap();
    assert_eq!(
        notes,
        [
            "Changed column types: u fixed_size_binary(16) -> binary".to_string(),
            note(&["u arrow.uuid extension -> stored values (extension meaning not applied)"]),
        ]
    );
}

#[test]
fn list_view_kinds_are_searched_for_an_extension() {
    let dir = tempfile::tempdir().unwrap();
    let leaf = Arc::new(tagged(
        Field::new("item", DataType::Binary, true),
        "geoarrow.wkb",
    ));
    let values = binary(&[b"\x01"]);
    let small = arrow::array::ListViewArray::new(
        leaf.clone(),
        arrow::buffer::ScalarBuffer::from(vec![0i32]),
        arrow::buffer::ScalarBuffer::from(vec![1i32]),
        values.clone(),
        None,
    );
    let large = arrow::array::LargeListViewArray::new(
        leaf.clone(),
        arrow::buffer::ScalarBuffer::from(vec![0i64]),
        arrow::buffer::ScalarBuffer::from(vec![1i64]),
        values,
        None,
    );
    for (name, data_type, array) in [
        (
            "small",
            DataType::ListView(leaf.clone()),
            Arc::new(small) as ArrayRef,
        ),
        ("large", DataType::LargeListView(leaf), Arc::new(large)),
    ] {
        let batch = batch_of(vec![(Field::new(name, data_type, true), array)]);
        let text = only_note(&batch, dir.path());
        assert!(
            text.contains(&format!("{name} geoarrow.wkb extension")),
            "{text}"
        );
    }
}

#[test]
fn a_dictionary_of_structs_is_searched_for_an_extension() {
    let dir = tempfile::tempdir().unwrap();
    let fields = Fields::from(vec![tagged(
        Field::new("g", DataType::Binary, true),
        "geoarrow.wkb",
    )]);
    let values = StructArray::new(fields.clone(), vec![binary(&[b"\x01"])], None);
    let keys = arrow::array::Int8Array::from(vec![0, 0]);
    let dict = DictionaryArray::<Int8Type>::try_new(keys, Arc::new(values)).unwrap();
    let batch = batch_of(vec![(
        Field::new(
            "d",
            DataType::Dictionary(Box::new(DataType::Int8), Box::new(DataType::Struct(fields))),
            true,
        ),
        Arc::new(dict),
    )]);
    let notes = convert_notes(&ipc_file(&batch), dir.path(), false).unwrap();
    assert!(
        notes.iter().any(|n| n.contains("d geoarrow.wkb extension")),
        "{notes:?}"
    );
}

#[test]
fn a_union_column_is_refused_wherever_it_sits() {
    let dir = tempfile::tempdir().unwrap();
    let member = tagged(Field::new("b", DataType::Binary, true), "geoarrow.wkb");
    let union_fields = arrow::datatypes::UnionFields::try_new(vec![0i8], vec![member]).unwrap();
    let union_type = DataType::Union(union_fields.clone(), arrow::datatypes::UnionMode::Sparse);
    let union = || -> ArrayRef {
        Arc::new(
            arrow::array::UnionArray::try_new(
                union_fields.clone(),
                arrow::buffer::ScalarBuffer::from(vec![0i8]),
                None,
                vec![binary(&[b"\x01"])],
            )
            .unwrap(),
        )
    };
    let struct_fields = Fields::from(vec![Field::new("u", union_type.clone(), true)]);
    let item = Arc::new(Field::new("item", union_type.clone(), true));
    let columns = [
        (Field::new("top", union_type.clone(), true), union()),
        (
            Field::new("s", DataType::Struct(struct_fields.clone()), true),
            Arc::new(StructArray::new(struct_fields, vec![union()], None)) as ArrayRef,
        ),
        (
            Field::new("l", DataType::List(item.clone()), true),
            Arc::new(ListArray::new(
                item,
                OffsetBuffer::from_lengths([1]),
                union(),
                None,
            )) as ArrayRef,
        ),
    ];
    for column in columns {
        let batch = batch_of(vec![column]);
        let error = convert_notes(&ipc_file(&batch), dir.path(), false).unwrap_err();
        assert!(
            matches!(error, IqlebError::UnsupportedArrowColumn { .. }),
            "{error}"
        );
    }
}
