use super::support::*;
use super::*;

#[test]
fn widened_columns_are_listed_in_file_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    std::fs::write(&path, late_int_columns(6, |c| SAMPLE + 5 + (5 - c) * 3)).unwrap();
    let (report, _) = run(&path, OutputFormat::Parquet, &[]);
    let notes = notes(&report);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("Read columns 'c0', 'c1', 'c2', 'c3', 'c4', 'c5' as text"),
        "{notes:?}"
    );
}

#[test]
fn columns_failing_on_one_row_are_listed_in_file_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    let mut text = String::from("d,i,j,f\n");
    for row in 0..SAMPLE + 20 {
        if row == SAMPLE + 5 {
            text.push_str("nope,nope,nope,nope\n");
        } else {
            writeln!(text, "2024-01-{:02},{row},{row},{row}.5", row % 28 + 1).unwrap();
        }
    }
    std::fs::write(&path, text).unwrap();
    let (report, _) = run(&path, OutputFormat::Jsonl, &[]);
    let notes = notes(&report);
    assert!(
        notes[0].starts_with("Read columns 'd', 'i', 'j', 'f' as text"),
        "{notes:?}"
    );
}

#[test]
fn a_late_boolean_failure_keeps_every_note_and_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    let mut text = String::from("a,b,c,d\n");
    for row in 0..SAMPLE + 60 {
        let a = if row == SAMPLE + 30 { "x" } else { "1" };
        let b = if row == SAMPLE + 20 { "maybe" } else { "true" };
        let c = if row == SAMPLE + 10 { "y" } else { "2" };
        let d = if row == SAMPLE + 40 { "z" } else { "3" };
        writeln!(text, "{a},{b},{c},{d}").unwrap();
    }
    std::fs::write(&path, text).unwrap();
    let (report, _) = run(&path, OutputFormat::Jsonl, &[]);
    let notes = notes(&report);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].starts_with("Read columns 'a', 'b', 'c', 'd' as text"),
        "{notes:?}"
    );
}

#[test]
fn a_boolean_failure_after_scanned_columns_keeps_file_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    let mut columns = vec![
        "d1".to_string(),
        "d2".into(),
        "s1".into(),
        "s2".into(),
        "bo".into(),
    ];
    columns.extend((0..7).map(|c| format!("t{c}")));
    columns.extend((0..188).map(|c| format!("f{c}")));
    let mut text = columns.join(",");
    text.push('\n');
    for row in 0..10_700usize {
        for (at, column) in columns.iter().enumerate() {
            if at > 0 {
                text.push(',');
            }
            let cell = match column.as_str() {
                "d1" if row == 10_001 => "x".to_string(),
                "d2" if row == 10_002 => "x".to_string(),
                "s1" if row == 10_003 => "x".to_string(),
                "s2" if row == 10_470 => "x".to_string(),
                "bo" if row == 10_500 => "maybe".to_string(),
                "bo" => ["false", "true"][row % 2].to_string(),
                name if name.starts_with('t') => "abc".to_string(),
                _ => row.to_string(),
            };
            text.push_str(&cell);
        }
        text.push('\n');
    }
    std::fs::write(&path, text).unwrap();
    let (report, _) = run(&path, OutputFormat::Jsonl, &[]);
    assert!(
        report.notes[0].starts_with("Read columns 'd1', 'd2', 's1', 's2', 'bo' as text"),
        "{:?}",
        report.notes
    );
}

#[test]
fn inferred_columns_are_listed_by_position_and_declared_ones_by_arrival() {
    let mut late = LateColumns::default();
    assert!(late.absorb(&rejecting(&[(2, "c", "x")]), |_| true));
    assert!(late.absorb(&rejecting(&[(1, "b", "x"), (0, "a", "x")]), |_| true));
    assert!(late.absorb(&rejecting(&[(3, "d", "x")]), |_| true));
    let csv = CsvOptions {
        column_types: vec![
            ("d".to_string(), ColumnType::Int64),
            ("b".to_string(), ColumnType::Int64),
        ],
        ..Default::default()
    };
    let notes = fallback_notes(
        (Path::new("/nonexistent/in.csv"), InputFormat::Csv),
        &csv,
        &late,
    );
    let texts: Vec<&str> = notes.iter().map(|n| n.text.as_str()).collect();
    assert!(
        texts[0].starts_with("Read columns 'a', 'c' as text"),
        "{texts:?}"
    );
    assert!(texts[1].starts_with("Read column 'b' as text"), "{texts:?}");
    assert!(texts[2].starts_with("Read column 'd' as text"), "{texts:?}");
}

#[test]
fn a_column_without_a_position_is_listed_after_positioned_ones() {
    let mut late = LateColumns::default();
    let unpositioned = IqlebError::ValueOutOfRange {
        column: "z".to_string(),
        also: Vec::new(),
        rejected: Vec::new(),
        detail: Detail::foreign("Cannot parse 'x' as an integer at line 5"),
    };
    assert!(late.absorb(&unpositioned, |_| true));
    assert!(late.absorb(&rejecting(&[(0, "a", "x")]), |_| true));
    let notes = fallback_notes(
        (Path::new("/nonexistent/in.csv"), InputFormat::Csv),
        &CsvOptions::default(),
        &late,
    );
    assert!(
        notes[0].text.starts_with("Read columns 'a', 'z' as text"),
        "{}",
        notes[0].text
    );
}
