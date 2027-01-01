use super::support::*;
use super::*;

fn ignore_rules() -> Vec<String> {
    AI_CONTEXT_IGNORE
        .iter()
        .map(|entry| format!("Read(/{entry})"))
        .collect()
}

fn write_tree(root: &Path, deny: &[&str], doc: &str) {
    write_claude_settings(root, deny);
    for entry in AI_CONTEXT_IGNORE {
        match entry.strip_suffix("/**") {
            Some(dir) => std::fs::create_dir_all(root.join(dir)).unwrap(),
            None => {
                let file = root.join(entry);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, "").unwrap();
            }
        }
    }
    let doc_path = root.join(AI_CONTEXT_IGNORE_DOC);
    std::fs::create_dir_all(doc_path.parent().unwrap()).unwrap();
    std::fs::write(doc_path, doc).unwrap();
}

fn full_doc() -> String {
    AI_CONTEXT_IGNORE
        .iter()
        .map(|entry| format!("| `{entry}` | x |\n"))
        .collect()
}

#[test]
fn a_denied_present_documented_list_passes() {
    let tmp = tempfile::tempdir().unwrap();
    let rules = ignore_rules();
    let deny: Vec<&str> = rules.iter().map(String::as_str).collect();
    write_tree(tmp.path(), &deny, &full_doc());
    assert_eq!(
        check_ai_context_ignore(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn a_missing_read_deny_rule_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let rules = ignore_rules();
    let deny: Vec<&str> = rules.iter().skip(1).map(String::as_str).collect();
    write_tree(tmp.path(), &deny, &full_doc());
    let failures = check_ai_context_ignore(tmp.path()).unwrap();
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert!(failures[0].contains(&format!("Read(/{})", AI_CONTEXT_IGNORE[0])));
}

#[test]
fn an_entry_whose_path_is_gone_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let rules = ignore_rules();
    let deny: Vec<&str> = rules.iter().map(String::as_str).collect();
    write_tree(tmp.path(), &deny, &full_doc());
    std::fs::remove_file(tmp.path().join("Cargo.lock")).unwrap();
    let failures = check_ai_context_ignore(tmp.path()).unwrap();
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert!(failures[0].contains("does not exist"));
}

#[test]
fn an_entry_missing_from_the_doc_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let rules = ignore_rules();
    let deny: Vec<&str> = rules.iter().map(String::as_str).collect();
    write_tree(
        tmp.path(),
        &deny,
        &full_doc().replace("| `Cargo.lock` |", "`Cargo.lock`"),
    );
    let failures = check_ai_context_ignore(tmp.path()).unwrap();
    assert_eq!(failures.len(), 1, "{failures:#?}");
    assert!(failures[0].contains("has no table row for `Cargo.lock`"));
}

#[test]
fn check_all_runs_the_ai_context_ignore_check() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_settings(tmp.path(), &[]);
    let err = check_all(tmp.path()).unwrap_err();
    assert!(err.contains(AI_CONTEXT_IGNORE_DOC), "{err}");
}
