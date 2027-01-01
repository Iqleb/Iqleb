use super::support::*;
use super::*;

#[test]
fn list_role_stems_finds_matching_extension_files_only() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("agents");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.md"), "").unwrap();
    std::fs::write(dir.join("b.md"), "").unwrap();
    std::fs::write(dir.join("c.toml"), "").unwrap();
    let stems = list_role_stems(&dir, "md").unwrap();
    assert_eq!(stems, BTreeSet::from(["a".to_string(), "b".to_string()]));
}

#[test]
fn list_role_stems_treats_a_missing_directory_as_zero_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("does-not-exist");
    assert_eq!(list_role_stems(&dir, "md").unwrap(), BTreeSet::new());
}

#[test]
fn extract_claude_frontmatter_returns_the_block_between_delimiters() {
    let content = "---\nname: x\ncolor: blue\n---\n\nBody text here.\n";
    assert_eq!(
        extract_claude_frontmatter(content).unwrap(),
        "name: x\ncolor: blue\n"
    );
}

#[test]
fn extract_claude_frontmatter_rejects_a_missing_opening_or_closing_delimiter() {
    assert!(extract_claude_frontmatter("no frontmatter here").is_err());
    assert!(extract_claude_frontmatter("---\nname: x\n").is_err());
}

#[test]
fn extract_codex_developer_instructions_finds_the_triple_quoted_block() {
    let content = "name = \"x\"\ndeveloper_instructions = \"\"\"\nHello.\n\"\"\"\n";
    assert_eq!(
        extract_codex_developer_instructions(content).unwrap(),
        "\nHello.\n"
    );
}

#[test]
fn frontmatter_field_value_trims_and_strips_one_layer_of_quotes() {
    let frontmatter = "name: x\ndescription: \"quoted value\"\ncolor: blue\n";
    assert_eq!(frontmatter_field_value(frontmatter, "name"), Some("x"));
    assert_eq!(
        frontmatter_field_value(frontmatter, "description"),
        Some("quoted value")
    );
    assert_eq!(frontmatter_field_value(frontmatter, "missing"), None);
}

#[test]
fn toml_field_value_does_not_confuse_a_field_with_a_prefix_of_another() {
    let content = "model = \"gpt-5.6-terra\"\nmodel_reasoning_effort = \"xhigh\"\n";
    assert_eq!(toml_field_value(content, "model"), Some("gpt-5.6-terra"));
    assert_eq!(
        toml_field_value(content, "model_reasoning_effort"),
        Some("xhigh")
    );
}

#[test]
fn check_role_file_structure_passes_for_a_well_formed_pair() {
    let tmp = tempfile::tempdir().unwrap();
    write_claude_agent(tmp.path(), "docs-truth");
    write_codex_agent(tmp.path(), "docs-truth", "docs_truth");
    assert_eq!(
        check_role_file_structure(tmp.path()).unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn check_role_file_structure_fails_when_a_required_claude_field_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".claude/agents");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("docs-truth.md"),
        "---\nname: docs-truth\n---\n\nBody.\n",
    )
    .unwrap();
    let failures = check_role_file_structure(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("required field 'description'")),
        "{failures:?}"
    );
}

#[test]
fn check_role_file_structure_fails_when_a_required_codex_field_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".codex/agents");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("docs-truth.toml"),
        "name = \"docs_truth\"\ndeveloper_instructions = \"\"\"\nBody.\n\"\"\"\n",
    )
    .unwrap();
    let failures = check_role_file_structure(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("required field 'sandbox_mode'")),
        "{failures:?}"
    );
}

#[test]
fn check_role_file_structure_fails_when_claude_name_does_not_match_filename_stem() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join(".claude/agents");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("docs-truth.md"),
        "---\nname: wrong-name\ndescription: d\ntools: Read\nmodel: sonnet\n\
         effort: max\nmaxTurns: 10\ncolor: blue\n---\n\nBody.\n",
    )
    .unwrap();
    let failures = check_role_file_structure(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("does not match filename stem")),
        "{failures:?}"
    );
}

#[test]
fn check_role_file_structure_fails_when_codex_name_does_not_match_underscored_stem() {
    let tmp = tempfile::tempdir().unwrap();
    write_codex_agent(tmp.path(), "windows-shell", "wrong_name");
    let failures = check_role_file_structure(tmp.path()).unwrap();
    assert!(
        failures
            .iter()
            .any(|f| f.contains("does not match filename stem")),
        "{failures:?}"
    );
}
