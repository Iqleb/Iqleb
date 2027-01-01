use super::*;

#[test]
fn a_missing_browser_skips_gui_smoke_with_the_reason_when_ci_is_unset() {
    let reason = gui_smoke_browser_skip(false, false).expect("skip");
    assert!(reason.starts_with("no Chromium found"));
    assert!(reason.contains("$CHROME"));
}

#[test]
fn a_found_browser_runs_gui_smoke() {
    assert_eq!(gui_smoke_browser_skip(true, false), None);
    assert_eq!(gui_smoke_browser_skip(true, true), None);
}

#[test]
fn a_missing_browser_under_ci_still_runs_gui_smoke_so_it_fails() {
    assert_eq!(gui_smoke_browser_skip(false, true), None);
}
