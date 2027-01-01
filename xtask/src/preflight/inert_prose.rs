use std::path::Path;
use std::process::{Command, Stdio};

use super::*;
use crate::pr_evidence::DIFF_SAFE_MARK;

pub(super) const AUDITED_GUIDES: &[&str] = &["docs/contributing/workflow/developer-commands.md"];
const RULE_FILES: &[&str] = &[
    "xtask/src/preflight/inert_prose.rs",
    "xtask/src/preflight/inert_prose_tests.rs",
];
pub(super) const KNOWN_LINES: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        "# docs/contributing/workflow/developer-commands.md#dependency-optimization.",
    ),
    (
        "scripts/bench-merge.mjs",
        r#"prose: ["docs/contributing/workflow/developer-commands.md"],"#,
    ),
    (
        "scripts/ci/node-suites.mjs",
        r#"export const PROSE_GUIDES = ["docs/contributing/workflow/developer-commands.md"];"#,
    ),
];
const REGULAR_FILE: &str = "100644";

pub(super) fn reason(
    repo_root: &Path,
    options: &Options,
    base: &Result<String, String>,
    diff: &Result<Vec<String>, String>,
) -> Option<String> {
    let gate = options.merged && options.affected && !options.all_steps;
    let linted = explicit_skip(options, "docs-lint").is_none();
    let base = base.as_ref().ok().filter(|_| gate && linted)?;
    let diff = diff.as_ref().ok().filter(|paths| !paths.is_empty())?;
    let audited = diff
        .iter()
        .all(|path| AUDITED_GUIDES.contains(&path.as_str()));
    (audited && clean(repo_root) && proven(repo_root, base))
        .then(|| format!("only inert contributor prose changed vs origin/main [{DIFF_SAFE_MARK}]"))
}

fn clean(repo_root: &Path) -> bool {
    let args = ["status", "--porcelain", "--untracked-files=all"];
    git_text(repo_root, &args).is_some_and(|status| status.is_empty())
}

fn unmentioned(repo_root: &Path, guide: &str) -> bool {
    let Some(name) = Path::new(guide).file_stem().and_then(|name| name.to_str()) else {
        return false;
    };
    let excluded = RULE_FILES.iter().map(|path| format!(":(exclude){path}"));
    let Ok(output) = Command::new("git")
        .current_dir(repo_root)
        .args(["grep", "-z", "-F", "-e", name, "HEAD", "--", "."])
        .arg(":(exclude)*.md")
        .args(excluded)
        .stdin(Stdio::null())
        .output()
    else {
        return false;
    };
    matches!(output.status.code(), Some(0 | 1))
        && String::from_utf8_lossy(&output.stdout)
            .lines()
            .all(known_line)
}

fn known_line(found: &str) -> bool {
    found
        .strip_prefix("HEAD:")
        .and_then(|found| found.split_once('\0'))
        .is_some_and(|(path, line)| KNOWN_LINES.contains(&(path, line.trim())))
}

fn proven(repo_root: &Path, base: &str) -> bool {
    let args = [
        "diff",
        "--raw",
        "-z",
        "--no-renames",
        "--no-abbrev",
        base,
        "HEAD",
        "--",
    ];
    let Some(raw) = git_text(repo_root, &args) else {
        return false;
    };
    let fields: Vec<&str> = raw.split_terminator('\0').collect();
    let (entries, rest) = fields.as_chunks::<2>();
    !entries.is_empty()
        && rest.is_empty()
        && entries
            .iter()
            .all(|[meta, path]| inert_change(repo_root, meta, path))
}

fn inert_change(repo_root: &Path, meta: &str, path: &str) -> bool {
    let eligible = AUDITED_GUIDES.contains(&path) && unmentioned(repo_root, path);
    let meta: Vec<&str> = meta.split(' ').collect();
    let [old_mode, new_mode, old, new, "M"] = meta[..] else {
        return false;
    };
    if !eligible || old_mode.trim_start_matches(':') != REGULAR_FILE || new_mode != REGULAR_FILE {
        return false;
    }
    let protected = |blob| {
        git_text(repo_root, &["cat-file", "blob", blob]).and_then(|text| protected_lines(&text))
    };
    protected(old).is_some_and(|before| protected(new) == Some(before))
}

pub(super) fn git_text(repo_root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .current_dir(repo_root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    String::from_utf8(output.stdout)
        .ok()
        .filter(|_| output.status.success())
}

fn protected_lines(text: &str) -> Option<Vec<String>> {
    if text.starts_with("---") {
        return None;
    }
    let mut protected = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut previous = "";
    for line in text.lines() {
        let body = line.trim_start_matches([' ', '\t', '>']);
        let mark = body.chars().next().filter(|mark| matches!(mark, '`' | '~'));
        let run = mark.map_or(0, |mark| body.len() - body.trim_start_matches(mark).len());
        let indent = &line[..line.len() - line.trim_start().len()];
        let underline = !line.trim().is_empty()
            && (line.trim().chars().all(|c| c == '=') || line.trim().chars().all(|c| c == '-'));
        if let Some((open, length)) = fence {
            protected.push(line.to_string());
            if mark == Some(open) && run >= length && body[run..].trim().is_empty() {
                fence = None;
            }
        } else if let Some(mark) = mark.filter(|_| run >= 3) {
            protected.push(line.to_string());
            fence = Some((mark, run));
        } else if line.contains("```") || line.contains("~~~") || opens_html(line) {
            return None;
        } else if underline {
            protected.extend([previous.to_string(), line.to_string()]);
        } else if indent.len() >= 4
            || indent.contains('\t')
            || body.starts_with('#')
            || line.trim_start().starts_with('>')
        {
            protected.push(line.to_string());
        }
        previous = line;
    }
    protected.extend(issue_references(text));
    fence.is_none().then_some(protected)
}

fn issue_references(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split('#').skip(1).filter_map(|after| {
        let word: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        word.starts_with(|c: char| c.is_ascii_digit())
            .then(|| format!("#{word}"))
    })
}

fn opens_html(line: &str) -> bool {
    let spans: Vec<&str> = line.split('`').collect();
    let unpaired = spans.len().is_multiple_of(2);
    spans.iter().enumerate().any(|(index, span)| {
        (unpaired || index % 2 == 0)
            && span.match_indices('<').any(|(at, _)| {
                span[at + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || "!?/".contains(c))
            })
    })
}
