use super::support::*;
use super::*;

#[test]
fn late_failing_columns_cost_a_constant_number_of_passes() {
    let dir = tempfile::tempdir().unwrap();
    let mut passes = Vec::new();
    for columns in [6, 24] {
        let path = dir.path().join(format!("in{columns}.csv"));
        std::fs::write(&path, late_int_columns(columns, |c| SAMPLE + 5 + c * 3)).unwrap();
        let (report, opens) = run(&path, OutputFormat::Parquet, &[]);
        assert_eq!(report.notes.len(), 1);
        passes.push(opens);
    }
    assert!(passes[1] <= 4, "{passes:?}");
    assert_eq!(passes[0], passes[1], "{passes:?}");
}

#[test]
fn late_failing_columns_in_one_row_cost_a_constant_number_of_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    std::fs::write(&path, late_int_columns(24, |_| SAMPLE + 7)).unwrap();
    let (_, opens) = run(&path, OutputFormat::Jsonl, &[]);
    assert!(opens <= 2, "{opens}");
}

#[test]
fn declared_type_lookups_grow_linearly_with_declared_columns() {
    let dir = tempfile::tempdir().unwrap();
    let mut probes = Vec::new();
    for columns in [100usize, 400] {
        let path = dir.path().join(format!("in{columns}.csv"));
        let names: Vec<String> = (0..columns).map(|c| format!("c{c}")).collect();
        let mut text = names.join(",");
        text.push('\n');
        for _ in 0..3 {
            text.push_str(&vec!["1"; columns].join(","));
            text.push('\n');
        }
        text.push_str(&vec!["bad"; columns].join(","));
        text.push('\n');
        std::fs::write(&path, text).unwrap();
        let types: Vec<(String, ColumnType)> =
            names.into_iter().map(|n| (n, ColumnType::Int64)).collect();
        NAME_PROBES.set(0);
        let (report, _) = stream(&path, &types);
        assert_eq!(report.notes.len(), columns);
        probes.push(NAME_PROBES.get());
    }
    assert!(probes[1] <= 24 * 400, "{probes:?}");
    assert!(probes[1] <= 5 * probes[0], "{probes:?}");
}

#[test]
fn one_late_failing_column_costs_two_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    std::fs::write(
        &path,
        late_int_columns(3, |c| if c == 1 { SAMPLE + 9 } else { usize::MAX }),
    )
    .unwrap();
    let (report, opens) = run(&path, OutputFormat::Jsonl, &[]);
    assert_eq!(report.notes.len(), 1);
    assert_eq!(opens, 2);
}

#[test]
fn late_failing_columns_in_a_parallel_eligible_file_cost_a_constant_number_of_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.csv");
    let columns = 6;
    let mut text = String::from("c0,c1,c2,c3,c4,c5\n");
    for row in 0..210_000usize {
        for column in 0..columns {
            if column > 0 {
                text.push(',');
            }
            if row == 150_000 + column * 1000 {
                text.push_str("n/a");
            } else {
                write!(text, "{}", row * 7 + column).unwrap();
            }
        }
        text.push('\n');
    }
    assert!(text.len() > 8 * 1024 * 1024);
    std::fs::write(&path, text).unwrap();
    let (report, opens) = run(&path, OutputFormat::Jsonl, &[]);
    assert_eq!(report.notes.len(), 1);
    assert!(opens <= 4, "{opens}");
}

#[test]
fn declared_late_failures_on_the_stream_route_cost_a_constant_number_of_passes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    std::fs::write(&path, late_int_columns(8, |c| SAMPLE + 5 + c * 3)).unwrap();
    let types: Vec<(String, ColumnType)> = (0..8)
        .map(|c| (format!("c{c}"), ColumnType::Int64))
        .collect();
    OPENS.set(0);
    let (report, _) = stream(&path, &types);
    assert_eq!(report.notes.len(), 8);
    assert!(OPENS.get() <= 5, "{}", OPENS.get());
}

#[test]
fn an_undeclared_late_failure_still_stops_the_stream_route() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.csv");
    std::fs::write(
        &path,
        late_int_columns(4, |c| {
            if c == 3 {
                SAMPLE + 40
            } else {
                SAMPLE + 5 + c * 3
            }
        }),
    )
    .unwrap();
    let types: Vec<(String, ColumnType)> = (0..3)
        .map(|c| (format!("c{c}"), ColumnType::Int64))
        .collect();
    let mut options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    options.csv.column_types = types;
    let error = convert_to_writer(&path, &options, Vec::new(), |_| {}).unwrap_err();
    assert!(error.to_string().contains("c3"), "{error}");
}
