use super::support::*;
use super::*;

#[test]
fn rejected_markers_belong_to_the_first_column_each_row_widens() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    let mut text = String::from("f,i,g\n");
    for row in 0..SAMPLE + 40 {
        let f = match row {
            r if r == SAMPLE + 5 => "NA".to_string(),
            r if r == SAMPLE + 15 => "N/A".to_string(),
            r => format!("{r}.5"),
        };
        let i = if row == SAMPLE + 15 {
            "x".to_string()
        } else {
            row.to_string()
        };
        let g = if row == SAMPLE + 25 {
            "NULL".to_string()
        } else {
            format!("{row}.25")
        };
        writeln!(text, "{f},{i},{g}").unwrap();
    }
    std::fs::write(&path, text).unwrap();
    let (report, _) = run(&path, OutputFormat::Jsonl, &[]);
    assert_eq!(
        report.notes,
        ["Read columns 'f', 'i', 'g' as text — a value past the 10000-row inference sample didn't match the type inferred from it. Missing-value markers among the rejected values: 'NA' in column 'f', 'NULL' in column 'g'. Iqleb keeps markers as text instead of reading them as null; to get a typed column, empty those cells or remove the markers in the program that wrote the file."]
    );
}

fn out_of_range(column: &str, also: &[&str], value: &str, line: u64) -> IqlebError {
    IqlebError::ValueOutOfRange {
        column: column.to_string(),
        also: also.iter().map(|name| name.to_string()).collect(),
        rejected: vec![cell(0, column, value)],
        detail: Detail::foreign(format!(
            "Cannot parse '{value}' as an integer at line {line}"
        )),
    }
}

#[test]
fn a_column_is_absorbed_once() {
    let mut late = LateColumns::default();
    assert!(late.absorb(&out_of_range("a", &["b"], "NA", 5), |_| true));
    assert!(!late.absorb(&out_of_range("b", &["a"], "NA", 9), |_| true));
    assert!(late.absorb(&out_of_range("a", &["c"], "x", 11), |_| true));
    assert_eq!(late.forced, ["a", "b", "c"]);
    assert_eq!(
        late.lines,
        [("a".into(), 5), ("b".into(), 5), ("c".into(), 11)]
    );
    assert_eq!(late.markers, [("a".to_string(), "NA".to_string())]);
}

#[test]
fn only_kept_columns_are_absorbed() {
    let mut late = LateColumns::default();
    assert!(late.absorb(&out_of_range("a", &["b"], "x", 5), |name| name != "a"));
    assert!(!late.absorb(&out_of_range("a", &[], "x", 7), |name| name != "a"));
    assert_eq!(late.forced, ["b"]);
}

#[test]
fn scanned_markers_and_columns_do_not_repeat_across_rows_and_batches() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    let mut text = String::from("z1,z2,f,i,g,j\n");
    for row in 0..SAMPLE + 12_000 {
        let at = |offset: usize| row == SAMPLE + offset;
        let whole = |offset: usize, late: &str| {
            if at(offset) {
                late.to_string()
            } else {
                row.to_string()
            }
        };
        let (z1, z2) = (whole(1, "x"), whole(2, "x"));
        let (i, j) = (whole(9_000, "x"), whole(3_010, "y"));
        let f = match row {
            r if r == SAMPLE + 100 => "NA".to_string(),
            r if r == SAMPLE + 9_000 => "N/A".to_string(),
            r => format!("{r}.5"),
        };
        let g = match row {
            r if r == SAMPLE + 3_000 => "NA".to_string(),
            r if r == SAMPLE + 3_010 => "NULL".to_string(),
            r => format!("{r}.25"),
        };
        writeln!(text, "{z1},{z2},{f},{i},{g},{j}").unwrap();
    }
    std::fs::write(&path, text).unwrap();
    let (report, _) = run(&path, OutputFormat::Jsonl, &[]);
    assert_eq!(
        report.notes,
        ["Read columns 'z1', 'z2', 'f', 'i', 'g', 'j' as text — a value past the 10000-row inference sample didn't match the type inferred from it. Missing-value markers among the rejected values: 'NA' in column 'f', 'NA' in column 'g'. Iqleb keeps markers as text instead of reading them as null; to get a typed column, empty those cells or remove the markers in the program that wrote the file."]
    );
}

#[test]
fn markers_are_kept_only_for_fresh_kept_columns() {
    let mut late = LateColumns::default();
    assert!(late.absorb(&rejecting(&[(0, "a", "NA"), (1, "b", "NA")]), |c| c != "a"));
    assert_eq!(late.markers, [("b".to_string(), "NA".to_string())]);
    assert!(late.absorb(&rejecting(&[(1, "b", "null"), (2, "c", "x")]), |_| true));
    assert_eq!(late.markers, [("b".to_string(), "NA".to_string())]);
}
