use crate::common::schema_of;
use crate::orc_hardening_support::{
    assert_damaged, convert_fixture, inspect_fixture, read_fixture,
};
use iqleb_core::OutputFormat;

const FOLDER: &str = "decimals-unspecified";

#[test]
fn decimals_of_every_scale_with_no_recorded_precision_convert_losslessly_at_scale_ten() {
    let csv = convert_fixture(FOLDER, "unspecified_exact.orc", OutputFormat::Csv).unwrap();
    assert_eq!(csv, read_fixture(FOLDER, "unspecified_exact.csv"));
}

#[test]
fn decimals_up_to_scale_ten_keep_every_digit_and_a_recorded_scale_still_truncates() {
    let csv = convert_fixture(FOLDER, "unspecified_within_default.orc", OutputFormat::Csv).unwrap();
    assert_eq!(csv, read_fixture(FOLDER, "unspecified_within_default.csv"));
}

#[test]
fn decimals_with_no_recorded_precision_convert_to_every_text_format_alike() {
    let csv = convert_fixture(FOLDER, "unspecified_exact.orc", OutputFormat::Csv).unwrap();
    let rows = csv.lines().count() - 1;
    let jsonl = convert_fixture(FOLDER, "unspecified_exact.orc", OutputFormat::Jsonl).unwrap();
    assert_eq!(jsonl.lines().count(), rows);
    assert!(
        jsonl
            .lines()
            .nth(1)
            .unwrap()
            .contains("\"s10\":\"1.2000000000\""),
        "{jsonl}"
    );
    assert!(
        jsonl
            .lines()
            .nth(1)
            .unwrap()
            .contains("\"s38\":\"0.5000000000\""),
        "{jsonl}"
    );
}

#[test]
fn inspect_reports_decimals_with_no_recorded_precision() {
    let info = inspect_fixture(FOLDER, "unspecified_within_default.orc").unwrap();
    let names: Vec<_> = schema_of(&info).into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["s0", "s3", "s6", "s7", "s10", "rec12"]);
    assert_eq!(info.row_count, Some(6));
    assert_eq!(info.sample.len(), 6);
}

#[test]
fn a_value_that_would_lose_digits_at_scale_ten_is_refused() {
    for name in [
        "unspecified_loses_digits_s11.orc",
        "unspecified_loses_digits_s19.orc",
        "unspecified_loses_digits_s38.orc",
    ] {
        let error = convert_fixture(FOLDER, name, OutputFormat::Csv).expect_err(name);
        assert_damaged(&error, name);
        let error = inspect_fixture(FOLDER, name).expect_err(name);
        assert_damaged(&error, name);
    }
}

#[test]
fn a_value_that_overflows_precision_thirty_eight_is_refused() {
    let error = convert_fixture(FOLDER, "unspecified_overflow.orc", OutputFormat::Csv)
        .expect_err("overflow");
    assert_damaged(&error, "unspecified_overflow.orc");
    let error = inspect_fixture(FOLDER, "unspecified_overflow.orc").expect_err("overflow");
    assert_damaged(&error, "unspecified_overflow.orc");
}
