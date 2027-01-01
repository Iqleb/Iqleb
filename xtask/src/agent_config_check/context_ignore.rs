use serde_json::Value;
use std::path::Path;

pub(super) const AI_CONTEXT_IGNORE: &[&str] = &[
    "core/fuzz/corpus/**",
    "core/fonts/**",
    "THIRD-PARTY-NOTICES.md",
    "Cargo.lock",
];

pub(super) const AI_CONTEXT_IGNORE_DOC: &str = "docs/contributing/ai-context-ignore.md";

pub(super) fn check_ai_context_ignore(repo_root: &Path) -> Result<Vec<String>, String> {
    let settings_path = repo_root.join(".claude/settings.json");
    let settings = std::fs::read_to_string(&settings_path)
        .map_err(|e| format!("reading {}: {e}", settings_path.display()))?;
    let parsed: Value = serde_json::from_str(&settings)
        .map_err(|e| format!("parsing {}: {e}", settings_path.display()))?;
    let denied = parsed["permissions"]["deny"].as_array();
    let doc_path = repo_root.join(AI_CONTEXT_IGNORE_DOC);
    let doc = std::fs::read_to_string(&doc_path)
        .map_err(|e| format!("reading {}: {e}", doc_path.display()))?;

    let mut failures = Vec::new();
    for &entry in AI_CONTEXT_IGNORE {
        let rule = format!("Read(/{entry})");
        if !denied.is_some_and(|rules| rules.iter().any(|item| *item == rule)) {
            failures.push(format!(
                "AI CONTEXT IGNORE  {}: missing a {rule} deny rule",
                settings_path.display()
            ));
        }
        let target = entry.strip_suffix("/**").unwrap_or(entry);
        if !repo_root.join(target).exists() {
            failures.push(format!(
                "AI CONTEXT IGNORE  {entry}: {target} does not exist — remove the entry"
            ));
        }
        if !doc.contains(&format!("| `{entry}` |")) {
            failures.push(format!(
                "AI CONTEXT IGNORE  {}: has no table row for `{entry}`",
                doc_path.display()
            ));
        }
    }
    Ok(failures)
}
