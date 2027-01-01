use iqleb_core::{Detail, IqlebError, RejectedCell};

fn rejected_cells(error: &IqlebError) -> &[RejectedCell] {
    match error {
        IqlebError::ValueOutOfRange { rejected, .. } => rejected,
        _ => &[],
    }
}

#[test]
fn a_caller_can_name_the_rejected_cells_of_a_value_that_does_not_fit() {
    let error = IqlebError::ValueOutOfRange {
        column: "age".to_string(),
        also: Vec::new(),
        rejected: vec![RejectedCell {
            position: 3,
            column: "age".to_string(),
            value: "old".to_string(),
        }],
        detail: Detail::None,
    };
    let cells = rejected_cells(&error);
    assert_eq!(cells.len(), 1);
    assert_eq!(
        (
            cells[0].position,
            cells[0].column.as_str(),
            cells[0].value.as_str()
        ),
        (3, "age", "old")
    );
    assert!(IqlebError::KINDS.contains(&error.kind()));
}
