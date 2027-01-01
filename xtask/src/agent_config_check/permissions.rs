use super::roles::toml_field_value;
use std::path::Path;

pub(super) const CODEX_SANDBOX_MODES: &[(&str, &str)] = &[
    ("planner", "read-only"),
    ("docs-truth", "workspace-write"),
    ("code-reviewer", "read-only"),
    ("verifier", "workspace-write"),
    ("windows-shell", "workspace-write"),
];

pub(super) fn check_codex_sandbox_mode(repo_root: &Path) -> Result<Vec<String>, String> {
    let dir = repo_root.join(".codex/agents");
    let mut failures = Vec::new();
    for &(stem, expected) in CODEX_SANDBOX_MODES {
        let path = dir.join(format!("{stem}.toml"));
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("reading {}: {e}", path.display())),
        };
        match toml_field_value(&content, "sandbox_mode") {
            Some(actual) if actual == expected => {}
            Some(actual) => failures.push(format!(
                "CODEX SANDBOX MODE  {}: sandbox_mode is \"{actual}\" but CODEX_SANDBOX_MODES \
                 expects \"{expected}\" — if this change is deliberate, update \
                 CODEX_SANDBOX_MODES to match",
                path.display()
            )),
            None => failures.push(format!(
                "CODEX SANDBOX MODE  {}: sandbox_mode field is missing",
                path.display()
            )),
        }
    }
    Ok(failures)
}
