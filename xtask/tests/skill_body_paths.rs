use crate::common::repo_root;

const ROOTS: &[&str] = &[
    "xtask/",
    "scripts/",
    "docs/",
    "core/",
    "cli/",
    "iqleb-image/",
];
const SKILL_DIRS: &[&str] = &[".agents/skills", ".claude/skills"];

fn skill_bodies() -> Vec<(String, String)> {
    let mut bodies = Vec::new();
    for dir in SKILL_DIRS {
        for entry in std::fs::read_dir(repo_root().join(dir)).unwrap() {
            let file = entry.unwrap().path().join("SKILL.md");
            if let Ok(text) = std::fs::read_to_string(&file) {
                bodies.push((file.display().to_string(), text));
            }
        }
    }
    bodies
}

fn repo_paths(text: &str) -> Vec<String> {
    text.split('`')
        .skip(1)
        .step_by(2)
        .flat_map(str::split_whitespace)
        .map(|token| token.trim_matches(|c: char| ",.;:()".contains(c)))
        .filter(|token| ROOTS.iter().any(|root| token.starts_with(root)))
        .filter(|token| !token.contains(|c: char| "*<>{}$|".contains(c)))
        .map(|token| token.split('#').next().unwrap().to_string())
        .collect()
}

#[test]
fn repo_paths_extracts_only_existing_style_roots() {
    let text =
        "see `xtask/src/a.rs`, then `cargo xtask gen`, `docs/ci.md#h` and `scripts/<n>.mjs` `src/y` scripts/bare.mjs";
    assert_eq!(repo_paths(text), ["xtask/src/a.rs", "docs/ci.md"]);
}

#[test]
fn every_repo_path_in_a_generated_skill_body_exists() {
    let bodies = skill_bodies();
    assert!(!bodies.is_empty());
    let missing: Vec<String> = bodies
        .iter()
        .flat_map(|(file, text)| {
            repo_paths(text)
                .into_iter()
                .filter(|path| !repo_root().join(path).exists())
                .map(move |path| format!("{file}: {path}"))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "skill paths that do not exist: {missing:#?}"
    );
}
