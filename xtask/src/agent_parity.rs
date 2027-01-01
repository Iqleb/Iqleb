use std::path::{Path, PathBuf};

const USAGE: &str = "\
usage: cargo xtask agent-parity

Checks that the facts in FACTS (xtask/src/agent_parity.rs) — specific error
codes, commands, and phrases shared between a .claude/agents/*.md file and
its .codex/agents/*.toml counterpart(s) — are present on both sides. Takes no
flags. Also confirms .codex/agents/planner.toml carries the verdict sentence
every role shares, since planner has no Claude-side counterpart to check it
against. Exits non-zero and names any drift.";

const VERDICT_SENTENCE: &str =
    "End your output with one line: `Verdict: pass`, `Verdict: fail`, or `Verdict: blocked`.";

struct Fact {
    agent: &'static str,
    token: &'static str,
    why: &'static str,
    codex_only: Option<&'static str>,
}

pub(crate) struct AgentFiles {
    pub(crate) agent: &'static str,
    pub(crate) codex_stems: &'static [&'static str],
}

pub(crate) const AGENTS: &[AgentFiles] = &[
    AgentFiles {
        agent: "reviewer",
        codex_stems: &["code-reviewer", "verifier"],
    },
    AgentFiles {
        agent: "docs-truth",
        codex_stems: &["docs-truth"],
    },
    AgentFiles {
        agent: "windows-shell",
        codex_stems: &["windows-shell"],
    },
];

const FACTS: &[Fact] = &[
    Fact {
        agent: "reviewer",
        token: "Do not edit, generate, stage, commit, or check out",
        why: "the no-edits rule must survive in both — a reviewer that quietly starts editing is not a review",
        codex_only: Some("code-reviewer"),
    },
    Fact {
        agent: "reviewer",
        token: "file:line",
        why: "findings must cite a location the author can jump to",
        codex_only: Some("code-reviewer"),
    },
    Fact {
        agent: "reviewer",
        token: "unnecessary complexity or length against AGENTS.md's conciseness rule",
        why: "review must flag over-engineering, not just correctness/security",
        codex_only: Some("code-reviewer"),
    },
    Fact {
        agent: "reviewer",
        token: "instead of a separate test file in the associated test folder",
        why: "review must flag test code added to an implementation file",
        codex_only: Some("code-reviewer"),
    },
    Fact {
        agent: "reviewer",
        token: "changes an existing test's expected values without a stated reason under `## Tests changed`",
        why: "review must flag a test expectation changed so that it passes",
        codex_only: Some("code-reviewer"),
    },
    Fact {
        agent: "reviewer",
        token: "a PR whose own verification names a regression the PR does not fix, and an unmet criterion with no numbered issue",
        why: "review must flag an unfixed regression and an unmet criterion without an issue",
        codex_only: Some("code-reviewer"),
    },
    Fact {
        agent: "reviewer",
        token: "cargo xtask preflight --merged",
        why: "the exact command verification depends on, not a paraphrase of it",
        codex_only: Some("verifier"),
    },
    Fact {
        agent: "reviewer",
        token: "each claim as CONFIRMED",
        why: "the CONFIRMED/REFUTED/UNVERIFIABLE report contract",
        codex_only: Some("verifier"),
    },
    Fact {
        agent: "reviewer",
        token: "assume nothing is what it claims",
        why: "the killed-session incident's lesson — the reason to distrust a confident-looking artifact, not just the procedure for checking one",
        codex_only: Some("verifier"),
    },
    Fact {
        agent: "docs-truth",
        token: "docs/ci.md",
        why: "the CI-status single-source-of-truth pointer",
        codex_only: None,
    },
    Fact {
        agent: "docs-truth",
        token: "sole owner",
        why: "docs/ci.md's authority over Actions status must be stated, not just implied",
        codex_only: None,
    },
    Fact {
        agent: "docs-truth",
        token: "Read-only by default",
        why: "the default-safe posture must survive on both surfaces, not just one",
        codex_only: None,
    },
    Fact {
        agent: "docs-truth",
        token: "explicitly grants edit scope for a deliberate documentation-fix pass",
        why: "the exact condition that lifts read-only mode must match, not just the label",
        codex_only: None,
    },
    Fact {
        agent: "windows-shell",
        token: "Start-Process -Wait -PassThru",
        why: "iqleb-app.exe is a windowed-subsystem binary; a bare invocation swallows the real exit code",
        codex_only: None,
    },
    Fact {
        agent: "windows-shell",
        token: "0x80073CFB",
        why: "the exact HRESULT re-registration fails with — what someone actually greps the error for",
        codex_only: None,
    },
    Fact {
        agent: "windows-shell",
        token: "4551",
        why: "the Smart App Control os-error code, easily mistaken for antivirus/EDR without it",
        codex_only: None,
    },
    Fact {
        agent: "reviewer",
        token: VERDICT_SENTENCE,
        why: "both vendors end every role report with the same verdict line",
        codex_only: None,
    },
    Fact {
        agent: "docs-truth",
        token: VERDICT_SENTENCE,
        why: "both vendors end every role report with the same verdict line",
        codex_only: None,
    },
    Fact {
        agent: "windows-shell",
        token: VERDICT_SENTENCE,
        why: "both vendors end every role report with the same verdict line",
        codex_only: None,
    },
];

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if let Some(flag) = args.first() {
        return Err(format!("unknown flag '{flag}'\n{USAGE}"));
    }

    let repo_root = &crate::repo_root()?;

    let total_facts = FACTS.len() + 1;

    let failures = check_all(repo_root)?;
    if failures.is_empty() {
        println!(
            "agent-parity: {} facts hold across {} agents, and planner's standalone verdict-sentence fact holds",
            FACTS.len(),
            AGENTS.len()
        );
        Ok(())
    } else {
        for failure in &failures {
            eprintln!("{failure}\n");
        }
        Err(format!(
            "{} of {} facts have drifted — see above",
            failures.len(),
            total_facts
        ))
    }
}

fn check_all(repo_root: &Path) -> Result<Vec<String>, String> {
    let mut failures = check_with(repo_root, AGENTS, FACTS)?;
    failures.extend(check_planner_verdict_sentence(repo_root)?);
    Ok(failures)
}

fn check_planner_verdict_sentence(repo_root: &Path) -> Result<Vec<String>, String> {
    let path = repo_root.join(".codex/agents/planner.toml");
    let raw =
        std::fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    let body = extract_codex_instructions(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    let normalized = normalize(body);
    let token = normalize(VERDICT_SENTENCE);

    if normalized.contains(&token) {
        Ok(Vec::new())
    } else {
        Ok(vec![format!(
            "MISSING  planner: \"{VERDICT_SENTENCE}\" not found in {}\n  \
             why: both vendors end every role report with the same verdict line",
            path.display()
        )])
    }
}

fn check_with(
    repo_root: &Path,
    agents: &[AgentFiles],
    facts: &[Fact],
) -> Result<Vec<String>, String> {
    let mut failures = Vec::new();

    for agent_files in agents {
        let claude_path: PathBuf = repo_root
            .join(".claude/agents")
            .join(format!("{}.md", agent_files.agent));

        let claude_raw = std::fs::read_to_string(&claude_path)
            .map_err(|e| format!("reading {}: {e}", claude_path.display()))?;
        let (_, claude_body) = split_claude_frontmatter(&claude_raw)
            .map_err(|e| format!("{}: {e}", claude_path.display()))?;
        let claude_norm = normalize(claude_body);

        let codex_bodies = agent_files
            .codex_stems
            .iter()
            .map(|&stem| {
                let codex_path: PathBuf =
                    repo_root.join(".codex/agents").join(format!("{stem}.toml"));
                let codex_raw = std::fs::read_to_string(&codex_path)
                    .map_err(|e| format!("reading {}: {e}", codex_path.display()))?;
                let codex_body = extract_codex_instructions(&codex_raw)
                    .map_err(|e| format!("{}: {e}", codex_path.display()))?;
                Ok::<_, String>((stem, codex_path, normalize(codex_body)))
            })
            .collect::<Result<Vec<_>, _>>()?;

        for fact in facts.iter().filter(|f| f.agent == agent_files.agent) {
            let token = normalize(fact.token);
            let in_claude = claude_norm.contains(&token);

            let targets = match fact.codex_only {
                Some(stem) => codex_bodies.iter().filter(|(s, _, _)| *s == stem).collect(),
                None => codex_bodies.iter().collect::<Vec<_>>(),
            };

            for (_, codex_path, codex_norm) in targets {
                let in_codex = codex_norm.contains(&token);
                let missing = match (in_claude, in_codex) {
                    (false, true) => claude_path.display().to_string(),
                    (true, false) => codex_path.display().to_string(),
                    (false, false) => {
                        format!("{} and {}", claude_path.display(), codex_path.display())
                    }
                    (true, true) => continue,
                };
                failures.push(format!(
                    "MISSING  {}: \"{}\" not found in {missing}\n  why: {}",
                    agent_files.agent, fact.token, fact.why
                ));
            }
        }
    }

    Ok(failures)
}

pub(crate) fn split_claude_frontmatter(content: &str) -> Result<(&str, &str), String> {
    let rest = content
        .strip_prefix("---\r\n")
        .or_else(|| content.strip_prefix("---\n"))
        .ok_or("expected frontmatter opening '---' on the first line")?;

    let mut consumed = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']) == "---" {
            return Ok((&rest[..consumed], &rest[consumed + line.len()..]));
        }
        consumed += line.len();
    }
    Err("expected a closing '---' line ending the frontmatter".to_string())
}

pub(crate) fn extract_codex_instructions(content: &str) -> Result<&str, String> {
    const MARKER: &str = "developer_instructions = \"\"\"";
    let after_marker = content
        .find(MARKER)
        .map(|i| i + MARKER.len())
        .ok_or("developer_instructions = \"\"\" not found")?;
    let rest = &content[after_marker..];
    let end = rest
        .find("\"\"\"")
        .ok_or("no closing \"\"\" after developer_instructions")?;
    Ok(&rest[..end])
}

fn normalize(text: &str) -> String {
    let without_markup: String = text
        .replace("**", "")
        .chars()
        .filter(|&c| c != '`')
        .collect();
    without_markup
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_markdown_noise_and_collapses_whitespace() {
        assert_eq!(normalize("**bold** and `code`"), "bold and code");
        assert_eq!(normalize("a\n\nb   c\r\nd"), "a b c d");
        assert_eq!(
            normalize("  leading and trailing  "),
            "leading and trailing"
        );
    }

    #[test]
    fn split_claude_frontmatter_strips_frontmatter_or_rejects_a_missing_one() {
        let content = "---\nname: x\ncolor: blue\n---\n\nBody text here.\nSecond line.\n";
        let (_, body) = split_claude_frontmatter(content).unwrap();
        assert_eq!(body.trim(), "Body text here.\nSecond line.");
        assert!(split_claude_frontmatter("no frontmatter here").is_err());
    }

    #[test]
    fn extract_codex_instructions_reads_the_block_or_rejects_a_missing_field() {
        let content =
            "name = \"x\"\ndeveloper_instructions = \"\"\"\nDo the thing.\nAnd this.\n\"\"\"\n";
        let body = extract_codex_instructions(content).unwrap();
        assert_eq!(body.trim(), "Do the thing.\nAnd this.");
        assert!(extract_codex_instructions("name = \"x\"\n").is_err());
    }

    #[test]
    fn every_fact_names_a_real_agent_and_codex_stem() {
        for fact in FACTS {
            let agent_files = AGENTS
                .iter()
                .find(|a| a.agent == fact.agent)
                .unwrap_or_else(|| {
                    panic!(
                        "FACTS references unknown agent '{}' — typo, or AGENTS is missing an entry",
                        fact.agent
                    )
                });
            if let Some(stem) = fact.codex_only {
                assert!(
                    agent_files.codex_stems.contains(&stem),
                    "FACTS entry for '{}' has codex_only '{stem}', which is not one of its codex_stems {:?} — typo?",
                    fact.agent,
                    agent_files.codex_stems
                );
            }
        }
    }

    fn write_fixture_pair(root: &Path, name: &str, claude_body: &str, codex_body: &str) {
        write_fixture_multi(root, name, claude_body, &[(name, codex_body)]);
    }

    #[test]
    fn check_with_passes_when_the_token_is_on_both_sides() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_pair(
            tmp.path(),
            "solo-agent",
            "Never do the dangerous thing.",
            "Never do the dangerous thing, ever, under any circumstance.",
        );
        let agents = [AgentFiles {
            agent: "solo-agent",
            codex_stems: &["solo-agent"],
        }];
        let facts = [Fact {
            agent: "solo-agent",
            token: "Never do the dangerous thing",
            why: "test",
            codex_only: None,
        }];
        let failures = check_with(tmp.path(), &agents, &facts).unwrap();
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn check_with_fails_when_the_token_is_missing_from_one_side() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_pair(
            tmp.path(),
            "solo-agent",
            "Never do the dangerous thing.",
            "Be careful in general.",
        );
        let agents = [AgentFiles {
            agent: "solo-agent",
            codex_stems: &["solo-agent"],
        }];
        let facts = [Fact {
            agent: "solo-agent",
            token: "Never do the dangerous thing",
            why: "test",
            codex_only: None,
        }];
        let failures = check_with(tmp.path(), &agents, &facts).unwrap();
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("solo-agent.toml"), "{}", failures[0]);
        assert!(failures[0].contains("why: test"), "{}", failures[0]);
    }

    #[test]
    fn check_with_fails_when_the_token_is_missing_from_both_sides() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_pair(tmp.path(), "solo-agent", "Unrelated.", "Also unrelated.");
        let agents = [AgentFiles {
            agent: "solo-agent",
            codex_stems: &["solo-agent"],
        }];
        let facts = [Fact {
            agent: "solo-agent",
            token: "Never do the dangerous thing",
            why: "test",
            codex_only: None,
        }];
        let failures = check_with(tmp.path(), &agents, &facts).unwrap();
        assert_eq!(failures.len(), 1);
        assert!(
            failures[0].contains("solo-agent.md and") && failures[0].contains("solo-agent.toml"),
            "{}",
            failures[0]
        );
    }

    fn write_fixture_multi(
        root: &Path,
        claude_stem: &str,
        claude_body: &str,
        codex_files: &[(&str, &str)],
    ) {
        let claude_dir = root.join(".claude/agents");
        let codex_dir = root.join(".codex/agents");
        std::fs::create_dir_all(&claude_dir).unwrap();
        std::fs::create_dir_all(&codex_dir).unwrap();
        std::fs::write(
            claude_dir.join(format!("{claude_stem}.md")),
            format!("---\nname: {claude_stem}\n---\n\n{claude_body}\n"),
        )
        .unwrap();
        for (stem, body) in codex_files {
            std::fs::write(
                codex_dir.join(format!("{stem}.toml")),
                format!("name = \"{stem}\"\ndeveloper_instructions = \"\"\"\n{body}\n\"\"\"\n"),
            )
            .unwrap();
        }
    }

    #[test]
    fn check_with_scopes_a_codex_only_fact_to_its_named_stem() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_multi(
            tmp.path(),
            "dual-agent",
            "Mode A text with the marker phrase. Mode B text too.",
            &[
                ("dual-agent-a", "Mode A text with the marker phrase."),
                ("dual-agent-b", "Mode B text, no marker here."),
            ],
        );
        let agents = [AgentFiles {
            agent: "dual-agent",
            codex_stems: &["dual-agent-a", "dual-agent-b"],
        }];
        let facts = [Fact {
            agent: "dual-agent",
            token: "marker phrase",
            why: "test",
            codex_only: Some("dual-agent-a"),
        }];
        let failures = check_with(tmp.path(), &agents, &facts).unwrap();
        assert!(
            failures.is_empty(),
            "fact scoped to dual-agent-a must not require the token in dual-agent-b: {failures:?}"
        );
    }

    #[test]
    fn check_with_reports_the_specific_codex_stem_when_a_scoped_fact_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        write_fixture_multi(
            tmp.path(),
            "dual-agent",
            "Mode A text with the marker phrase. Mode B text too.",
            &[
                ("dual-agent-a", "Mode A text, marker phrase missing here."),
                ("dual-agent-b", "Mode B text."),
            ],
        );
        let agents = [AgentFiles {
            agent: "dual-agent",
            codex_stems: &["dual-agent-a", "dual-agent-b"],
        }];
        let facts = [Fact {
            agent: "dual-agent",
            token: "the marker phrase",
            why: "test",
            codex_only: Some("dual-agent-a"),
        }];
        let failures = check_with(tmp.path(), &agents, &facts).unwrap();
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("dual-agent-a.toml"), "{}", failures[0]);
    }

    #[test]
    fn agent_parity_facts_hold_on_the_real_tree() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("xtask has a parent directory");
        let failures = check_all(repo_root)
            .unwrap_or_else(|e| panic!("agent-parity errored instead of reporting drift: {e}"));
        assert!(
            failures.is_empty(),
            "agent-parity facts have drifted — run `cargo xtask agent-parity` for details:\n{}",
            failures.join("\n")
        );
    }

    fn write_planner_fixture(root: &Path, body: &str) {
        let codex_dir = root.join(".codex/agents");
        std::fs::create_dir_all(&codex_dir).unwrap();
        std::fs::write(
            codex_dir.join("planner.toml"),
            format!("name = \"planner\"\ndeveloper_instructions = \"\"\"\n{body}\n\"\"\"\n"),
        )
        .unwrap();
    }

    #[test]
    fn check_planner_verdict_sentence_passes_when_the_sentence_is_present() {
        let tmp = tempfile::tempdir().unwrap();
        write_planner_fixture(
            tmp.path(),
            &format!("Some plan text. {VERDICT_SENTENCE} More text."),
        );
        let failures = check_planner_verdict_sentence(tmp.path()).unwrap();
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn check_planner_verdict_sentence_fails_when_the_sentence_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        write_planner_fixture(tmp.path(), "Some unrelated plan text.");
        let failures = check_planner_verdict_sentence(tmp.path()).unwrap();
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("planner.toml"), "{}", failures[0]);
    }
}
