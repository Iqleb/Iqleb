use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::*;

const SCRIPT: &str = "scripts/ci/change-impact.mjs";

pub(super) fn results_json(results: &[StepResult]) -> String {
    let narrowed = results.iter().any(|r| r.name == "test-workspace");
    let entries: Vec<_> = results
        .iter()
        .map(|result| {
            let outcome = match result.outcome {
                Outcome::Fail | Outcome::Blocked(_) => "fail",
                Outcome::Skip(_) => "skip",
                _ if narrowed && result.name.split(' ').next() == Some("test") => "skip",
                Outcome::Pass | Outcome::Carried(_) => "pass",
            };
            serde_json::json!({ "name": result.name, "outcome": outcome })
        })
        .collect();
    serde_json::Value::from(entries).to_string()
}

pub(super) fn report(
    repo_root: &Path,
    head: &str,
    base: &Result<String, String>,
    results: &[StepResult],
) -> Option<String> {
    let Ok(base) = base else {
        return Some(
            "impact shadow (advisory): no base revision, nothing was recorded".to_string(),
        );
    };
    let ran = Command::new("node")
        .current_dir(repo_root)
        .args([SCRIPT, "record", "--base", base, "--head", head])
        .stdin(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(results_json(results).as_bytes())?;
            }
            child.wait()
        });
    (!ran.is_ok_and(|status| status.success()))
        .then(|| format!("impact shadow (advisory): {SCRIPT} did not run; nothing was recorded"))
}
