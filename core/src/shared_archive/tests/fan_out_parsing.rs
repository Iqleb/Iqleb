use super::support::*;
use super::*;

#[test]
fn the_related_parts_are_resolved_once_for_a_shared_fan_out() {
    let resolutions = counted_for_sheet_jobs(SHEETS, true, related_resolutions_of);
    assert_eq!(resolutions, 1);
}

#[test]
fn an_unshared_two_sheet_conversion_resolves_the_related_parts_per_job() {
    let resolutions = counted_for_sheet_jobs(2, false, related_resolutions_of);
    assert_eq!(resolutions, 2);
}

#[test]
fn the_shared_string_table_is_parsed_once_for_a_two_sheet_fan_out() {
    assert_eq!(counted_for_sheet_jobs(2, true, table_parses_of), 1);
}

#[test]
fn an_unshared_two_sheet_conversion_parses_the_table_per_job() {
    assert_eq!(counted_for_sheet_jobs(2, false, table_parses_of), 2);
}
