use super::support::*;
use super::*;

#[test]
fn declared_fallbacks_report_the_first_failing_line_of_each_column() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    let mut text = String::from("a,b,c\n");
    for row in 0..40 {
        let a = if row == 30 { "x" } else { "1" };
        let b = if row == 10 || row == 35 { "y" } else { "2" };
        let c = if row == 20 { "z" } else { "3" };
        writeln!(text, "{a},{b},{c}").unwrap();
    }
    std::fs::write(&path, text).unwrap();
    let types: Vec<(String, ColumnType)> = ["c", "a", "b"]
        .iter()
        .map(|n| (n.to_string(), ColumnType::Int64))
        .collect();
    let (file_report, _) = run(&path, OutputFormat::Jsonl, &types);
    let (stream_report, _) = stream(&path, &types);
    let expected = [
        "Read column 'b' as text — it was declared Int64, but a value at line 12 does not fit that type, so every value of the column is kept as the text in the file.",
        "Read column 'c' as text — it was declared Int64, but a value at line 22 does not fit that type, so every value of the column is kept as the text in the file.",
        "Read column 'a' as text — it was declared Int64, but a value at line 32 does not fit that type, so every value of the column is kept as the text in the file.",
    ];
    assert_eq!(notes(&file_report), expected);
    assert_eq!(notes(&stream_report), expected);
}

#[test]
fn declared_fallback_lines_fall_back_to_the_record_when_the_file_cannot_be_rescanned() {
    let csv = CsvOptions {
        column_types: vec![("a".to_string(), ColumnType::Int64)],
        ..Default::default()
    };
    let late = LateColumns {
        forced: vec!["a".to_string()],
        lines: vec![("a".to_string(), 7)],
        ..Default::default()
    };
    let notes = fallback_notes(
        (Path::new("/nonexistent/in.csv"), InputFormat::Csv),
        &csv,
        &late,
    );
    assert_eq!(notes.len(), 1);
    assert!(
        notes[0].text.contains("a value at line 7 does not fit"),
        "{}",
        notes[0].text
    );
}
