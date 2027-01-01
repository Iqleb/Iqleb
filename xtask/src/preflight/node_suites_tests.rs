use super::tests::git_fixture::git_in;
use super::*;
use std::collections::BTreeSet;

fn repo_suites(repo: &Path) -> Vec<String> {
    let output = Command::new("git")
        .args([
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            "*.test.mjs",
        ])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .split('\0')
        .filter(|path| !path.is_empty() && !path.split('/').any(|part| part == "node_modules"))
        .map(String::from)
        .collect()
}

fn unregistered(suites: &[String], registered: &[&str]) -> Result<(), String> {
    if suites.is_empty() {
        return Err("no tracked *.test.mjs file found; the suite listing is broken".into());
    }
    let registered: BTreeSet<&str> = registered.iter().copied().collect();
    let missing: Vec<&str> = suites
        .iter()
        .map(String::as_str)
        .filter(|suite| !registered.contains(suite))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "unregistered node test suites: {}; add each to NODE_SCRIPT_TESTS in xtask/src/preflight.rs, to the `node --test` list in the node-script-tests job of .github/workflows/ci.yml, and to the list in docs/ci/gates.md",
        missing.join(", ")
    ))
}

#[test]
fn every_tracked_node_suite_is_registered() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    unregistered(&repo_suites(&repo), NODE_SCRIPT_TESTS).unwrap();
}

#[test]
fn an_unregistered_suite_is_named_with_the_lists_to_edit() {
    let suites = vec![
        "scripts/a.test.mjs".to_string(),
        "scripts/b/c.test.mjs".to_string(),
    ];
    let error = unregistered(&suites, &["scripts/a.test.mjs"]).unwrap_err();
    assert!(error.contains("scripts/b/c.test.mjs"), "{error}");
    assert!(!error.contains("scripts/a.test.mjs"), "{error}");
    for list in [
        "NODE_SCRIPT_TESTS",
        ".github/workflows/ci.yml",
        "docs/ci/gates.md",
    ] {
        assert!(error.contains(list), "{error}");
    }
    assert!(unregistered(&suites, &["scripts/a.test.mjs", "scripts/b/c.test.mjs"]).is_ok());
}

#[test]
fn an_empty_suite_listing_is_an_error() {
    assert!(unregistered(&[], NODE_SCRIPT_TESTS).is_err());
}

#[test]
fn the_listing_finds_nested_suites_and_skips_node_modules() {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "-q"]);
    for path in [
        "a.test.mjs",
        "d/e/b.test.mjs",
        "node_modules/x/c.test.mjs",
        "d/f.mjs",
    ] {
        let file = repo.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }
    let mut found = repo_suites(repo.path());
    found.sort();
    assert_eq!(found, ["a.test.mjs", "d/e/b.test.mjs"]);
}
