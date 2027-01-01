use super::support::*;
use super::*;

#[test]
fn check_codex_sandbox_mode_passes_when_every_present_agent_matches_its_documented_mode() {
    let tmp = tempfile::tempdir().unwrap();
    write_codex_agent_with_sandbox_mode(tmp.path(), "planner", "planner", "read-only");
    write_codex_agent_with_sandbox_mode(tmp.path(), "docs-truth", "docs_truth", "workspace-write");
    assert_eq!(
        check_codex_sandbox_mode(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn check_codex_sandbox_mode_fails_when_an_agent_does_not_match_its_documented_mode() {
    let tmp = tempfile::tempdir().unwrap();
    write_codex_agent_with_sandbox_mode(tmp.path(), "planner", "planner", "workspace-write");
    let failures = check_codex_sandbox_mode(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("CODEX SANDBOX MODE") && f.contains("planner")),
        "{failures:?}"
    );
}

#[test]
fn check_codex_sandbox_mode_skips_a_stem_with_no_file_on_disk() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(
        check_codex_sandbox_mode(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}
