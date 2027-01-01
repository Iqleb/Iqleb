use super::*;

fn is_single_sentence(description: &str) -> bool {
    description.ends_with('.') && !description[..description.len() - 1].contains(". ")
}

#[test]
fn every_description_is_one_sentence_under_the_length_cap() {
    const MAX_DESCRIPTION_CHARS: usize = 119;
    for skill in SKILLS {
        assert!(
            skill.description.len() <= MAX_DESCRIPTION_CHARS,
            "{}'s description is {} chars, over the {MAX_DESCRIPTION_CHARS}-char cap",
            skill.name,
            skill.description.len()
        );
        assert!(
            is_single_sentence(skill.description),
            "{}'s description must be exactly one sentence ending in a period",
            skill.name
        );
    }
}

#[test]
fn skill_names_are_unique_and_render_is_deterministic() {
    let mut seen = std::collections::HashSet::new();
    for skill in SKILLS {
        assert!(
            seen.insert(skill.name),
            "duplicate skill name {}",
            skill.name
        );
        assert_eq!(render_agents_skill_md(skill), render_agents_skill_md(skill));
        assert_eq!(render_claude_skill_md(skill), render_claude_skill_md(skill));
        assert_eq!(render_openai_yaml(skill), render_openai_yaml(skill));
    }
}

#[test]
fn generated_skill_files_are_up_to_date() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for skill in SKILLS {
        for (path, rendered) in skill_outputs(&repo_root, skill) {
            let existing = std::fs::read_to_string(&path).unwrap_or_else(|e| {
                panic!(
                    "reading {}: {e} — run `cargo xtask gen-agent-skills` and commit it",
                    path.display()
                )
            });
            assert!(
                same_content(&existing, &rendered),
                "{} is stale — rerun `cargo xtask gen-agent-skills`",
                path.display()
            );
        }
    }
}

#[test]
fn skills_leave_the_actions_state_to_docs_ci() {
    let mut problems = Vec::new();
    for skill in SKILLS {
        let name = skill.name;
        let fields = [
            skill.description,
            skill.short_description,
            skill.default_prompt,
            skill.claude_extra,
            skill.body,
        ];
        let text = fields.join(" ");
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = text.to_lowercase();
        for state in [
            "`build`",
            "build check",
            "is live",
            "is disabled",
            "are disabled",
            "minimal mode",
            "actions is",
            "actions are",
        ] {
            if lower.contains(state) {
                problems.push(format!("{name} states the Actions state: {state:?}"));
            }
        }
        if ["finish", "pr-ready"].contains(&name) && !text.contains("`Live checks` line") {
            problems.push(format!("{name} does not name the `Live checks` line"));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}
