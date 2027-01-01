use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

pub(super) const PROTECTED_FILE_IMPORT: &str =
    "import { protectedFileReason } from \"../../.agents/policy/changed-files.mjs\";";

pub(super) const SHARED_GUARD_FILES_HOOK: &str = "scripts/agent-hooks/guard-files.mjs";

pub(super) const SHARED_GUARD_FILES_IMPORT: &str =
    "import { runGuardHook } from \"../../scripts/agent-hooks/guard-files.mjs\";";

pub(super) const GUARD_FILES_HOOKS: &[&str] = &[
    ".claude/hooks/guard-files.mjs",
    ".codex/hooks/guard-files.mjs",
];

pub(super) fn check_protected_file_hook_wiring(repo_root: &Path) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();
    let shared_path = repo_root.join(SHARED_GUARD_FILES_HOOK);
    let shared_content = std::fs::read_to_string(&shared_path)
        .map_err(|e| format!("reading {}: {e}", shared_path.display()))?;
    if !shared_content.contains(PROTECTED_FILE_IMPORT) {
        failures.push(format!(
            "HOOK WIRING  {}: does not import protectedFileReason from \
             .agents/policy/changed-files.mjs, the shared cross-platform-tested classifier",
            shared_path.display()
        ));
    }
    for hook in GUARD_FILES_HOOKS {
        let path = repo_root.join(hook);
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        if !content.contains(SHARED_GUARD_FILES_IMPORT) {
            failures.push(format!(
                "HOOK WIRING  {}: does not import runGuardHook from \
                 {SHARED_GUARD_FILES_HOOK}",
                path.display()
            ));
        }
    }
    Ok(failures)
}

pub(super) const PROTECTED_PATH_DENY_PAIRS: &[(&str, &str)] = &[
    ("CHANGELOG.md", "Edit"),
    ("Cargo.lock", "Edit"),
    ("src/formats.generated.ts", "Edit"),
    ("dev-cert/**", "Read"),
    ("dev-cert/**", "Edit"),
];

pub(super) fn check_protected_path_deny_coverage(repo_root: &Path) -> Result<Vec<String>, String> {
    let claude_path = repo_root.join(".claude/settings.json");
    let claude_content = std::fs::read_to_string(&claude_path)
        .map_err(|e| format!("reading {}: {e}", claude_path.display()))?;

    let settings: Value = serde_json::from_str(&claude_content)
        .map_err(|e| format!("parsing {}: {e}", claude_path.display()))?;
    let denied = settings["permissions"]["deny"].as_array();

    let mut failures = Vec::new();
    for &(path, verb) in PROTECTED_PATH_DENY_PAIRS {
        let rule = format!("{verb}(/{path})");
        if !denied.is_some_and(|denied| denied.iter().any(|entry| *entry == rule)) {
            failures.push(format!(
                "PROTECTED PATH DENY  {}: missing a {verb}(...) deny rule for {path}",
                claude_path.display()
            ));
        }
    }
    Ok(failures)
}

pub(super) const CLAUDE_HOOK_EVENTS: &[&str] =
    &["SessionStart", "PostToolUse", "PreToolUse", "Stop"];

pub(super) fn path_basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(super) fn parse_claude_hook_scripts(content: &str) -> Vec<String> {
    let mut scripts = Vec::new();
    let Ok(root) = serde_json::from_str::<Value>(content) else {
        return scripts;
    };
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else {
        return scripts;
    };
    for &event in CLAUDE_HOOK_EVENTS {
        let Some(groups) = hooks.get(event).and_then(Value::as_array) else {
            continue;
        };
        for group in groups {
            let Some(entries) = group.get("hooks").and_then(Value::as_array) else {
                continue;
            };
            for entry in entries {
                let first_arg = entry
                    .get("args")
                    .and_then(Value::as_array)
                    .and_then(|args| args.first())
                    .and_then(Value::as_str);
                let script_path =
                    first_arg.or_else(|| entry.get("command").and_then(Value::as_str));
                let Some(script_path) = script_path else {
                    continue;
                };
                scripts.push(path_basename(script_path).to_string());
            }
        }
    }
    scripts
}

pub(super) const CODEX_HOOK_SCRIPTS: &[&str] = &[
    "session-start.mjs",
    "guard-files.mjs",
    "guard-merge.mjs",
    "fmt-rust.mjs",
    "gate-changed.mjs",
];

pub(super) fn check_hook_script_paths_exist(repo_root: &Path) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();

    let claude_path = repo_root.join(".claude/settings.json");
    let claude_content = std::fs::read_to_string(&claude_path)
        .map_err(|e| format!("reading {}: {e}", claude_path.display()))?;
    let claude_scripts: BTreeSet<String> = parse_claude_hook_scripts(&claude_content)
        .into_iter()
        .collect();
    for script in &claude_scripts {
        let path = repo_root.join(".claude/hooks").join(script);
        if !path.is_file() {
            failures.push(format!(
                "HOOK SCRIPT PATH  {}: registered in {} but does not exist",
                path.display(),
                claude_path.display()
            ));
        }
    }

    for script in CODEX_HOOK_SCRIPTS {
        let path = repo_root.join(".codex/hooks").join(script);
        if !path.is_file() {
            failures.push(format!(
                "HOOK SCRIPT PATH  {}: listed in CODEX_HOOK_SCRIPTS but does not exist",
                path.display()
            ));
        }
    }

    Ok(failures)
}
