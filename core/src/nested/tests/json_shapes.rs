use super::*;

#[test]
fn a_struct_renders_as_a_json_object() {
    let ints: ArrayRef = Arc::new(Int64Array::from(vec![Some(1), None]));
    let strs: ArrayRef = Arc::new(StringArray::from(vec![Some("x"), Some("y")]));
    let array = StructArray::from(vec![
        (Arc::new(Field::new("k", DataType::Int64, true)), ints),
        (Arc::new(Field::new("s", DataType::Utf8, true)), strs),
    ]);
    assert_eq!(
        array_value_to_json(&array, 0, Path::new("input.arrow"), "payload").unwrap(),
        serde_json::json!({"k": 1, "s": "x"})
    );

    assert_eq!(
        array_value_to_json(&array, 1, Path::new("input.arrow"), "payload").unwrap(),
        serde_json::json!({"k": null, "s": "y"})
    );
}

#[test]
fn a_list_renders_as_a_json_array_and_keeps_an_empty_one() {
    let mut b = ListBuilder::new(Int64Builder::new());
    b.values().append_value(1);
    b.values().append_value(2);
    b.append(true);
    b.append(true);
    let array = b.finish();
    assert_eq!(
        array_value_to_json(&array, 0, Path::new("input.arrow"), "payload").unwrap(),
        serde_json::json!([1, 2])
    );
    assert_eq!(
        array_value_to_json(&array, 1, Path::new("input.arrow"), "payload").unwrap(),
        serde_json::json!([])
    );
}

#[test]
fn a_null_nested_value_flattens_to_a_null_cell_not_the_text_null() {
    let mut b = ListBuilder::new(Int64Builder::new());
    b.values().append_value(7);
    b.append(true);
    b.append(false);
    let array: ArrayRef = Arc::new(b.finish());
    let flat = nested_to_json_string(&array, Path::new("input.arrow"), "payload").unwrap();
    let flat = flat.as_any().downcast_ref::<StringArray>().unwrap();
    assert_eq!(flat.value(0), "[7]");
    assert!(flat.is_null(1));
}

#[test]
fn flatten_batch_error_preserves_source_path() {
    let path = Path::new("fixture.csv");
    let schema = Arc::new(Schema::new(vec![Field::new("a", DataType::Utf8, true)]));
    let batch = RecordBatch::try_from_iter(vec![
        ("a", Arc::new(Int64Array::from(vec![1])) as ArrayRef),
        ("b", Arc::new(Int64Array::from(vec![2])) as ArrayRef),
    ])
    .unwrap();
    let err = flatten_batch(path, &schema, batch).unwrap_err();

    match &err {
        IqlebError::ReadFailed { path: err_path, .. } => {
            assert_eq!(err_path, &path.display().to_string());
            assert!(err.to_string().contains(&path.display().to_string()));
        }
        other => panic!("expected ReadFailed, got {other:?}"),
    }
}
