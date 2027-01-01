mod document;
mod options;
mod rules;
mod stress;

use serde_json::Value;

const RESULT_SCHEMA: &str =
    include_str!("../../../docs/engineering/benchmark-methodology/schema-and-gates.md");
const WORKLOAD_MATRIX: &str =
    include_str!("../../../docs/engineering/benchmark-methodology/corpus-and-workloads.md");

fn example() -> Value {
    let (_, rest) = RESULT_SCHEMA
        .split_once("### Valid `benchmark-results.v1.json` example")
        .unwrap();
    let (_, rest) = rest.split_once("```json").unwrap();
    let (text, _) = rest.split_once("```").unwrap();
    serde_json::from_str(text).unwrap()
}
