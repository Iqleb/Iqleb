use iqleb_core::{
    convert_to_writer, ColumnType, ConvertOptions, CsvOptions, NoteKind, OutputFormat,
};

fn options(columns: &[(&str, ColumnType)]) -> ConvertOptions {
    ConvertOptions {
        to: OutputFormat::Jsonl,
        csv: CsvOptions {
            column_types: columns.iter().map(|(n, t)| (n.to_string(), *t)).collect(),
            ..Default::default()
        },
        ..Default::default()
    }
}

fn late_invalid(dir: &std::path::Path) -> std::path::PathBuf {
    let mut text = String::from("id,qty,other\n");
    for id in 0..40_000 {
        text.push_str(&format!("{id},{id},{id}\n"));
    }
    text.push_str("40000,oops,40000\n");
    let path = dir.join("late.csv");
    std::fs::write(&path, text).unwrap();
    path
}

#[test]
fn streamed_output_falls_back_to_text_for_a_late_invalid_declared_value() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_invalid(dir.path());
    let mut written = Vec::new();
    let report = convert_to_writer(
        &input,
        &options(&[("qty", ColumnType::Int64)]),
        &mut written,
        |_| {},
    )
    .unwrap();
    let text = String::from_utf8(written).unwrap();
    assert_eq!(report.rows, 40_001);
    assert!(text.starts_with("{\"id\":0,\"qty\":\"0\",\"other\":0}\n"));
    assert!(text.ends_with("{\"id\":40000,\"qty\":\"oops\",\"other\":40000}\n"));
    let fallback = report
        .note_details
        .iter()
        .find(|detail| detail.kind == NoteKind::DeclaredTypeFallback)
        .unwrap();
    assert_eq!(fallback.columns, ["qty"]);
    assert_eq!(fallback.key.as_deref(), Some("Int64"));
    assert_eq!(fallback.count, Some(40_002));
}

#[test]
fn streamed_output_without_declarations_still_stops_on_a_late_invalid_value() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_invalid(dir.path());
    let mut written = Vec::new();
    let error = convert_to_writer(&input, &options(&[]), &mut written, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "value-out-of-range");
}

#[test]
fn streamed_output_refuses_an_unknown_declared_column_before_writing() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_invalid(dir.path());
    let mut written = Vec::new();
    let error = convert_to_writer(
        &input,
        &options(&[("nope", ColumnType::Text)]),
        &mut written,
        |_| {},
    )
    .unwrap_err();
    assert!(error.to_string().contains("'nope'"), "{error}");
    assert!(written.is_empty());
}

#[test]
fn streamed_output_does_not_rescue_an_undeclared_column() {
    let dir = tempfile::tempdir().unwrap();
    let input = late_invalid(dir.path());
    let mut written = Vec::new();
    let error = convert_to_writer(
        &input,
        &options(&[("id", ColumnType::Int64)]),
        &mut written,
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "value-out-of-range");
}

#[test]
fn streamed_output_falls_back_every_declared_column_with_a_late_invalid_value() {
    let dir = tempfile::tempdir().unwrap();
    let mut text = String::from("a,b,c\n");
    for row in 0..40_000 {
        let a = if row == 20_000 {
            "oops".to_string()
        } else {
            row.to_string()
        };
        let b = if row == 30_000 {
            "oops".to_string()
        } else {
            row.to_string()
        };
        text.push_str(&format!("{a},{b},{row}\n"));
    }
    let input = dir.path().join("two.csv");
    std::fs::write(&input, text).unwrap();
    let mut written = Vec::new();
    let report = convert_to_writer(
        &input,
        &options(&[("a", ColumnType::Int64), ("b", ColumnType::Int64)]),
        &mut written,
        |_| {},
    )
    .unwrap();
    let text = String::from_utf8(written).unwrap();
    assert_eq!(report.rows, 40_000);
    assert!(text.starts_with("{\"a\":\"0\",\"b\":\"0\",\"c\":0}\n"));
    let fallbacks: Vec<_> = report
        .note_details
        .iter()
        .filter(|detail| detail.kind == NoteKind::DeclaredTypeFallback)
        .flat_map(|detail| detail.columns.clone())
        .collect();
    assert_eq!(fallbacks, ["a", "b"]);
}
