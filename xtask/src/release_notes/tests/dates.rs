use super::*;

#[test]
fn today_is_a_plausible_iso_date() {
    let today = today_utc();
    check_date(&today).unwrap_or_else(|e| panic!("{today}: {e}"));
    assert!(today.as_str() >= "2026-01-01", "{today}");
}

#[test]
fn check_date_rejects_anything_that_is_not_yyyy_mm_dd() {
    assert!(check_date("2026-07-26").is_ok());
    assert!(check_date("2026-7-26").is_err());
    assert!(check_date("26-07-2026").is_err());
    assert!(check_date("2026/07/26").is_err());
    assert!(check_date("").is_err());
    assert!(check_date("tomorrow!!").is_err());
}
