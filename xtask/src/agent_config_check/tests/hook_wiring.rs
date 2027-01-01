use super::support::*;
use super::*;

fn write_file(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn write_shared_guard(root: &Path, content: &str) {
    write_file(&root.join(SHARED_GUARD_FILES_HOOK), content);
}

fn write_hooks(root: &Path, content: &str) {
    for hook in GUARD_FILES_HOOKS {
        write_file(&root.join(hook), content);
    }
}

#[test]
fn check_protected_file_hook_wiring_passes_when_both_hooks_import_the_shared_classifier() {
    let tmp = tempfile::tempdir().unwrap();
    write_shared_guard(tmp.path(), &format!("{PROTECTED_FILE_IMPORT}\n"));
    write_hooks(tmp.path(), &format!("{SHARED_GUARD_FILES_IMPORT}\n"));
    assert_eq!(
        check_protected_file_hook_wiring(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn check_protected_file_hook_wiring_fails_when_a_hook_is_missing_the_import() {
    let tmp = tempfile::tempdir().unwrap();
    write_shared_guard(tmp.path(), &format!("{PROTECTED_FILE_IMPORT}\n"));
    write_hooks(tmp.path(), "export {};\n");
    let failures = check_protected_file_hook_wiring(tmp.path()).unwrap();
    assert_eq!(failures.len(), 2, "{failures:?}");
    assert!(
        failures.iter().all(|f| f.contains("HOOK WIRING")),
        "{failures:?}"
    );
}

#[test]
fn check_protected_file_hook_wiring_fails_when_shared_guard_is_missing_the_import() {
    let tmp = tempfile::tempdir().unwrap();
    write_shared_guard(tmp.path(), "export {};\n");
    write_hooks(tmp.path(), &format!("{SHARED_GUARD_FILES_IMPORT}\n"));
    let failures = check_protected_file_hook_wiring(tmp.path()).unwrap();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        failures[0].contains("HOOK WIRING") && failures[0].contains("guard-files.mjs"),
        "{failures:?}"
    );
}

#[test]
fn check_protected_path_deny_coverage_passes_when_claude_covers_the_minimum_pairs() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_settings(
        tmp.path(),
        &[
            "Edit(/CHANGELOG.md)",
            "Edit(/Cargo.lock)",
            "Edit(/src/formats.generated.ts)",
            "Read(/dev-cert/**)",
            "Edit(/dev-cert/**)",
        ],
    );
    assert_eq!(
        check_protected_path_deny_coverage(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn check_protected_path_deny_coverage_fails_when_claude_is_missing_a_pair() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_settings(
        tmp.path(),
        &[
            "Edit(/Cargo.lock)",
            "Edit(/src/formats.generated.ts)",
            "Read(/dev-cert/**)",
            "Edit(/dev-cert/**)",
        ],
    );
    let failures = check_protected_path_deny_coverage(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("CHANGELOG.md") && f.contains("settings.json")),
        "{failures:?}"
    );
}
