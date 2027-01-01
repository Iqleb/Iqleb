use super::support::*;
use super::*;

#[test]
fn a_null_and_a_present_value_with_no_content_differ() {
    use arrow::array::StructArray;
    let present = StructArray::new_empty_fields(2, None);
    let one_null = StructArray::new_empty_fields(2, Some(vec![false, true].into()));
    let difference = super::first_difference(
        &digest_of(Arc::new(present), true),
        &digest_of(Arc::new(one_null), true),
    );
    assert!(difference.is_some_and(|m| m.contains("row 1")));
}

#[test]
fn nan_payloads_compare_equal_for_every_float_width() {
    use arrow::array::{Float16Array, Float32Array};
    use arrow::datatypes::Float16Type;
    type F16 = <Float16Type as arrow::array::ArrowPrimitiveType>::Native;
    let quiet = Float32Array::from(vec![f32::NAN]);
    let other = Float32Array::from(vec![f32::from_bits(0x7FC0_0001)]);
    assert!(!differs(Arc::new(quiet), Arc::new(other)));
    let quiet = Float16Array::from(vec![F16::NAN]);
    let other = Float16Array::from(vec![F16::from_bits(0x7E01)]);
    assert!(!differs(Arc::new(quiet), Arc::new(other)));
}

#[test]
fn binary_values_differing_only_in_trailing_zero_bytes_differ() {
    use arrow::array::BinaryArray;
    let plain = BinaryArray::from_vec(vec![b"a"]);
    let padded = BinaryArray::from_vec(vec![b"a\0"]);
    assert!(differs(Arc::new(plain), Arc::new(padded)));
}
