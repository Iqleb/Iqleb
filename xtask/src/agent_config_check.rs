//! Validates agent configuration structure and parity across supported vendors.

use std::path::Path;

mod context_ignore;
mod hooks;
mod permissions;
mod roles;
#[cfg(test)]
mod tests;

use context_ignore::check_ai_context_ignore;
use hooks::{
    check_hook_script_paths_exist, check_protected_file_hook_wiring,
    check_protected_path_deny_coverage,
};
use permissions::check_codex_sandbox_mode;
use roles::{check_role_file_structure, check_role_matrix_completeness, list_role_stems};

const USAGE: &str = "\
usage: cargo xtask agent-config-check

Parses every tracked .claude/agents/*.md and .codex/agents/*.toml role file
for required fields and a filename-matching name, and confirms the role
matrix reconciles across vendors (every file is either paired or a
documented exception, and every pairing/exception still points at a real
file). Also checks each Codex agent's sandbox_mode against its documented
table, confirms both vendors' guard-files hooks still import the shared
protected-file classifier, checks that the minimum protected-path deny
coverage holds in Claude's settings, confirms every hook script any
vendor's config promises to run actually exists on disk, and checks that
every AI context ignore entry exists, has a Read deny rule in Claude's
settings, and is listed in docs/contributing/ai-context-ignore.md. Takes
no flags. Does not check hook payload/result *content* schemas (already
covered by .claude/hooks/smoke.mjs and .codex/hooks/smoke.mjs) or
model/effort policy.
Exits non-zero and names any drift.";

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if let Some(flag) = args.first() {
        return Err(format!("unknown flag '{flag}'\n{USAGE}"));
    }
    let repo_root = &crate::repo_root()?;

    let claude_count = list_role_stems(&repo_root.join(".claude/agents"), "md")?.len();
    let codex_count = list_role_stems(&repo_root.join(".codex/agents"), "toml")?.len();

    let failures = check_all(repo_root)?;
    if failures.is_empty() {
        println!(
            "agent-config-check: {claude_count} Claude + {codex_count} Codex role files parse \
             with valid structure, the role matrix reconciles with zero unaccounted-for files, \
             Codex's per-agent sandbox_mode matches its \
             documented table, both guard-files hooks import the shared protected-file \
             classifier, the minimum protected-path deny coverage holds in Claude's settings, \
             every vendor's promised hook scripts exist on disk, and the AI context ignore \
             list is denied, present, and documented"
        );
        Ok(())
    } else {
        for failure in &failures {
            eprintln!("{failure}\n");
        }
        Err(format!("{} issue(s) found — see above", failures.len()))
    }
}

fn check_all(repo_root: &Path) -> Result<Vec<String>, String> {
    let mut failures = check_role_file_structure(repo_root)?;
    failures.extend(check_ai_context_ignore(repo_root)?);
    failures.extend(check_role_matrix_completeness(repo_root)?);
    failures.extend(check_codex_sandbox_mode(repo_root)?);
    failures.extend(check_protected_file_hook_wiring(repo_root)?);
    failures.extend(check_protected_path_deny_coverage(repo_root)?);
    failures.extend(check_hook_script_paths_exist(repo_root)?);
    Ok(failures)
}
