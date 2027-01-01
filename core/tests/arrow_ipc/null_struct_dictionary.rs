use super::support::*;
use crate::common;
use common::{convert_to, inspect};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::Path;

fn stage_null_struct_dictionary(dir: &Path, name: &str) -> std::path::PathBuf {
    let staged = dir.join(name);
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/arrow-null-struct-dictionary")
            .join(name),
        &staged,
    )
    .expect("copy fixture");
    staged
}

#[test]
fn a_dictionary_field_under_only_null_structs_converts_as_nulls() {
    let dir = tempfile::tempdir().unwrap();
    for (name, rows) in [
        ("null_struct_dict.arrow", 1),
        ("null_struct_dict_row2.arrow", 2),
        ("list_null_struct_dict.arrow", 1),
    ] {
        let input = stage_null_struct_dictionary(dir.path(), name);
        assert_eq!(inspect(&input).row_count, Some(rows), "{name}");
        let cells = jsonl_cells(&input, "c");
        assert_eq!(cells.len(), rows as usize, "{name}");
        let expected = if name.starts_with("list") {
            serde_json::json!("[null]")
        } else {
            serde_json::Value::Null
        };
        assert!(cells.iter().all(|cell| *cell == expected), "{name}");
        let csv = std::fs::read_to_string(convert_to(&input, OutputFormat::Csv)).unwrap();
        assert_eq!(csv.lines().count(), rows as usize + 1, "{name}");
        assert_eq!(
            parquet_rows(&convert_to(&input, OutputFormat::Parquet)),
            rows as i64,
            "{name}"
        );
    }
}

#[test]
fn a_dictionary_field_mixing_null_structs_and_values_keeps_its_values() {
    let dir = tempfile::tempdir().unwrap();
    let input = stage_null_struct_dictionary(dir.path(), "mixed_struct_dict.arrow");
    assert_eq!(
        jsonl_cells(&input, "c"),
        vec![
            serde_json::Value::Null,
            serde_json::json!("{\"f\":\"a\"}"),
            serde_json::Value::Null,
            serde_json::json!("{\"f\":\"b\"}"),
        ]
    );
}

#[test]
fn a_dictionary_key_out_of_range_under_a_valid_struct_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let input = stage_null_struct_dictionary(dir.path(), "bad_key_non_null_struct.arrow");
    let output = input.with_extension("csv");
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert!(
        error
            .to_string()
            .ends_with("the data of a column in the Arrow IPC file is inconsistent"),
        "{error}"
    );
    assert_eq!(error.kind(), "invalid-data");
}
