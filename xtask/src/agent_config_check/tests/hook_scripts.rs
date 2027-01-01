use super::support::*;
use super::*;

#[test]
fn path_basename_returns_the_final_component_or_the_whole_string_if_none() {
    assert_eq!(
        path_basename("${CLAUDE_PROJECT_DIR}/.claude/hooks/fmt-rust.mjs"),
        "fmt-rust.mjs"
    );
    assert_eq!(path_basename("fmt-rust.mjs"), "fmt-rust.mjs");
}

#[test]
fn parse_claude_hook_scripts_reads_every_event() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_hooks(
        tmp.path(),
        &[
            ("PreToolUse", Some("Edit|Write"), &[("guard-files.mjs", 10)]),
            ("Stop", None, &[("gate-changed.mjs", 120)]),
        ],
    );
    let content = std::fs::read_to_string(tmp.path().join(".claude/settings.json")).unwrap();
    assert_eq!(
        parse_claude_hook_scripts(&content),
        ["guard-files.mjs", "gate-changed.mjs"]
    );
}

#[test]
fn parse_claude_hook_scripts_returns_one_entry_per_if_gated_script_variant() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_hooks(
        tmp.path(),
        &[(
            "PostToolUse",
            Some("Edit|Write"),
            &[("fmt-rust.mjs", 30), ("fmt-rust.mjs", 30)],
        )],
    );
    let content = std::fs::read_to_string(tmp.path().join(".claude/settings.json")).unwrap();
    assert_eq!(
        parse_claude_hook_scripts(&content),
        ["fmt-rust.mjs", "fmt-rust.mjs"]
    );
}

#[test]
fn parse_claude_hook_scripts_falls_back_to_command_when_args_is_absent() {
    let content = "{\"hooks\": {\"SessionStart\": [{\"matcher\": \"startup|resume|clear\", \
                    \"hooks\": [{\"type\": \"command\", \"command\": \
                    \"${CLAUDE_PROJECT_DIR}/.claude/hooks/session-start.sh\", \
                    \"timeout\": 600}]}]}}";
    assert_eq!(parse_claude_hook_scripts(content), ["session-start.sh"]);
}

#[test]
fn parse_claude_hook_scripts_returns_empty_when_the_hooks_object_is_absent() {
    assert_eq!(parse_claude_hook_scripts("{}"), Vec::<String>::new());
}

fn write_dummy_files(root: &Path, dir: &str, names: &[&str]) {
    let base = root.join(dir);
    std::fs::create_dir_all(&base).unwrap();
    for name in names {
        std::fs::write(base.join(name), "").unwrap();
    }
}

#[test]
fn check_hook_script_paths_exist_passes_when_every_script_exists() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_hooks(
        tmp.path(),
        &[("PreToolUse", Some("Edit|Write"), &[("guard-files.mjs", 10)])],
    );
    write_dummy_files(tmp.path(), ".claude/hooks", &["guard-files.mjs"]);
    write_dummy_files(tmp.path(), ".codex/hooks", CODEX_HOOK_SCRIPTS);
    assert_eq!(
        check_hook_script_paths_exist(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn check_hook_script_paths_exist_fails_when_a_claude_registered_script_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_hooks(
        tmp.path(),
        &[("PreToolUse", Some("Edit|Write"), &[("missing.mjs", 10)])],
    );
    write_dummy_files(tmp.path(), ".codex/hooks", CODEX_HOOK_SCRIPTS);
    let failures = check_hook_script_paths_exist(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("HOOK SCRIPT PATH") && f.contains("missing.mjs")),
        "{failures:?}"
    );
}

#[test]
fn check_hook_script_paths_exist_fails_when_a_codex_hook_script_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_hooks(tmp.path(), &[]);
    let present: Vec<&str> = CODEX_HOOK_SCRIPTS[1..].to_vec();
    write_dummy_files(tmp.path(), ".codex/hooks", &present);
    let failures = check_hook_script_paths_exist(tmp.path()).unwrap();
    assert!(
        failures.iter().any(|f| f.contains("HOOK SCRIPT PATH")
            && f.contains(CODEX_HOOK_SCRIPTS[0])
            && f.contains("CODEX_HOOK_SCRIPTS")),
        "{failures:?}"
    );
}
