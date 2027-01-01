use super::estimate::estimate_value_bytes;
use super::render::scaled_decimal;
use super::temporal::format_time;
use apache_avro::types::Value;

#[test]
fn decimal_scale_is_rendered_without_precision_loss() {
    assert_eq!(scaled_decimal("12345", 2).unwrap(), "123.45");
    assert_eq!(scaled_decimal("7", 3).unwrap(), "0.007");
    assert_eq!(scaled_decimal("-7", 3).unwrap(), "-0.007");
    assert_eq!(scaled_decimal("42", 0).unwrap(), "42");
}

#[test]
fn time_values_render_in_their_declared_precision() {
    assert_eq!(format_time(3_723_004, 1_000).unwrap(), "01:02:03.004");
    assert_eq!(
        format_time(3_723_000_004, 1_000_000).unwrap(),
        "01:02:03.000004"
    );
}

#[test]
fn one_record_cannot_bypass_the_batch_budget() {
    let value = Value::Record(vec![
        ("a".into(), Value::String("1234".into())),
        ("b".into(), Value::String("5678".into())),
    ]);
    assert!(estimate_value_bytes(&value, 0) > 8);
}
