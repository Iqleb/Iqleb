use arrow::datatypes::{DataType, Field, Schema};
use std::path::Path;

use super::split_column::find_split_column;

fn find(names: &[&str], column: &str) -> Result<usize, String> {
    let fields: Vec<Field> = names
        .iter()
        .map(|name| Field::new(*name, DataType::Utf8, true))
        .collect();
    find_split_column(&Schema::new(fields), column, Path::new("in.csv")).map_err(|error| {
        assert_eq!(error.kind(), "read-failed");
        error.to_string()
    })
}

#[test]
fn a_column_is_a_name_first_and_an_index_second() {
    let names = ["id", "2", "City"];
    assert_eq!(find(&names, "City"), Ok(2));
    assert_eq!(find(&names, "2"), Ok(1));
    assert_eq!(find(&names, "0"), Ok(0));
    for missing in ["3", "+1", "-1", "", "99999999999999999999999"] {
        assert!(find(&names, missing).is_err(), "{missing:?}");
    }
}

#[test]
fn a_missing_column_suggests_a_close_name() {
    let names = ["id", "City ", "amount", "Date"];
    for wanted in ["city", "City", "Citty", "Ctiy"] {
        let message = find(&names, wanted).unwrap_err();
        assert!(message.contains("Did you mean 'City '?"), "{message}");
        assert!(
            message.contains("table: 'id', 'City ', 'amount', …"),
            "{message}"
        );
    }
    for wanted in ["branch", "ab", "date of sale"] {
        let message = find(&names, wanted).unwrap_err();
        assert!(!message.contains("Did you mean"), "{message}");
    }
    let long = "x".repeat(5_000);
    assert!(find(&[&long], "x").unwrap_err().len() < 300);
}
