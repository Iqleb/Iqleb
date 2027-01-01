use super::tree;
use crate::alloc_lint::allowlist::check;
use crate::alloc_lint::moves::{pair_moves, rewrite_moves, Moved};
use crate::alloc_lint::scan;

const REASON: &str = "  # reviewed";

fn source(names: &[&str]) -> String {
    names
        .iter()
        .map(|name| {
            format!("fn {name}(n: usize) {{\n    let {name} = Vec::with_capacity(n);\n}}\n")
        })
        .collect()
}

fn entry(path: &str, name: &str) -> String {
    format!("{path}:let {name} = Vec::with_capacity(n){REASON}\n")
}

fn list(entries: &[String]) -> String {
    format!("# entries: {}\n{}", entries.len(), entries.concat())
}

fn rewrite(files: &[(&str, &str)], text: &str) -> (String, Vec<Moved>) {
    let dir = tree(files);
    rewrite_moves(&scan(dir.path()).unwrap(), text)
}

fn problems(files: &[(&str, &str)], text: &str) -> Vec<String> {
    let dir = tree(files);
    check(&scan(dir.path()).unwrap(), text, None)
}

#[test]
fn a_file_moved_verbatim_is_repathed_and_then_passes() {
    let before = list(&[entry("core/src/a.rs", "one"), entry("core/src/a.rs", "two")]);
    let body = source(&["one", "two"]);
    let files = [("core/src/b.rs", body.as_str())];
    assert!(!problems(&files, &before).is_empty());
    let (after, moved) = rewrite(&files, &before);
    assert_eq!(moved.len(), 2);
    assert_eq!(moved[0].from, "core/src/a.rs");
    assert_eq!(moved[0].to, "core/src/b.rs");
    assert_eq!(moved[0].snippet, "let one = Vec::with_capacity(n)");
    assert_eq!(
        after,
        list(&[entry("core/src/b.rs", "one"), entry("core/src/b.rs", "two")])
    );
    assert!(problems(&files, &after).is_empty());
}

#[test]
fn a_second_run_changes_nothing() {
    let before = list(&[entry("core/src/a.rs", "one")]);
    let body = source(&["one"]);
    let files = [("core/src/b.rs", body.as_str())];
    let (after, _) = rewrite(&files, &before);
    let (again, moved) = rewrite(&files, &after);
    assert!(moved.is_empty());
    assert_eq!(again, after);
}

#[test]
fn a_snippet_in_two_moved_files_is_not_rewritten() {
    let before = list(&[entry("core/src/a.rs", "one")]);
    let body = source(&["one"]);
    let files = [
        ("core/src/b.rs", body.as_str()),
        ("core/src/c.rs", body.as_str()),
    ];
    let (after, moved) = rewrite(&files, &before);
    assert!(moved.is_empty());
    assert_eq!(after, before);
    assert!(!problems(&files, &after).is_empty());
}

#[test]
fn an_edited_line_is_not_rewritten_and_fails_both_ways() {
    let before = list(&[entry("core/src/a.rs", "one")]);
    let body = source(&["two"]);
    let files = [("core/src/b.rs", body.as_str())];
    let (after, moved) = rewrite(&files, &before);
    assert!(moved.is_empty());
    assert_eq!(after, before);
    let errors = problems(&files, &after);
    assert!(errors.iter().any(|e| e.contains("no longer matches")));
    assert!(errors.iter().any(|e| e.contains("not a literal")));
}

#[test]
fn an_entry_whose_snippet_exists_nowhere_stays_stale() {
    let before = list(&[entry("core/src/a.rs", "one")]);
    let files = [("core/src/b.rs", "fn f() {}\n")];
    let (after, moved) = rewrite(&files, &before);
    assert!(moved.is_empty());
    assert_eq!(after, before);
    assert!(problems(&files, &after)
        .iter()
        .any(|e| e.contains("no longer matches")));
}

#[test]
fn two_entries_with_one_snippet_and_two_moved_sites_are_refused() {
    let before = list(&[entry("core/src/a.rs", "one"), entry("core/src/c.rs", "one")]);
    let body = source(&["one"]);
    let files = [
        ("core/src/b.rs", body.as_str()),
        ("core/src/d.rs", body.as_str()),
    ];
    let (after, moved) = rewrite(&files, &before);
    assert!(moved.is_empty());
    assert_eq!(after, before);
}

#[test]
fn a_matched_entry_does_not_count_as_a_second_candidate() {
    let before = list(&[entry("core/src/a.rs", "one"), entry("core/src/c.rs", "one")]);
    let body = source(&["one"]);
    let files = [
        ("core/src/a.rs", body.as_str()),
        ("core/src/b.rs", body.as_str()),
    ];
    let (after, moved) = rewrite(&files, &before);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].from, "core/src/c.rs");
    assert_eq!(moved[0].to, "core/src/b.rs");
    assert!(problems(&files, &after).is_empty());
}

#[test]
fn crlf_line_endings_and_the_entry_count_are_preserved() {
    let before =
        list(&[entry("core/src/a.rs", "one"), entry("core/src/z.rs", "two")]).replace('\n', "\r\n");
    let body = source(&["one"]);
    let kept = source(&["two"]);
    let files = [
        ("core/src/b.rs", body.as_str()),
        ("core/src/z.rs", kept.as_str()),
    ];
    let (after, moved) = rewrite(&files, &before);
    assert_eq!(moved.len(), 1);
    assert_eq!(
        after,
        list(&[entry("core/src/b.rs", "one"), entry("core/src/z.rs", "two")]).replace('\n', "\r\n")
    );
    assert!(after.starts_with("# entries: 2\r\n"));
}

#[test]
fn a_pair_already_at_one_path_is_not_a_move() {
    let entries = [("core/src/a.rs", "snippet")];
    assert!(pair_moves(&entries, &[("core/src/a.rs", "snippet")]).is_empty());
    assert_eq!(
        pair_moves(
            &entries,
            &[("core/src/a.rs", "snippet"), ("core/src/b.rs", "snippet")]
        ),
        vec![(0, "core/src/b.rs".to_string())]
    );
}

#[test]
fn entries_and_sites_pair_one_to_one_by_snippet() {
    let entries = [("a", "x"), ("b", "y")];
    let sites = [("c", "y"), ("d", "x")];
    assert_eq!(
        pair_moves(&entries, &sites),
        vec![(0, "d".to_string()), (1, "c".to_string())]
    );
}

#[test]
fn two_entries_with_one_snippet_and_one_moved_site_are_refused() {
    let before = list(&[entry("core/src/a.rs", "one"), entry("core/src/c.rs", "one")]);
    let body = source(&["one"]);
    let files = [("core/src/b.rs", body.as_str())];
    let (after, moved) = rewrite(&files, &before);
    assert!(moved.is_empty());
    assert_eq!(after, before);
}

#[test]
fn comment_lines_and_entries_without_a_reason_are_not_entries() {
    let comment = "# Entry:let one = Vec::with_capacity(n)  # not an entry\n";
    let unreasoned = "core/src/c.rs:let one = Vec::with_capacity(n)  # \n";
    let before = format!(
        "# entries: 1\n{comment}{unreasoned}{}",
        entry("core/src/a.rs", "one")
    );
    let body = source(&["one"]);
    let files = [("core/src/b.rs", body.as_str())];
    let (after, moved) = rewrite(&files, &before);
    assert_eq!(moved.len(), 1);
    assert_eq!(
        after,
        format!(
            "# entries: 1\n{comment}{unreasoned}{}",
            entry("core/src/b.rs", "one")
        )
    );
}

#[test]
fn duplicate_entries_for_one_site_leave_the_extra_entry_stale() {
    let before = list(&[entry("core/src/a.rs", "one"), entry("core/src/a.rs", "one")]);
    let body = source(&["one"]);
    let files = [("core/src/a.rs", body.as_str())];
    let (after, moved) = rewrite(&files, &before);
    assert!(moved.is_empty());
    assert_eq!(after, before);
}
