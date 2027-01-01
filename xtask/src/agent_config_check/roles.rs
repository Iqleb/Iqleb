use std::collections::BTreeSet;
use std::path::Path;

pub(super) use crate::agent_parity::extract_codex_instructions as extract_codex_developer_instructions;
use crate::agent_parity::split_claude_frontmatter;

pub(super) struct RolePairing {
    pub(super) claude_stem: &'static str,
    pub(super) codex_stems: &'static [&'static str],
}

pub(super) const ROLE_PAIRINGS: &[RolePairing] = &[
    RolePairing {
        claude_stem: "reviewer",
        codex_stems: &["code-reviewer", "verifier"],
    },
    RolePairing {
        claude_stem: "docs-truth",
        codex_stems: &["docs-truth"],
    },
    RolePairing {
        claude_stem: "windows-shell",
        codex_stems: &["windows-shell"],
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Vendor {
    Claude,
    Codex,
}

pub(super) struct RoleException {
    pub(super) stem: &'static str,
    pub(super) vendor: Vendor,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) why: &'static str,
}

pub(super) const ROLE_EXCEPTIONS: &[RoleException] = &[RoleException {
    stem: "planner",
    vendor: Vendor::Codex,
    why: "Codex-only: Claude Code's plan mode is native, not a delegated \
          agent (plan section 10.1/10.2; agent_parity.rs's AGENTS doc comment)",
}];

pub(super) const REQUIRED_CLAUDE_AGENT_FIELDS: &[&str] = &[
    "name",
    "description",
    "tools",
    "model",
    "effort",
    "maxTurns",
    "color",
];

pub(super) const REQUIRED_CODEX_AGENT_FIELDS: &[&str] = &[
    "name",
    "description",
    "model",
    "model_reasoning_effort",
    "sandbox_mode",
];

pub(super) fn check_role_file_structure(repo_root: &Path) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();

    let claude_dir = repo_root.join(".claude/agents");
    for stem in list_role_stems(&claude_dir, "md")? {
        let path = claude_dir.join(format!("{stem}.md"));
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        let frontmatter = match extract_claude_frontmatter(&content) {
            Ok(fm) => fm,
            Err(e) => {
                failures.push(format!("STRUCTURE  {}: {e}", path.display()));
                continue;
            }
        };
        for field in REQUIRED_CLAUDE_AGENT_FIELDS {
            if frontmatter_field_value(frontmatter, field)
                .unwrap_or("")
                .trim()
                .is_empty()
            {
                failures.push(format!(
                    "STRUCTURE  {}: missing or empty required field '{field}'",
                    path.display()
                ));
            }
        }
        if let Some(name) = frontmatter_field_value(frontmatter, "name") {
            if name != stem {
                failures.push(format!(
                    "STRUCTURE  {}: frontmatter name '{name}' does not match filename stem '{stem}'",
                    path.display()
                ));
            }
        }
    }

    let codex_dir = repo_root.join(".codex/agents");
    for stem in list_role_stems(&codex_dir, "toml")? {
        let path = codex_dir.join(format!("{stem}.toml"));
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("reading {}: {e}", path.display()))?;
        for field in REQUIRED_CODEX_AGENT_FIELDS {
            if toml_field_value(&content, field).unwrap_or("").is_empty() {
                failures.push(format!(
                    "STRUCTURE  {}: missing or empty required field '{field}'",
                    path.display()
                ));
            }
        }
        if let Err(e) = extract_codex_developer_instructions(&content) {
            failures.push(format!("STRUCTURE  {}: {e}", path.display()));
        }
        if let Some(name) = toml_field_value(&content, "name") {
            let expected = stem.replace('-', "_");
            if name != expected {
                failures.push(format!(
                    "STRUCTURE  {}: TOML name '{name}' does not match filename stem '{stem}' \
                     (expected '{expected}')",
                    path.display()
                ));
            }
        }
    }

    Ok(failures)
}

pub(super) fn check_role_matrix_completeness(repo_root: &Path) -> Result<Vec<String>, String> {
    let disk_claude = list_role_stems(&repo_root.join(".claude/agents"), "md")?;
    let disk_codex = list_role_stems(&repo_root.join(".codex/agents"), "toml")?;

    let expected_claude: BTreeSet<&str> = ROLE_PAIRINGS.iter().map(|p| p.claude_stem).collect();
    let expected_codex: BTreeSet<&str> = ROLE_PAIRINGS
        .iter()
        .flat_map(|p| p.codex_stems.iter().copied())
        .collect();
    let claude_excepted: BTreeSet<&str> = ROLE_EXCEPTIONS
        .iter()
        .filter(|e| e.vendor == Vendor::Claude)
        .map(|e| e.stem)
        .collect();
    let codex_excepted: BTreeSet<&str> = ROLE_EXCEPTIONS
        .iter()
        .filter(|e| e.vendor == Vendor::Codex)
        .map(|e| e.stem)
        .collect();

    let mut failures = Vec::new();

    for stem in &disk_claude {
        if !expected_claude.contains(stem.as_str()) && !claude_excepted.contains(stem.as_str()) {
            failures.push(format!(
                "ORPHAN ROLE  .claude/agents/{stem}.md: no pairing in ROLE_PAIRINGS and no \
                 ROLE_EXCEPTIONS entry — add one or the other"
            ));
        }
    }
    for stem in &disk_codex {
        if !expected_codex.contains(stem.as_str()) && !codex_excepted.contains(stem.as_str()) {
            failures.push(format!(
                "ORPHAN ROLE  .codex/agents/{stem}.toml: no pairing in ROLE_PAIRINGS and no \
                 ROLE_EXCEPTIONS entry — add one or the other"
            ));
        }
    }
    for stem in expected_claude.iter().chain(claude_excepted.iter()) {
        if !disk_claude.contains(*stem) {
            failures.push(format!(
                "STALE ROLE  .claude/agents/{stem}.md is registered in agent_config_check.rs \
                 but does not exist on disk"
            ));
        }
    }
    for stem in expected_codex.iter().chain(codex_excepted.iter()) {
        if !disk_codex.contains(*stem) {
            failures.push(format!(
                "STALE ROLE  .codex/agents/{stem}.toml is registered in agent_config_check.rs \
                 but does not exist on disk"
            ));
        }
    }

    Ok(failures)
}

pub(super) fn list_role_stems(dir: &Path, extension: &str) -> Result<BTreeSet<String>, String> {
    let mut stems = BTreeSet::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(stems),
        Err(e) => return Err(format!("reading {}: {e}", dir.display())),
    };
    for entry in entries {
        let path = entry
            .map_err(|e| format!("reading {} entry: {e}", dir.display()))?
            .path();
        if path.extension().and_then(|e| e.to_str()) == Some(extension) {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                stems.insert(stem.to_string());
            }
        }
    }
    Ok(stems)
}

pub(super) fn extract_claude_frontmatter(content: &str) -> Result<&str, String> {
    split_claude_frontmatter(content).map(|(frontmatter, _)| frontmatter)
}

pub(super) fn frontmatter_field_value<'a>(frontmatter: &'a str, field: &str) -> Option<&'a str> {
    let prefix = format!("{field}:");
    frontmatter
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .map(|value| value.trim().trim_matches('"'))
}

pub(super) fn toml_field_value<'a>(content: &'a str, field: &str) -> Option<&'a str> {
    let prefix = format!("{field} = \"");
    content
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|rest| rest.strip_suffix('"'))
}
