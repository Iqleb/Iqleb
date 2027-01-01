use std::path::Path;

use super::impact_shadow::{report, results_json};
use super::*;

fn outcomes(results: &[StepResult]) -> Vec<String> {
    let parsed: serde_json::Value = serde_json::from_str(&results_json(results)).unwrap();
    parsed
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            format!(
                "{}={}",
                entry["name"].as_str().unwrap(),
                entry["outcome"].as_str().unwrap()
            )
        })
        .collect()
}

#[test]
fn every_outcome_maps_to_pass_fail_or_skip() {
    assert_eq!(
        outcomes(&[
            StepResult::untimed("fmt", Outcome::Pass),
            StepResult::untimed("clippy", Outcome::Fail),
            StepResult::untimed("disk", Outcome::Blocked("full".to_string())),
            StepResult::untimed("deny", Outcome::Skip("no manifest".to_string())),
            StepResult::untimed("test (threads: 4)", Outcome::Carried("line".to_string())),
        ]),
        [
            "fmt=pass",
            "clippy=fail",
            "disk=fail",
            "deny=skip",
            "test (threads: 4)=pass"
        ]
    );
}

#[test]
fn a_test_run_narrowed_to_xtask_is_not_a_comparison() {
    let narrowed = StepResult::untimed("test-workspace", Outcome::Skip("diff-safe".to_string()));
    assert_eq!(
        outcomes(&[
            narrowed,
            StepResult::untimed("test (threads: 4)", Outcome::Pass)
        ]),
        ["test-workspace=skip", "test (threads: 4)=skip"]
    );
}

fn repo_with_recorder(body: &str) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    let dir = repo.path().join("scripts/ci");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("change-impact.mjs"), body).unwrap();
    repo
}

const RECORDER: &str = "import { readFileSync, writeFileSync } from 'node:fs';\n\
writeFileSync('seen.json', JSON.stringify([process.argv.slice(2), JSON.parse(readFileSync(0, 'utf8'))]));\n";

fn seen(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join("seen.json")).ok()
}

fn base() -> Result<String, String> {
    Ok("base-sha".to_string())
}

#[test]
fn the_recorder_receives_the_revisions_and_outcomes() {
    let repo = repo_with_recorder(RECORDER);
    let warning = report(
        repo.path(),
        "head-sha",
        &base(),
        &[StepResult::untimed("fmt", Outcome::Pass)],
    );
    assert_eq!(warning, None);
    let seen = seen(repo.path()).unwrap();
    for part in ["record", "base-sha", "head-sha", r#""name":"fmt""#] {
        assert!(seen.contains(part), "{part}: {seen}");
    }
}

#[test]
fn a_recorder_that_fails_or_a_missing_base_only_warns() {
    let repo = repo_with_recorder("process.exit(1);\n");
    let warning = report(repo.path(), "head", &base(), &[]).unwrap();
    assert!(warning.contains("did not run"), "{warning}");
    let warning = report(repo.path(), "head", &Err("offline".to_string()), &[]).unwrap();
    assert!(warning.contains("no base revision"), "{warning}");
}

#[test]
fn only_the_full_profile_records_and_the_verdict_is_unchanged() {
    let repo = repo_with_recorder(RECORDER);
    let passed = [StepResult::untimed("fmt", Outcome::Pass)];
    assert!(finish(Profile::Fast, repo.path(), "head", &base(), &passed).is_ok());
    assert_eq!(seen(repo.path()), None);
    assert!(finish(Profile::Full, repo.path(), "head", &base(), &passed).is_ok());
    assert!(seen(repo.path()).is_some());
}
