use std::path::Path;
use std::sync::atomic::Ordering;

use super::*;

pub(super) type PlanFn<'a> = dyn Fn(&Path, &str, &str) -> Result<TestPlan, String> + 'a;

pub(super) fn check_with(
    repo: &Path,
    base: &str,
    head: &str,
    steps: &[Step],
    planner: Option<&PlanFn>,
    runner: &dyn Fn(&Path, &Step) -> Outcome,
) -> Result<Checked, String> {
    let head_sha = rev_parse(repo, &format!("{head}^{{commit}}"))?;
    let base_sha = rev_parse(repo, &format!("origin/{base}^{{commit}}"))?;
    let worktree = add_worktree(repo, &base_sha)?;
    let dir = worktree.dir.as_path();
    let merge = ["merge", "--no-commit", "--no-ff", &head_sha];
    if git_with_env(dir, &merge, &batch::MERGE_IDENTITY).is_err() {
        let conflicts = git(dir, &["diff", "--name-only", "--diff-filter=U"])?;
        if conflicts.is_empty() {
            return Err(format!("merging {head_sha} into {base_sha} failed"));
        }
        return Ok(Checked::Conflict(
            conflicts.lines().map(str::to_string).collect(),
        ));
    }
    let tree = git(dir, &["write-tree"])?;
    let merging = git(dir, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok();
    let plan = planner
        .map(|planner| planner(dir, &base_sha, &head_sha))
        .transpose()?;
    let restore: &[&str] = &["merge", "--abort"];
    let steps = applicable_steps(dir, &base_sha, steps)?;
    let (ran, findings, _) = run_steps(
        dir,
        &steps,
        plan.as_ref(),
        runner,
        merging.then_some(restore),
    )?;
    Ok(Checked::Done {
        base_sha,
        head_sha,
        tree,
        findings,
        plan,
        ran,
    })
}

pub(super) fn add_worktree<'a>(repo: &'a Path, base_sha: &str) -> Result<Worktree<'a>, String> {
    let common = git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    remove_stale_worktrees(repo, Path::new(&common));
    let dir = Path::new(&common).join(format!(
        "{WORKTREE_PREFIX}{}-{}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    ));
    git(
        repo,
        &[
            "worktree",
            "add",
            "--detach",
            &dir.to_string_lossy(),
            base_sha,
        ],
    )?;
    Ok(Worktree { repo, dir })
}

pub(super) fn run_steps(
    dir: &Path,
    steps: &[Step],
    plan: Option<&TestPlan>,
    runner: &dyn Fn(&Path, &Step) -> Outcome,
    restore: Option<&[&str]>,
) -> Result<(usize, Vec<Finding>, Vec<Timing>), String> {
    let mut timings = Vec::new();
    let outcomes: Vec<(&Step, Outcome)> = steps
        .iter()
        .chain(plan.iter().flat_map(|plan| &plan.steps))
        .map(|step| {
            let started = std::time::Instant::now();
            let outcome = runner(dir, step);
            timings.push(Timing {
                step: step.name,
                ok: outcome.ok,
                seconds: started.elapsed().as_secs_f64(),
            });
            (step, outcome)
        })
        .collect();
    let ran = outcomes
        .iter()
        .map(|(_, outcome)| passed_and_failed(&outcome.output))
        .sum();
    let failed: Vec<(&Step, Outcome)> = outcomes
        .into_iter()
        .filter(|(_, outcome)| !outcome.ok)
        .collect();
    let keyed = |step: &Step, output: &str| step_output(step, dir, output);
    let mut findings = Vec::new();
    if let (Some(restore), false) = (restore, failed.is_empty()) {
        git(dir, restore)?;
    }
    for (step, merged) in failed {
        let mut log = format!("== {} on the merged tree ==\n{}", step.name, merged.output);
        let (verdict, keys) = if restore.is_some() {
            let base_outcome = runner(dir, step);
            log.push_str(&format!(
                "== {} on the base ==\n{}",
                step.name, base_outcome.output
            ));
            let base_output = (!base_outcome.ok).then(|| keyed(step, &base_outcome.output));
            classify(&keyed(step, &merged.output), base_output.as_deref())
        } else {
            (
                Verdict::Inherited,
                failure_keys(&keyed(step, &merged.output)),
            )
        };
        let path = dir.with_file_name(format!("iqleb-merge-check-{}.log", step.name));
        findings.push(Finding {
            step: step.name,
            verdict,
            tail: if keys.is_empty() {
                output_tail(&merged.output)
            } else {
                Vec::new()
            },
            keys,
            log: std::fs::write(&path, log).is_ok().then_some(path),
        });
    }
    Ok((ran, findings, timings))
}

pub(super) fn output_tail(output: &str) -> Vec<String> {
    let lines: Vec<&str> = output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..]
        .iter()
        .map(|line| line.to_string())
        .collect()
}
