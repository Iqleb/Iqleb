use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/arrow-required-nested")
        .join(format!("{name}.arrow"))
}

fn jsonl_of(name: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    convert(&fixture(name), &output, &options, |_| {}).unwrap();
    std::fs::read_to_string(output).unwrap()
}

#[test]
fn a_null_under_a_grandparent_null_is_covered_when_the_parent_has_its_own_validity() {
    assert_eq!(
        jsonl_of("child_null_under_partly_masked_parent").trim_end(),
        "{\"c\":{\"s\":null}}\n{\"c\":null}"
    );
}

#[test]
fn a_large_list_element_with_a_masked_required_child_converts() {
    assert_eq!(
        jsonl_of("large_list_child_null_under_null_element").trim_end(),
        "{\"c\":[{\"a\":{\"b\":5}},null]}"
    );
}

#[test]
fn a_grandparent_null_reaches_every_slot_of_a_fixed_size_list() {
    assert_eq!(
        jsonl_of("child_null_under_null_struct_in_fixed_size_list").trim_end(),
        "{\"c\":{\"f\":[1,2]}}\n{\"c\":null}"
    );
}

#[test]
fn siblings_of_different_nullability_keep_their_own_nulls_in_either_order() {
    assert_eq!(
        jsonl_of("two_children_under_null_struct_nullable_then_required").trim_end(),
        "{\"c\":{\"s\":{\"a\":null,\"b\":\"x\"}}}\n{\"c\":null}"
    );
    assert_eq!(
        jsonl_of("two_children_under_null_struct_required_then_nullable").trim_end(),
        "{\"c\":{\"s\":{\"b\":\"x\",\"a\":null}}}\n{\"c\":null}"
    );
}

#[test]
fn a_required_map_under_a_null_struct_converts() {
    assert_eq!(
        jsonl_of("required_map_under_null_struct").trim_end(),
        "{\"c\":{\"s\":{\"m\":{\"k\":7}}}}\n{\"c\":null}"
    );
}

#[test]
fn a_map_value_with_a_masked_required_child_converts() {
    assert_eq!(
        jsonl_of("map_value_child_null_under_null_value").trim_end(),
        "{\"c\":{\"k\":{\"a\":{\"b\":5}},\"l\":null}}"
    );
}
