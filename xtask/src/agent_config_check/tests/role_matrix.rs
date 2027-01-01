use super::support::*;
use super::*;

#[test]
fn check_role_matrix_completeness_passes_when_every_file_is_paired_or_excepted() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_agent(tmp.path(), "reviewer");
    write_claude_agent(tmp.path(), "docs-truth");
    write_claude_agent(tmp.path(), "windows-shell");
    write_codex_agent(tmp.path(), "code-reviewer", "code_reviewer");
    write_codex_agent(tmp.path(), "verifier", "verifier");
    write_codex_agent(tmp.path(), "docs-truth", "docs_truth");
    write_codex_agent(tmp.path(), "windows-shell", "windows_shell");
    write_codex_agent(tmp.path(), "planner", "planner");
    assert_eq!(
        check_role_matrix_completeness(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn check_role_matrix_completeness_fails_on_an_orphaned_claude_file() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_agent(tmp.path(), "mystery-role");
    let failures = check_role_matrix_completeness(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("ORPHAN ROLE") && f.contains("mystery-role.md")),
        "{failures:?}"
    );
}

#[test]
fn check_role_matrix_completeness_fails_on_an_orphaned_codex_file() {
    let tmp = tempfile::tempdir().unwrap();
    write_codex_agent(tmp.path(), "mystery-role", "mystery_role");
    let failures = check_role_matrix_completeness(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("ORPHAN ROLE") && f.contains("mystery-role.toml")),
        "{failures:?}"
    );
}

#[test]
fn check_role_matrix_completeness_fails_on_a_stale_registration_whose_file_is_gone() {
    let tmp = tempfile::tempdir().unwrap();
    let failures = check_role_matrix_completeness(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("STALE ROLE") && f.contains("reviewer.md")),
        "{failures:?}"
    );
    assert!(
        failures
            .iter()
            .any(|f| f.contains("STALE ROLE") && f.contains("planner.toml")),
        "{failures:?}"
    );
}

#[test]
fn check_role_matrix_completeness_allows_a_documented_exception() {
    let tmp = tempfile::tempdir().unwrap();
    write_codex_agent(tmp.path(), "planner", "planner");
    let failures = check_role_matrix_completeness(tmp.path()).unwrap();
    assert!(
        !failures
            .iter()
            .any(|f| f.contains("planner.toml") && f.contains("ORPHAN")),
        "{failures:?}"
    );
}

#[test]
fn every_role_exception_names_a_stem_not_already_in_role_pairings() {
    for exception in ROLE_EXCEPTIONS {
        let already_paired = match exception.vendor {
            Vendor::Claude => ROLE_PAIRINGS
                .iter()
                .any(|p| p.claude_stem == exception.stem),
            Vendor::Codex => ROLE_PAIRINGS
                .iter()
                .any(|p| p.codex_stems.contains(&exception.stem)),
        };
        assert!(
            !already_paired,
            "{} is both paired and excepted — remove one (why: {})",
            exception.stem, exception.why
        );
    }
}

#[test]
fn role_pairings_match_agent_parity_agents() {
    use crate::agent_parity::AGENTS as PARITY_AGENTS;

    let ours: BTreeSet<(&str, Vec<&str>)> = ROLE_PAIRINGS
        .iter()
        .map(|p| (p.claude_stem, p.codex_stems.to_vec()))
        .collect();
    let theirs: BTreeSet<(&str, Vec<&str>)> = PARITY_AGENTS
        .iter()
        .map(|a| (a.agent, a.codex_stems.to_vec()))
        .collect();
    assert_eq!(
        ours, theirs,
        "agent_config_check::ROLE_PAIRINGS has drifted from agent_parity::AGENTS — \
         keep the two in sync until 3.17 removes agent_parity.rs"
    );
}
