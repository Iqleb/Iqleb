use crate::common::{run_on_last, write_file};
use serde_json::Value;

fn notes_for(rows: usize) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let mut csv = String::from("amount\n0.5\n");
    csv.push_str(&"99999999999999.99\n".repeat(rows));
    let input = write_file(dir.path(), "a.csv", &csv);
    let result = run_on_last(
        &["convert", "--to", "tsv", "--overwrite", "--json"],
        &input,
        &["--output"],
        dir.path().join("out.tsv"),
    );
    assert!(result.status.success());
    let json: Value = serde_json::from_slice(&result.stdout).unwrap();
    json["results"][0]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|note| note.contains("a float64 column"))
        .map(str::to_string)
        .collect()
}

const REASON: &str = "a float64 column holds only about 15 significant digits.";

#[test]
fn one_rounded_cell_reads_one_decimal() {
    assert_eq!(
        notes_for(1),
        vec![format!(
            "Rounded 1 decimal to the nearest double-precision number in 'amount' (1) \u{2014} {REASON}"
        )]
    );
}

#[test]
fn a_thousand_rounded_cells_read_grouped_decimals() {
    assert_eq!(
        notes_for(1000),
        vec![format!(
            "Rounded 1,000 decimals to the nearest double-precision number in 'amount' (1,000) \u{2014} {REASON}"
        )]
    );
}
