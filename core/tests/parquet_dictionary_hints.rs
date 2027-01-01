use crate::common;
use crate::common::parquet_footer::parquet_bytes;

use arrow::array::{ArrayRef, DictionaryArray, RecordBatch, TimestampMicrosecondArray};
use arrow::datatypes::{DataType, Field, Int8Type, Schema, TimeUnit};
use iqleb_core::{inspect, OutputFormat};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/parquet-dictionary")
        .join(format!("{name}.parquet"))
}

fn csv_of(input: &Path) -> String {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join(input.file_name().unwrap());
    std::fs::copy(input, &copy).unwrap();
    std::fs::read_to_string(common::convert_to(&copy, OutputFormat::Csv)).unwrap()
}

#[test]
fn categorical_boolean_fixed_size_binary_and_decimal_match_their_controls() {
    for name in ["active", "device", "price"] {
        let control = csv_of(&fixture(&format!("{name}_no_arrow_schema")));
        assert_eq!(csv_of(&fixture(name)), control, "{name}");
        assert_eq!(inspect(&fixture(name), None).unwrap().row_count, Some(4));
    }
}

#[test]
fn categorical_variants_convert_to_their_values() {
    for (name, expected) in [
        (
            "struct_flag",
            "struct_flag\n\"{\"\"flag\"\":true}\"\n\"{\"\"flag\"\":false}\"\n",
        ),
        ("list_flag", "list_flag\n[true]\n[false]\n"),
        ("dec256", "dec256\n1.10\n2.20\n"),
        ("fsb4", "fsb4\nbase64:YWJjZA==\nbase64:ZWZnaA==\n"),
    ] {
        assert_eq!(csv_of(&fixture(name)), expected, "{name}");
        assert_eq!(inspect(&fixture(name), None).unwrap().row_count, Some(2));
    }
}

fn write_zoned(path: &Path, with_category: bool) {
    let when = DataType::Timestamp(TimeUnit::Microsecond, Some("+02:00".into()));
    let mut fields = vec![Field::new("when", when, true)];
    let times = TimestampMicrosecondArray::from(vec![0_i64]).with_timezone("+02:00");
    let mut columns = vec![Arc::new(times) as ArrayRef];
    if with_category {
        let category = DataType::Dictionary(Box::new(DataType::Int8), Box::new(DataType::Utf8));
        fields.push(Field::new("kind", category, true));
        let kinds: DictionaryArray<Int8Type> = vec!["a"].into_iter().collect();
        columns.push(Arc::new(kinds) as ArrayRef);
    }
    let schema = Arc::new(Schema::new(fields));
    let batch = RecordBatch::try_new(schema, columns).unwrap();
    std::fs::write(path, parquet_bytes(&batch, None)).unwrap();
}

#[test]
fn stored_time_zone_is_still_applied_beside_a_dictionary_column() {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.parquet");
    let categorical = dir.path().join("categorical.parquet");
    write_zoned(&plain, false);
    write_zoned(&categorical, true);
    let notes = |path: &Path| inspect(path, None).unwrap().notes.join("\n");
    assert!(notes(&plain).contains("tz=+02:00"), "{}", notes(&plain));
    assert!(
        notes(&categorical).contains("tz=+02:00"),
        "{}",
        notes(&categorical)
    );
    let csv = csv_of(&categorical);
    assert!(csv.starts_with("when,kind\n"), "{csv}");
    assert_eq!(
        csv.lines().nth(1).unwrap().split(',').next(),
        csv_of(&plain).lines().nth(1)
    );
}
