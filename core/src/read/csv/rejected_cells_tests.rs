use super::read_error;
use arrow::datatypes::{DataType, Field, Schema};
use arrow::error::ArrowError;
use std::path::Path;

fn schema() -> Schema {
    Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("d", DataType::Date32, true),
        Field::new("b", DataType::Boolean, true),
        Field::new("s", DataType::Utf8, true),
        Field::new("f", DataType::Float64, true),
    ])
}

fn cells(message: &str) -> Vec<(usize, String, String)> {
    let error = read_error(
        Path::new("in.csv"),
        &schema(),
        0,
        ArrowError::ParseError(message.to_string()),
    );
    error
        .rejected_cells()
        .iter()
        .map(|c| (c.position, c.column.clone(), c.value.clone()))
        .collect()
}

#[test]
fn a_parse_error_reports_every_rejected_cell_of_the_row_in_file_order() {
    let message = "Error while parsing value 'NA' as type 'Int64' for column 0 at line 7. Row data: '[NA,NA,NA,NA,]'";
    let owned = |p: usize, c: &str, v: &str| (p, c.to_string(), v.to_string());
    assert_eq!(
        cells(message),
        [
            owned(0, "a", "NA"),
            owned(1, "d", "NA"),
            owned(2, "b", "NA")
        ]
    );
}

#[test]
fn a_parse_error_names_the_primary_cell_when_the_row_cannot_be_split() {
    let message = "Error while parsing value 'NA' as type 'Int64' for column 0 at line 7. Row data: '[NA,\"x,y\",NA,NA,]'";
    assert_eq!(cells(message), [(0, "a".to_string(), "NA".to_string())]);
}
