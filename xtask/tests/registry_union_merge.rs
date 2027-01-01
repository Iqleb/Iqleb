use std::path::Path;
use std::process::{Command, Stdio};

use crate::common::repo_root;

const REGISTRIES: &[&str] = &[
    "core/tests/integration.rs",
    "core/tests/integration_archives.rs",
    "core/tests/integration_columnar.rs",
    "core/tests/integration_documents.rs",
    "core/tests/integration_markup.rs",
    "core/tests/integration_media.rs",
    "core/tests/integration_spreadsheets.rs",
    "core/tests/integration_text.rs",
    "cli/tests/integration.rs",
    "iqleb-image/tests/integration.rs",
    "xtask/tests/integration.rs",
];

fn git(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn registration(name: &str) -> String {
    format!("#[path = \"{name}.rs\"]\nmod {name};\n")
}

fn registry_text(names: &[&str]) -> String {
    names.iter().map(|name| registration(name)).collect()
}

fn merge_result(registry: &str, base: &[&str], ours: &[&str], theirs: &[&str]) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("integration.rs");
    std::fs::write(
        root.join(".gitattributes"),
        std::fs::read_to_string(repo_root().join(".gitattributes"))
            .unwrap()
            .replace(registry, "integration.rs"),
    )
    .unwrap();
    std::fs::write(&file, registry_text(base)).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "base"]);
    for (name, names) in [("ours", ours), ("theirs", theirs)] {
        git(root, &["checkout", "-q", "-b", name, "main"]);
        std::fs::write(&file, registry_text(names)).unwrap();
        git(root, &["commit", "-q", "-am", name]);
    }
    git(root, &["checkout", "-q", "ours"]);
    let merged = git(root, &["merge", "-q", "-m", "merge", "theirs"])
        .status
        .success();
    (merged, std::fs::read_to_string(&file).unwrap())
}

#[test]
fn registries_merge_adjacent_additions_keeping_both() {
    for registry in REGISTRIES {
        let (merged, text) =
            merge_result(registry, &["a", "z"], &["a", "b1", "z"], &["a", "b2", "z"]);
        assert!(merged, "{registry} conflicts");
        for name in ["a", "b1", "b2", "z"] {
            assert_eq!(
                text.matches(&registration(name)).count(),
                1,
                "{registry} {name}"
            );
        }
    }
}

#[test]
fn registries_use_the_union_driver() {
    let output = Command::new("git")
        .args(["check-attr", "merge", "--"])
        .args(REGISTRIES)
        .current_dir(repo_root())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        text.matches(": merge: union").count(),
        REGISTRIES.len(),
        "{text}"
    );
}

#[test]
fn registries_keep_a_module_added_twice_at_different_places_so_the_compiler_rejects_it() {
    for registry in REGISTRIES {
        let (merged, text) = merge_result(
            registry,
            &["a", "m", "z"],
            &["a", "dup", "m", "z"],
            &["a", "m", "dup", "z"],
        );
        assert!(merged, "{registry} conflicts");
        assert_eq!(text.matches(&registration("dup")).count(), 2, "{registry}");
    }
}

#[test]
fn registries_resurrect_a_deleted_module_next_to_another_addition() {
    for registry in REGISTRIES {
        let (merged, text) = merge_result(
            registry,
            &["a", "m", "z"],
            &["a", "z"],
            &["a", "m", "n", "z"],
        );
        assert!(merged, "{registry} conflicts");
        assert_eq!(text, registry_text(&["a", "m", "n", "z"]), "{registry}");
    }
}

#[test]
fn registries_merge_an_identical_addition_at_the_same_place_once() {
    for registry in REGISTRIES {
        let (merged, text) = merge_result(
            registry,
            &["a", "z"],
            &["a", "dup", "z"],
            &["a", "dup", "z"],
        );
        assert!(merged, "{registry} conflicts");
        assert_eq!(text, registry_text(&["a", "dup", "z"]), "{registry}");
    }
}
