use super::found;
use crate::alloc_lint::allowlist::{check, parse, render};

const ENTRY: &str = "core/src/a.rs:let v = Vec::with_capacity(n)  # reviewed";

fn list(entries: &[&str]) -> String {
    let mut text = format!("# entries: {}\n", entries.len());
    for entry in entries {
        text.push_str(entry);
        text.push('\n');
    }
    text
}

#[test]
fn a_matching_allowlist_has_no_errors() {
    let sites = [found("core/src/a.rs", "let v = Vec::with_capacity(n)")];
    assert!(check(&sites, &list(&[ENTRY]), None).is_empty());
}

#[test]
fn a_new_site_fails_and_names_the_helpers() {
    let sites = [found("core/src/a.rs", "let v = Vec::with_capacity(n)")];
    let errors = check(&sites, &list(&[]), None);
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].starts_with("core/src/a.rs:1:"), "{errors:?}");
    assert!(errors[1].contains("charged_vec"), "{errors:?}");
    assert!(
        errors[1].contains(crate::alloc_lint::HELPER_MODULE),
        "{errors:?}"
    );
}

#[test]
fn an_entry_without_a_site_fails() {
    let errors = check(&[], &list(&[ENTRY]), None);
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains("no longer matches"), "{errors:?}");
}

#[test]
fn an_entry_for_a_site_that_changed_text_fails_both_ways() {
    let sites = [found("core/src/a.rs", "let v = Vec::with_capacity(m)")];
    let errors = check(&sites, &list(&[ENTRY]), None);
    assert!(errors.iter().any(|e| e.contains("no longer matches")));
    assert!(errors.iter().any(|e| e.contains("not a literal")));
}

#[test]
fn an_entry_for_the_same_text_in_another_file_does_not_cover_a_moved_site() {
    let sites = [found("core/src/b.rs", "let v = Vec::with_capacity(n)")];
    let errors = check(&sites, &list(&[ENTRY]), None);
    assert!(errors.iter().any(|e| e.contains("no longer matches")));
    assert!(errors.iter().any(|e| e.starts_with("core/src/b.rs:1:")));
}

#[test]
fn one_entry_covers_one_site_not_two_identical_ones() {
    let site = found("core/src/a.rs", "let v = Vec::with_capacity(n)");
    let sites = [
        site,
        found("core/src/a.rs", "let v = Vec::with_capacity(n)"),
    ];
    assert!(check(&sites, &list(&[ENTRY]), None)
        .iter()
        .any(|e| e.starts_with("core/src/a.rs:1:")));
    assert!(check(&sites, &list(&[ENTRY, ENTRY]), None).is_empty());
}

#[test]
fn a_count_header_must_match_and_must_exist() {
    let sites = [found("core/src/a.rs", "let v = Vec::with_capacity(n)")];
    let wrong = format!("# entries: 2\n{ENTRY}\n");
    assert!(check(&sites, &wrong, None)
        .iter()
        .any(|e| e.contains("header says 2")));
    let missing = format!("{ENTRY}\n");
    assert!(check(&sites, &missing, None)
        .iter()
        .any(|e| e.contains("missing")));
}

#[test]
fn an_entry_needs_a_reason() {
    for line in [
        "core/src/a.rs:let v = Vec::with_capacity(n)",
        "core/src/a.rs:let v = Vec::with_capacity(n)  # ",
        "no-colon-here  # reason",
    ] {
        assert_eq!(parse(&format!("{line}\n")).errors.len(), 1, "{line}");
    }
}

#[test]
fn comments_and_blank_lines_are_ignored() {
    let parsed = parse("# entries: 1\n\n# note\n# growth: #7\ncore/src/a.rs:x  # r\n");
    assert!(parsed.errors.is_empty());
    assert_eq!(parsed.keys, vec!["core/src/a.rs:x".to_string()]);
    assert_eq!(parsed.growth, vec!["7".to_string()]);
}

#[test]
fn the_list_cannot_grow_without_a_new_growth_line() {
    let sites = [
        found("core/src/a.rs", "let v = Vec::with_capacity(n)"),
        found("core/src/b.rs", "let w = Vec::with_capacity(n)"),
    ];
    let base = list(&[ENTRY]);
    let grown = list(&[ENTRY, "core/src/b.rs:let w = Vec::with_capacity(n)  # new"]);
    let errors = check(&sites, &grown, Some(&base));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("only shrinks"));
    let noted = format!("# growth: #99\n{grown}");
    assert!(check(&sites, &noted, Some(&base)).is_empty());
}

#[test]
fn a_growth_line_already_in_the_base_does_not_permit_more_growth() {
    let sites = [
        found("core/src/a.rs", "let v = Vec::with_capacity(n)"),
        found("core/src/b.rs", "let w = Vec::with_capacity(n)"),
    ];
    let base = format!("# growth: #99\n{}", list(&[ENTRY]));
    let grown = format!(
        "# growth: #99\n{}",
        list(&[ENTRY, "core/src/b.rs:let w = Vec::with_capacity(n)  # new"])
    );
    assert!(check(&sites, &grown, Some(&base))
        .iter()
        .any(|e| e.contains("only shrinks")));
}

#[test]
fn shrinking_or_replacing_an_entry_needs_no_note() {
    let sites = [found("core/src/b.rs", "let w = Vec::with_capacity(n)")];
    let base = list(&[ENTRY]);
    let replaced = list(&["core/src/b.rs:let w = Vec::with_capacity(n)  # moved"]);
    assert!(check(&sites, &replaced, Some(&base)).is_empty());
    assert!(check(&[], &list(&[]), Some(&base)).is_empty());
}

#[test]
fn render_round_trips_through_parse() {
    let site = found("core/src/a.rs", "let v = Vec::with_capacity(n)");
    let line = render(&site, "why");
    let parsed = parse(&format!("{line}\n"));
    assert!(parsed.errors.is_empty());
    assert_eq!(
        parsed.keys,
        vec!["core/src/a.rs:let v = Vec::with_capacity(n)"]
    );
}

#[test]
fn a_header_below_the_real_count_fails_too() {
    let sites = [found("core/src/a.rs", "let v = Vec::with_capacity(n)")];
    let wrong = format!("# entries: 0\n{ENTRY}\n");
    assert!(check(&sites, &wrong, None)
        .iter()
        .any(|e| e.contains("header says 0")));
}
