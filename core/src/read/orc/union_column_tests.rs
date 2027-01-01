use super::*;
use arrow::datatypes::{DataType, Field, UnionFields, UnionMode};

#[test]
fn a_union_column_is_named_without_the_arrow_type_dump() {
    let branches = UnionFields::try_new(
        vec![0, 1],
        vec![
            Field::new("_union_0", DataType::Int32, true),
            Field::new("_union_1", DataType::Utf8, true),
        ],
    )
    .unwrap();
    let field = Field::new("u", DataType::Union(branches, UnionMode::Sparse), true);
    let error = plan_orc_field(&field).err().expect("a union is refused");
    assert_eq!(error.kind(), "unsupported-arrow-column");
    assert_eq!(
        error.to_string(),
        "Column 'u' uses an Arrow type (a union) that Iqleb can't convert yet."
    );
}
