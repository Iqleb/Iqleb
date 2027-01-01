use super::*;

fn a_cell_larger_than_the_budget() -> ArrayRef {
    let element = "x".repeat(64);
    let elements = MAX_NESTED_CELL_BYTES / element.len() + 4_096;
    let mut list = ListBuilder::new(StringBuilder::new());
    for _ in 0..elements {
        list.values().append_value(&element);
    }
    list.append(true);
    Arc::new(list.finish())
}

#[test]
fn a_cell_past_the_budget_is_refused_rather_than_rendered_whole() {
    let array = a_cell_larger_than_the_budget();
    let err = nested_to_json_string(&array, Path::new("input.parquet"), "payload").unwrap_err();
    assert_eq!(err.kind(), "read-failed");
    let message = err.to_string();
    assert!(message.contains("payload"), "{message}");
    assert!(message.contains("16.0 MiB"), "{message}");
}

#[test]
fn a_column_over_the_budget_still_renders_every_cell_that_fits() {
    let element = "y".repeat(1_024);
    let per_row = 1_200;
    let rows = 20;
    let mut list = ListBuilder::new(StringBuilder::new());
    for _ in 0..rows {
        for _ in 0..per_row {
            list.values().append_value(&element);
        }
        list.append(true);
    }
    let array: ArrayRef = Arc::new(list.finish());

    let expected = format!("[{}]", vec![format!("\"{element}\""); per_row].join(","));
    assert!(expected.len() < MAX_NESTED_CELL_BYTES);
    assert!(rows * expected.len() > MAX_NESTED_CELL_BYTES);

    let cells = nested_to_json_string(&array, Path::new("input.parquet"), "payload").unwrap();
    let cells = cells.as_any().downcast_ref::<StringArray>().unwrap();
    assert_eq!(cells.len(), rows);
    for row in 0..rows {
        assert_eq!(cells.value(row), expected, "row {row}");
    }
}
