use super::support::*;

#[test]
fn only_one_quote_level_is_removed_and_only_from_lines_that_would_be_separators() {
    let document = mbox(
        "From s@x Mon Oct 26 10:00:00 2026\nFrom: a@x\nSubject: q\n\n>From one\n>>From two\n>From: kept\n>Fromage kept\nFrom the desk\n",
    );
    let text = all_text(&document);
    assert!(
        text.contains("From one\n>From two\n>From: kept\n>Fromage kept\nFrom the desk"),
        "{text}"
    );
}
