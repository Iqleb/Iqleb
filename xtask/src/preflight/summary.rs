use std::path::Path;
use std::process::Command;

use super::*;

pub(super) fn command_stdout(repo_root: &Path, program: &str, args: &[&str]) -> String {
    Command::new(program)
        .current_dir(repo_root)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "(unavailable)".to_string())
}

pub(super) fn print_versions(repo_root: &Path) {
    for (label, program) in [("rustc", "rustc"), ("pnpm", pnpm_program())] {
        println!(
            "{label}: {}",
            command_stdout(repo_root, program, &["--version"])
        );
    }
    println!();
}

pub(super) fn summary_heading(profile: Profile) -> &'static str {
    match profile {
        Profile::Fast => "=== fast development-check summary — not PR evidence ===",
        Profile::Full => "=== preflight summary — paste this into the PR body ===",
    }
}

pub(super) fn print_summary(
    profile: Profile,
    repo_root: &Path,
    head: &str,
    base: &str,
    results: &[StepResult],
) {
    let mut summary = format!("ROOT  {}\nHEAD  {head}\n", repo_root.display());
    for r in results {
        let line = match &r.outcome {
            Outcome::Pass => format!(
                "PASS  {}  ({})",
                r.name,
                step_timing::elapsed_label(r.elapsed_secs, r.build_secs)
            ),
            Outcome::Fail => format!("FAIL  {}", r.name),
            Outcome::Blocked(reason) => format!("FAIL  {}  — {reason}", r.name),
            Outcome::Carried(line) => crate::pr_evidence::carried_line(line),
            Outcome::Skip(reason) => format!("SKIP  {}  — {reason}", r.name),
        };
        summary.push_str(&line);
        summary.push('\n');
        for detail in &r.detail {
            summary.push_str(detail);
            summary.push('\n');
        }
    }
    println!("\n{}\n{summary}", summary_heading(profile));
    if profile == Profile::Full {
        crate::pr_evidence::save_summary(repo_root, head, base, &summary);
    }
}
