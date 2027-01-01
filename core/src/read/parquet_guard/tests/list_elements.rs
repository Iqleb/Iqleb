use super::super::list_elements::{check_nested_elements, NESTED_ELEMENT_BYTES};
use super::super::page_header::PageHeaderLite;
use super::support::sized_header;
use std::path::Path;

fn header(num_values: Option<i32>) -> PageHeaderLite {
    PageHeaderLite {
        type_: 0,
        num_values,
        ..sized_header(64)
    }
}

fn check(num_values: Option<i32>, max_repetition: i16, budget: u64) -> Result<(), String> {
    check_nested_elements(
        Path::new("t.parquet"),
        &header(num_values),
        max_repetition,
        budget,
    )
    .map_err(|error| error.kind().to_owned())
}

#[test]
fn a_page_charged_exactly_the_budget_is_accepted_and_one_more_value_is_refused() {
    let budget = 1000 * NESTED_ELEMENT_BYTES;
    assert_eq!(check(Some(1000), 2, budget), Ok(()));
    assert_eq!(check(Some(1001), 2, budget), Err("needs-memory".into()));
}

#[test]
fn a_single_level_of_list_is_not_charged() {
    assert_eq!(check(Some(i32::MAX), 1, 1), Ok(()));
    assert_eq!(check(Some(i32::MAX), 0, 1), Ok(()));
}

#[test]
fn every_nesting_depth_from_two_is_charged() {
    for depth in [2, 3, 9] {
        assert_eq!(check(Some(10), depth, 1), Err("needs-memory".into()));
    }
}

#[test]
fn the_charge_does_not_wrap_for_the_largest_count() {
    assert_eq!(check(Some(i32::MAX), 2, u64::MAX / 2), Ok(()));
    assert_eq!(
        check(
            Some(i32::MAX),
            2,
            i32::MAX as u64 * NESTED_ELEMENT_BYTES - 1
        ),
        Err("needs-memory".into())
    );
}

#[test]
fn a_negative_or_missing_count_charges_nothing() {
    assert_eq!(check(Some(-1), 2, 1), Ok(()));
    assert_eq!(check(None, 2, 1), Ok(()));
}
