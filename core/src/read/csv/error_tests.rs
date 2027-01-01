use arrow::datatypes::{DataType, Field, Schema};

use super::errors::{also_failing, parse_error_column};

#[test]
fn parse_error_column_maps_the_arrow_index_to_a_name() {
    let names = vec!["id".to_string(), "val".to_string()];
    let message = "Parser error: Error while parsing value 'oops' as type 'Int64' \
                   for column 1 at line 10001. Row data: '[10000,oops]'";
    assert_eq!(parse_error_column(message, &names).as_deref(), Some("val"));
}

#[test]
fn parse_error_column_ignores_non_parse_errors() {
    let names = vec!["a".to_string(), "b".to_string()];
    let ragged = "Csv error: incorrect number of fields for line 42, expected 2 got 4";
    assert_eq!(parse_error_column(ragged, &names), None);
    let bad_index = "Error while parsing value 'x' as type 'Int64' for column 9 at line 3.";
    assert_eq!(parse_error_column(bad_index, &names), None);
}

#[test]
fn also_failing_names_the_other_typed_columns_the_row_breaks() {
    let schema = Schema::new(vec![
        Field::new("a", DataType::Int64, true),
        Field::new("d", DataType::Date32, true),
        Field::new("b", DataType::Boolean, true),
        Field::new("s", DataType::Utf8, true),
        Field::new("f", DataType::Float64, true),
    ]);
    let failing = "Parser error: Error while parsing value 'NA' as type 'Int64' \
                   for column 0 at line 7. Row data: '[NA,NA,NA,NA,]'";
    assert_eq!(also_failing(failing, &schema, "a"), ["b", "d"]);
    let holding_commas = "Parser error: Error while parsing value 'NA' as type 'Int64' \
                          for column 0 at line 7. Row data: '[NA,NA,NA,x,y,NA]'";
    assert!(also_failing(holding_commas, &schema, "a").is_empty());
}

#[test]
fn also_failing_names_a_zero_padded_integer_column() {
    let schema = Schema::new(vec![
        Field::new("zip", DataType::Int64, true),
        Field::new("ratio", DataType::Float64, true),
    ]);
    let failing = "Parser error: Error while parsing value 'n/a' as type 'Float64' for column 1 at line 7. Row data: '[02134,n/a]'";
    assert_eq!(also_failing(failing, &schema, "ratio"), ["zip"]);
}
