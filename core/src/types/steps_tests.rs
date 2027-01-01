use super::duplicate_field_steps;
use crate::test_support::Xorshift;
use arrow::datatypes::{DataType, Field, Fields, Schema};

fn schema_fields(count: usize) -> Fields {
    let mut seed = Xorshift(3);
    let name: String = (0..count)
        .map(|_| char::from(b'a' + (seed.next() % 26) as u8))
        .collect();
    let children: Vec<Field> = (0..count)
        .map(|i| Field::new(format!("f{i}"), DataType::Int64, true))
        .collect();
    let parent = Field::new(name, DataType::Struct(children.into()), true);
    Schema::new(vec![parent]).fields().clone()
}

#[test]
fn duplicate_field_steps_grow_linearly_with_the_field_count() {
    let at_n = duplicate_field_steps(&schema_fields(500));
    let at_8n = duplicate_field_steps(&schema_fields(4000));
    assert!(at_8n <= 9 * at_n, "{at_n} then {at_8n}");
}
