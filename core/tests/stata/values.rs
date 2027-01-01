use iqleb_core::OutputFormat;

use super::support::{convert_file, fixture, fixtures};

fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures())
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".dta"))
        .collect();
    names.sort();
    names
}

#[test]
fn every_release_and_byte_order_converts_to_the_values_the_writer_stored() {
    let names = fixture_names();
    assert_eq!(names.len(), 33);
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        let family = name.split('_').next().unwrap();
        let expected = std::fs::read_to_string(fixture(&format!("{family}.expected.csv"))).unwrap();
        let input = dir.path().join(&name);
        std::fs::copy(fixture(&name), &input).unwrap();
        let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
        let actual = std::fs::read_to_string(output).unwrap();
        assert_eq!(actual, expected, "{name}");
    }
}

#[test]
fn a_file_converts_to_every_tabular_output() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("numbers.dta");
    std::fs::copy(fixture("numbers_118_le.dta"), &input).unwrap();
    for to in [
        OutputFormat::Parquet,
        OutputFormat::Arrow,
        OutputFormat::Csv,
        OutputFormat::Tsv,
        OutputFormat::Psv,
        OutputFormat::Json,
        OutputFormat::Jsonl,
        OutputFormat::Xlsx,
        OutputFormat::Ods,
    ] {
        let (output, report) = convert_file(&input, to).unwrap();
        assert_eq!(report.rows, 5, "{to:?}");
        assert!(output.metadata().unwrap().len() > 0, "{to:?}");
    }
}

#[test]
fn dates_and_datetimes_keep_their_declared_types() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("dates.dta");
    std::fs::copy(fixture("dates_117_le.dta"), &input).unwrap();
    let info = iqleb_core::inspect(&input, None).unwrap();
    let types: Vec<String> = info.columns.iter().map(|c| c.ui_type.to_string()).collect();
    assert_eq!(types, ["date", "timestamp"]);
}

#[test]
fn a_file_with_no_rows_keeps_its_columns() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("empty.dta");
    std::fs::copy(fixture("empty_118_le.dta"), &input).unwrap();
    let (output, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(report.rows, 0);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "b,i,l,f,d,s\n");
}

#[test]
fn clock_milliseconds_keep_the_stored_value_and_missing_cells_at_every_width() {
    use super::support::{column, old_file, write};

    let dir = tempfile::tempdir().unwrap();
    let mut row = vec![255];
    row.extend(1000i16.to_le_bytes());
    row.extend(262_144_000i32.to_le_bytes());
    row.extend(262_144_016f32.to_le_bytes());
    row.extend(0f64.to_le_bytes());
    let mut missing = vec![101];
    missing.extend(32741i16.to_le_bytes());
    missing.extend(2_147_483_621i32.to_le_bytes());
    missing.extend(0x7f00_0800u32.to_le_bytes());
    missing.extend(0x7fe0_0000_0000_0000u64.to_le_bytes());
    let file = old_file(
        vec![
            column(251, "b", "%tc", ""),
            column(252, "i", "%tc", ""),
            column(253, "l", "%tc", ""),
            column(254, "f", "%tc", ""),
            column(255, "d", "%tc", ""),
        ],
        vec![row, missing],
    );
    let input = write(dir.path(), "clock.dta", &file.bytes());
    let (output, _) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        concat!(
            "b,i,l,f,d\n",
            "1959-12-31T23:59:59.999,1960-01-01T00:00:01,1960-01-04T00:49:04,",
            "1960-01-04T00:49:04.016,1960-01-01T00:00:00\n",
            ",,,,\n"
        )
    );
    let info = iqleb_core::inspect(&input, None).unwrap();
    assert!(info
        .columns
        .iter()
        .all(|c| c.ui_type.to_string() == "timestamp"));
}

#[test]
fn clock_milliseconds_reject_a_fraction_in_float_storage() {
    use super::support::{column, old_file, refusal, write};

    let dir = tempfile::tempdir().unwrap();
    let file = old_file(
        vec![column(254, "clock", "%tc", "")],
        vec![0.5f32.to_le_bytes().to_vec()],
    );
    let input = write(dir.path(), "fraction.dta", &file.bytes());
    assert!(refusal(&input).contains("column 'clock' is declared %tc"));
}
