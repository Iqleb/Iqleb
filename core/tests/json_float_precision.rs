#[path = "json_float_precision/nested_integers.rs"]
mod nested_integers;
#[path = "json_float_precision/overflow.rs"]
mod overflow;
#[path = "json_float_precision/significant_digits.rs"]
mod significant_digits;
#[path = "json_float_precision/support.rs"]
mod support;
#[path = "json_float_precision/text_columns.rs"]
mod text_columns;
#[path = "json_float_precision/underflow.rs"]
mod underflow;
#[path = "json_float_precision/unsafe_integers.rs"]
mod unsafe_integers;

use support::*;

#[test]
#[ignore = "runs only as the forced-parallel child of the parent test"]
fn forced_parallel_child_keeps_negative_nested_integers() {
    let input = std::path::PathBuf::from(std::env::var(PARALLEL_INPUT).unwrap());
    let wanted: Vec<serde_json::Value> = std::fs::read_to_string(&input)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_nested_exact(&input, &wanted);
    assert_leaves(&input, "l", arrow::datatypes::DataType::Int64);
    assert_leaves(&input, "o", arrow::datatypes::DataType::Int64);
}
