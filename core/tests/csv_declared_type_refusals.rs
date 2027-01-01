use crate::common::error_fields::tag;
use iqleb_core::{convert, ColumnType, ConvertOptions, CsvOptions, OutputFormat};

fn tag_of(columns: &[(&str, ColumnType)]) -> (String, Option<String>) {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.csv");
    std::fs::write(&input, "a,b\n1,2\n").unwrap();
    let options = ConvertOptions {
        to: OutputFormat::Parquet,
        csv: CsvOptions {
            column_types: columns.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
            ..Default::default()
        },
        ..Default::default()
    };
    let error = convert(&input, &dir.path().join("o.parquet"), &options, |_| {})
        .expect_err("must be refused");
    (error.to_string(), tag(&error))
}

#[test]
fn a_declared_type_for_a_missing_column_is_tagged_as_ours() {
    let (text, tag) = tag_of(&[("zzz", ColumnType::Int64)]);
    assert!(
        text.contains("which is not a column of this file"),
        "{text}"
    );
    assert_eq!(tag.as_deref(), Some("csv-option-refused"), "{text}");
}

#[test]
fn a_column_declared_twice_is_tagged_as_ours() {
    let (text, tag) = tag_of(&[("a", ColumnType::Int64), ("a", ColumnType::Text)]);
    assert!(text.contains("more than once"), "{text}");
    assert_eq!(tag.as_deref(), Some("csv-option-refused"), "{text}");
}
