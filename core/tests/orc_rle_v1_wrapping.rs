use crate::orc_hardening_support::{convert_fixture, inspect_fixture, read_fixture};
use iqleb_core::OutputFormat;

const FOLDER: &str = "rle-v1";
const JAVA: &str = "java";
const CASES: [&str; 8] = [
    "case_0000_bigint_v011",
    "case_0001_int_v011",
    "case_0002_smallint_v011",
    "case_0003_tinyint_v011",
    "case_0004_bigint_v012",
    "case_0005_int_v012",
    "case_0006_smallint_v012",
    "case_0007_tinyint_v012",
];
const WRAPPED: &str = "x\n-9223372036854775808\n9223372036854775807\n9223372036854775806\n";

fn values_of_column_v(csv: &str) -> Vec<String> {
    csv.lines()
        .skip(1)
        .map(|line| line.split(',').next().unwrap().to_string())
        .collect()
}

#[test]
fn the_java_writer_run_that_wraps_the_long_range_converts_in_both_file_versions() {
    for name in ["java_longs_v011.orc", "java_longs_v012.orc"] {
        let csv = convert_fixture(JAVA, name, OutputFormat::Csv).unwrap();
        assert_eq!(csv, WRAPPED, "{name}");
    }
}

#[test]
fn the_java_writer_run_that_wraps_the_long_range_can_be_inspected() {
    for name in ["java_longs_v011.orc", "java_longs_v012.orc"] {
        let info = inspect_fixture(JAVA, name).unwrap();
        assert_eq!(info.row_count, Some(3), "{name}");
        assert_eq!(info.sample.len(), 3, "{name}");
    }
}

#[test]
fn the_minimal_wrapping_run_written_by_pyarrow_converts() {
    let csv = convert_fixture(FOLDER, "minimal_bigint_v011.orc", OutputFormat::Csv).unwrap();
    let expected: Vec<_> = read_fixture(FOLDER, "minimal_bigint_v011.expected")
        .lines()
        .skip(1)
        .map(str::to_string)
        .collect();
    assert_eq!(values_of_column_v(&csv), expected);
}

#[test]
fn random_runs_in_every_integer_width_and_file_version_read_as_pyarrow_reads_them() {
    for case in CASES {
        let csv = convert_fixture(FOLDER, &format!("{case}.orc"), OutputFormat::Csv).unwrap();
        let expected: Vec<_> = read_fixture(FOLDER, &format!("{case}.expected"))
            .lines()
            .skip(1)
            .map(|value| if value == "null" { "" } else { value }.to_string())
            .collect();
        assert_eq!(values_of_column_v(&csv), expected, "{case}");
    }
}
