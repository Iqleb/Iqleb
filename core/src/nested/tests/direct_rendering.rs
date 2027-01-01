use super::support::*;
use super::*;

fn every_arm_array() -> ArrayRef {
    let mut tags = ListBuilder::new(StringBuilder::new());
    tags.values().append_value("first \" quoted");
    tags.values().append_value("second\nline");
    tags.values().append_null();
    tags.append(true);

    let mut attrs = MapBuilder::new(None, StringBuilder::new(), Int64Builder::new());
    attrs.keys().append_value("alpha");
    attrs.values().append_value(-7);
    attrs.keys().append_value("omega");
    attrs.values().append_null();
    attrs.keys().append_value("quote \" and\nline");
    attrs.values().append_value(1);
    attrs.append(true).unwrap();

    let mut by_id = MapBuilder::new(None, Int64Builder::new(), StringBuilder::new());
    by_id.keys().append_value(-3);
    by_id.values().append_value("minus three");
    by_id.append(true).unwrap();

    let inner = StructArray::from(vec![field(
        "deep",
        Arc::new(Int64Array::from(vec![Some(9)])) as ArrayRef,
    )]);

    let cell = StructArray::from(vec![
        field("flag", Arc::new(BooleanArray::from(vec![Some(true)]))),
        field("count", Arc::new(Int64Array::from(vec![Some(-42)]))),
        field("ratio", Arc::new(Float64Array::from(vec![Some(0.1 + 0.2)]))),
        field("huge", Arc::new(Float64Array::from(vec![Some(1e300)]))),
        field("nan", Arc::new(Float64Array::from(vec![Some(f64::NAN)]))),
        field(
            "negative_infinity",
            Arc::new(Float64Array::from(vec![Some(f64::NEG_INFINITY)])),
        ),
        field(
            "text",
            Arc::new(StringArray::from(vec![Some("tab\there \u{1f600}")])),
        ),
        field(
            "blob",
            Arc::new(BinaryArray::from(vec![Some(&[0u8, 1, 250][..])])),
        ),
        field("day", Arc::new(Date32Array::from(vec![Some(19_000)]))),
        field(
            "instant",
            Arc::new(TimestampMicrosecondArray::from(vec![Some(
                1_700_000_000_123_456,
            )])),
        ),
        field("missing", Arc::new(Int64Array::from(vec![None]))),
        field("inner", Arc::new(inner)),
        field("tags", Arc::new(tags.finish())),
        field("attrs", Arc::new(attrs.finish())),
        field("by_id", Arc::new(by_id.finish())),
    ]);
    Arc::new(cell)
}

#[test]
fn direct_rendering_matches_the_json_value_renderer_arm_for_arm() {
    let array = every_arm_array();
    let through_a_tree =
        array_value_to_json(array.as_ref(), 0, Path::new("input.parquet"), "payload")
            .expect("the fixture renders")
            .to_string();
    assert_eq!(rendered_directly(&array, 0), through_a_tree);
}

#[test]
fn direct_rendering_stops_at_the_same_depth_ceiling() {
    let array = nested_list_array_at_depth(MAX_NESTED_DEPTH + 4);
    let through_a_tree =
        array_value_to_json(array.as_ref(), 0, Path::new("input.arrow"), "payload")
            .expect("the fixture renders")
            .to_string();
    assert_eq!(rendered_directly(&array, 0), through_a_tree);
}
