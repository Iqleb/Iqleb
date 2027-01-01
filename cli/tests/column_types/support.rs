use crate::common::inspect_json;
pub(super) use crate::common::run_args as run;
use std::path::Path;

pub(super) const LEADING_ZEROS: &str = "id,qty\n001,9007199254740993\n002,2\n";
pub(super) const INVALID_VALUE: &str = "id,qty\n001,x\n002,2\n";

pub(super) fn arrow_types(parquet: &Path) -> Vec<String> {
    inspect_json(parquet)["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["arrowType"].as_str().unwrap().to_string())
        .collect()
}
