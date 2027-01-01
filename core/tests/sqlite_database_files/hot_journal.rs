use super::support::*;

#[test]
fn the_hot_journal_refusal_is_one_clean_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let db = write_hot_journal_database(dir.path());
    let text = iqleb_core::inspect(&db, None)
        .expect_err("hot journal")
        .to_string();
    assert!(!text.contains("readonly database"), "{text}");
    assert!(!text.chars().any(char::is_control), "{text:?}");
    assert!(text.ends_with(
        "SQLite can't roll it back while Iqleb reads read-only. Open the database once in SQLite to recover it, or copy the database file without its -journal file."
    ), "{text:?}");
}
