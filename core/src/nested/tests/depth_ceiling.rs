use super::support::*;
use super::*;

fn unwrap_singleton_arrays(mut value: &Value, levels: u32) -> &Value {
    for level in 0..levels {
        let arr = value
            .as_array()
            .unwrap_or_else(|| panic!("level {level}: expected a JSON array, got {value:?}"));
        assert_eq!(
            arr.len(),
            1,
            "level {level}: expected the single nested element"
        );
        value = &arr[0];
    }
    value
}

#[test]
fn a_value_at_the_render_ceiling_still_renders_every_level_faithfully() {
    let array = nested_list_array_at_depth(MAX_NESTED_DEPTH);
    let value =
        array_value_to_json(array.as_ref(), 0, Path::new("input.arrow"), "payload").unwrap();
    let innermost = unwrap_singleton_arrays(&value, MAX_NESTED_DEPTH);
    assert_eq!(
        *innermost,
        serde_json::json!(1),
        "nesting at exactly the ceiling must not lose the innermost scalar"
    );
}

#[test]
fn a_value_past_the_measured_crash_floor_degrades_to_null_instead_of_overflowing_the_stack() {
    let array = nested_list_array_at_depth(500);
    let value =
        array_value_to_json(array.as_ref(), 0, Path::new("input.arrow"), "payload").unwrap();
    let past_ceiling = unwrap_singleton_arrays(&value, MAX_NESTED_DEPTH);
    assert_eq!(
        *past_ceiling,
        Value::Null,
        "past MAX_NESTED_DEPTH the recursion must stop and degrade to null, not keep \
         recursing toward the real 500-level depth"
    );
}
