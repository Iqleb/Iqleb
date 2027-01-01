use super::*;

pub(super) fn write_claude_agent(root: &Path, stem: &str) {
    let dir = root.join(".claude/agents");
    std::fs::create_dir_all(&dir).unwrap();
    let frontmatter = format!(
        "name: {stem}\ndescription: d\ntools: Read\nmodel: sonnet\neffort: max\nmaxTurns: 10\ncolor: blue\n"
    );
    std::fs::write(
        dir.join(format!("{stem}.md")),
        format!("---\n{frontmatter}---\n\nBody.\n"),
    )
    .unwrap();
}

pub(super) fn write_codex_agent_with_sandbox_mode(
    root: &Path,
    stem: &str,
    name: &str,
    sandbox_mode: &str,
) {
    let dir = root.join(".codex/agents");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{stem}.toml")),
        format!(
            "name = \"{name}\"\ndescription = \"d\"\nmodel = \"m\"\n\
             model_reasoning_effort = \"xhigh\"\nsandbox_mode = \"{sandbox_mode}\"\n\
             developer_instructions = \"\"\"\nBody.\n\"\"\"\n"
        ),
    )
    .unwrap();
}

pub(super) fn write_codex_agent(root: &Path, stem: &str, name: &str) {
    write_codex_agent_with_sandbox_mode(root, stem, name, "read-only");
}

pub(super) fn write_claude_settings(root: &Path, deny: &[&str]) {
    let dir = root.join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("settings.json"),
        format!(
            "{{\n  \"permissions\": {{\n    \"allow\": [],\n    \"deny\": {deny:?}\n  }}\n}}\n"
        ),
    )
    .unwrap();
}

pub(super) type ClaudeHookGroup<'a> = (&'a str, Option<&'a str>, &'a [(&'a str, u64)]);

pub(super) fn write_claude_hooks(root: &Path, groups: &[ClaudeHookGroup]) {
    let dir = root.join(".claude");
    std::fs::create_dir_all(&dir).unwrap();
    let group_strs: Vec<String> = groups
        .iter()
        .map(|(event, matcher, entries)| {
            let matcher_field = matcher
                .map(|m| format!("\"matcher\": \"{m}\", "))
                .unwrap_or_default();
            let entry_strs: Vec<String> = entries
                .iter()
                .map(|(script, timeout)| {
                    format!(
                        "{{\"type\": \"command\", \"command\": \"node\", \
                         \"args\": [\"{script}\"], \"timeout\": {timeout}}}"
                    )
                })
                .collect();
            format!(
                "\"{event}\": [{{{matcher_field}\"hooks\": [{}]}}]",
                entry_strs.join(", ")
            )
        })
        .collect();
    std::fs::write(
        dir.join("settings.json"),
        format!("{{\n  \"hooks\": {{{}}}\n}}\n", group_strs.join(", ")),
    )
    .unwrap();
}
