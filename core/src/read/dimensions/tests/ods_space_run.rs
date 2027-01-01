use super::*;
use crate::read::dimensions::limits::{ODS_CELL_BYTES, ODS_STRING_CELL_BYTES};

fn paragraph_with_run(count: &str) -> String {
    format!(
        r#"<table:table table:name="S"><table:table-row><table:table-cell office:value-type="string"><text:p><text:s text:c="{count}"/></text:p></table:table-cell></table:table-row></table:table>"#
    )
}

fn charged(count: &str, budget: u64) -> Result<(), IqlebError> {
    super::ods_text::charged(&paragraph_with_run(count), budget)
}

#[test]
fn a_space_run_above_the_signed_range_is_charged_not_ignored() {
    let error = charged("3000000000", 64 * 1024 * 1024).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
    let error = charged("18446744073709551615", 64 * 1024 * 1024).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn a_space_run_is_charged_exactly_at_the_limit() {
    let run = 3000_u64;
    let size = ODS_CELL_BYTES + ODS_STRING_CELL_BYTES + 3 * run + 3 * (run * 2).div_ceil(3);
    let budget = size.div_ceil(32) * 32;
    charged(&run.to_string(), budget).unwrap();
    let error = charged(&run.to_string(), budget - 32).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}

#[test]
fn a_space_run_that_does_not_parse_is_not_charged() {
    for count in ["-1", "many", "", "1.5"] {
        charged(count, 64 * 1024 * 1024).unwrap();
    }
}

#[test]
fn the_limit_is_rounded_down_to_a_whole_number_of_cell_prices() {
    let run = 3000_u64;
    let size = ODS_CELL_BYTES + ODS_STRING_CELL_BYTES + 3 * run + 3 * (run * 2).div_ceil(3);
    assert_ne!(size % 32, 0);
    let error = charged(&run.to_string(), size).unwrap_err();
    assert_eq!(error.kind(), "needs-memory");
}
