#[allow(dead_code)]
#[path = "../examples/csv_to_parquet.rs"]
mod example;

use iqleb_core::{inspect, InputFormat};

#[test]
fn the_example_converts_a_csv_file_to_parquet_and_reports_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("orders.csv");
    std::fs::write(&input, "id,name\n1,ada\n2,grace\n").unwrap();
    let output = dir.path().join("orders.parquet");

    let report = example::csv_to_parquet(&input, &output).unwrap();

    assert_eq!(report.rows, 2);
    let written = inspect(&output, None).unwrap();
    assert_eq!(written.format, InputFormat::Parquet);
    assert_eq!(written.columns.len(), 2);
}

#[test]
fn the_example_reports_a_missing_input_as_an_error_with_a_kind() {
    let dir = tempfile::tempdir().unwrap();
    let error = example::csv_to_parquet(
        &dir.path().join("missing.csv"),
        &dir.path().join("out.parquet"),
    )
    .unwrap_err();
    assert!(iqleb_core::IqlebError::KINDS.contains(&error.kind()));
    assert!(!dir.path().join("out.parquet").exists());
}

#[test]
fn the_example_takes_the_two_paths_after_the_program_name() {
    let arguments = |list: &[&str]| list.iter().map(Into::into).collect::<Vec<_>>().into_iter();
    assert_eq!(
        example::paths(arguments(&["csv_to_parquet", "in.csv", "out.parquet"])),
        Some(("in.csv".into(), "out.parquet".into()))
    );
    assert_eq!(
        example::paths(arguments(&["csv_to_parquet", "in.csv"])),
        None
    );
    assert_eq!(example::paths(arguments(&["csv_to_parquet"])), None);
}
