use arrow::datatypes::{DataType, Field};

use super::*;

fn labelled(columns: usize) -> Schema {
    let text = || HashMap::from([("key".to_owned(), "v".repeat(97))]);
    let inner = Field::new("item", DataType::Int8, true).with_metadata(text());
    Schema::new(
        (0..columns)
            .map(|index| {
                Field::new_list(format!("c{index}"), inner.clone(), true).with_metadata(text())
            })
            .collect::<Vec<_>>(),
    )
}

#[test]
fn the_text_of_every_column_is_charged_for_each_copy() {
    assert_eq!(held_bytes(&labelled(10)), 10 * 200 * COPIES);
    assert_eq!(held_bytes(&labelled(80)), 80 * 200 * COPIES);
}

#[test]
fn text_past_the_limit_is_refused() {
    let schema = labelled(10);
    let bytes = held_bytes(&schema);
    let path = Path::new("a.parquet");
    assert!(admit(&schema, path, bytes).is_ok());
    assert!(matches!(
        admit(&schema, path, bytes - 1),
        Err(IqlebError::NeedsMemory { .. })
    ));
}
