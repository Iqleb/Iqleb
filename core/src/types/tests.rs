use super::*;
use arrow::datatypes::Field;
use std::sync::Arc;

#[test]
fn an_integer_beyond_two_to_the_53_never_merges_into_float() {
    use ColKind::*;
    assert_eq!(ColKind::of_integer(1 << 53), Integer);
    assert_eq!(ColKind::of_integer(-(1 << 53)), Integer);
    assert_eq!(ColKind::of_integer((1 << 53) + 1), WideInteger);
    assert_eq!(ColKind::of_integer(i64::MIN), WideInteger);
    assert_eq!(Integer.merge(WideInteger), WideInteger);
    assert_eq!(WideInteger.merge(Integer), WideInteger);
    assert_eq!(WideInteger.merge(Float), Str);
    assert_eq!(Float.merge(WideInteger), Str);
    assert_eq!(Integer.merge(Float), Float);
    assert_eq!(WideInteger.to_ui(), UiType::Integer);
}

fn ints(name: &str) -> Field {
    Field::new(name, DataType::Int64, true)
}

fn structure(name: &str, children: Vec<Field>) -> Field {
    Field::new(name, DataType::Struct(children.into()), true)
}

fn list(name: &str, item: Field) -> Field {
    Field::new(name, DataType::List(Arc::new(item)), true)
}

fn fields(fields: Vec<Field>) -> Fields {
    fields.into()
}

fn duplicate_name(fields: Vec<Field>) -> String {
    match check_duplicate_fields(&self::fields(fields), InputFormat::Parquet) {
        Err(crate::IqlebError::DuplicateColumn { name, .. }) => name,
        other => panic!("expected a duplicate-column refusal, got: {other:?}"),
    }
}

fn accepts(fields: Vec<Field>) {
    check_duplicate_fields(&self::fields(fields), InputFormat::Parquet)
        .expect("schema must be accepted");
}

#[test]
fn a_repeated_top_level_name_is_refused_by_its_bare_name() {
    assert_eq!(duplicate_name(vec![ints("same"), ints("same")]), "same");
}

#[test]
fn a_repeated_struct_child_is_refused_by_its_dotted_path() {
    assert_eq!(
        duplicate_name(vec![structure("s", vec![ints("same"), ints("same")])]),
        "s.same"
    );
    assert_eq!(
        duplicate_name(vec![structure(
            "outer",
            vec![structure("inner", vec![ints("same"), ints("same")])],
        )]),
        "outer.inner.same"
    );
}

#[test]
fn a_child_may_share_its_parents_name() {
    accepts(vec![structure("s", vec![ints("s")])]);
}

#[test]
fn the_same_child_name_under_different_parents_is_not_ambiguous() {
    accepts(vec![
        structure("a", vec![ints("same")]),
        structure("b", vec![ints("same")]),
    ]);
    accepts(vec![
        list("xs", ints("element")),
        list("ys", ints("element")),
    ]);
}

#[test]
fn a_duplicate_inside_a_list_item_is_refused_under_the_list_column() {
    assert_eq!(
        duplicate_name(vec![list(
            "xs",
            structure("item", vec![ints("same"), ints("same")]),
        )]),
        "xs.same"
    );
}

#[test]
fn a_duplicate_inside_a_list_view_or_run_end_encoded_item_is_refused() {
    let run_ends = Arc::new(Field::new("run_ends", DataType::Int32, false));
    let item = Arc::new(structure("item", vec![ints("same"), ints("same")]));
    for dt in [
        DataType::ListView(item.clone()),
        DataType::LargeListView(item.clone()),
        DataType::RunEndEncoded(run_ends, item),
    ] {
        let name = duplicate_name(vec![Field::new("xs", dt.clone(), true)]);
        assert_eq!(name, "xs.same", "{dt}");
    }
}

#[test]
fn list_views_are_nested_ui_types() {
    let item = Arc::new(ints("item"));
    assert_eq!(
        UiType::from_arrow(&DataType::ListView(item.clone())),
        Some(UiType::Nested)
    );
    assert_eq!(
        UiType::from_arrow(&DataType::LargeListView(item)),
        Some(UiType::Nested)
    );
}

#[test]
fn a_map_entrys_own_child_names_are_not_keys_and_may_repeat() {
    let entries = structure("key_value", vec![ints("same"), ints("same")]);
    accepts(vec![Field::new(
        "m",
        DataType::Map(Arc::new(entries), false),
        true,
    )]);
}

#[test]
fn a_duplicate_inside_a_map_value_is_refused() {
    let entries = structure(
        "key_value",
        vec![
            Field::new("key", DataType::Utf8, false),
            structure("value", vec![ints("same"), ints("same")]),
        ],
    );
    assert_eq!(
        duplicate_name(vec![Field::new(
            "m",
            DataType::Map(Arc::new(entries), false),
            true,
        )]),
        "m.same"
    );
}

#[test]
fn a_duplicate_under_a_dictionary_is_refused_without_costing_a_level() {
    let inner = DataType::Struct(fields(vec![ints("same"), ints("same")]));
    assert_eq!(
        duplicate_name(vec![Field::new(
            "d",
            DataType::Dictionary(Box::new(DataType::Int32), Box::new(inner)),
            true,
        )]),
        "d.same"
    );
}

#[test]
fn names_differing_only_in_case_are_distinct() {
    accepts(vec![ints("Case"), ints("case")]);
}

#[test]
fn a_schema_far_past_the_nesting_ceiling_stops_instead_of_overflowing_the_stack() {
    let mut item = ints("leaf");
    for _ in 0..500 {
        item = list("item", item);
    }
    accepts(vec![item]);
}

#[test]
fn every_arrow_binary_type_is_labeled_binary() {
    for dt in [
        DataType::Binary,
        DataType::FixedSizeBinary(16),
        DataType::LargeBinary,
        DataType::BinaryView,
    ] {
        assert_eq!(UiType::from_arrow(&dt), Some(UiType::Binary), "{dt}");
    }
}
