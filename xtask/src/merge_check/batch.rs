use std::path::Path;

use super::*;

pub(super) type BatchPlanFn<'a> = dyn Fn(&Path, &str, &[String]) -> Result<TestPlan, String> + 'a;

const MERGE_NAME: &str = "iqleb-merge-check";
const MERGE_EMAIL: &str = "merge-check@iqleb.invalid";
pub(super) const MERGE_IDENTITY: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", MERGE_NAME),
    ("GIT_AUTHOR_EMAIL", MERGE_EMAIL),
    ("GIT_COMMITTER_NAME", MERGE_NAME),
    ("GIT_COMMITTER_EMAIL", MERGE_EMAIL),
];

#[derive(Debug)]
pub(super) enum Batched {
    Conflict {
        head: String,
        with: String,
        files: Vec<String>,
    },
    Done {
        tree: String,
        findings: Vec<Finding>,
        plan: Option<TestPlan>,
        ran: usize,
        timings: Vec<Timing>,
    },
}

#[derive(Debug)]
pub(super) struct Resolved {
    pub(super) base_sha: String,
    pub(super) shas: Vec<String>,
    pub(super) skipped: Vec<String>,
}

pub(super) fn resolve_heads(repo: &Path, base: &str, heads: &[String]) -> Result<Resolved, String> {
    let base_sha = rev_parse(repo, &format!("origin/{base}^{{commit}}"))?;
    let mut shas: Vec<String> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for head in heads {
        let sha = rev_parse(repo, &format!("{head}^{{commit}}")).map_err(|_| {
            format!("head {head} is not available locally; run `git fetch origin {head}` first")
        })?;
        if shas.contains(&sha) || skipped.contains(&sha) {
            return Err(format!("duplicate head {sha}"));
        }
        if git(repo, &["merge-base", "--is-ancestor", &sha, &base_sha]).is_ok() {
            skipped.push(sha);
        } else {
            shas.push(sha);
        }
    }
    if shas.is_empty() {
        return Err(format!(
            "no head to merge: every head is already in origin/{base}"
        ));
    }
    Ok(Resolved {
        base_sha,
        shas,
        skipped,
    })
}

pub(super) fn behind_lines(
    repo: &Path,
    base: &str,
    base_sha: &str,
    shas: &[String],
) -> Result<Vec<String>, String> {
    let mut lines = vec![format!("base {}", short(base_sha))];
    for sha in shas {
        let behind = git(
            repo,
            &["rev-list", "--count", &format!("{sha}..{base_sha}")],
        )?;
        lines.push(format!(
            "{} behind origin/{base}: {behind} commits",
            short(sha)
        ));
    }
    Ok(lines)
}

pub(super) fn short(sha: &str) -> &str {
    &sha[..sha.len().min(8)]
}

pub(super) fn fetch_missing_heads(
    repo: &Path,
    heads: &[String],
    fetch: &dyn Fn(&[&str]) -> Result<(), String>,
) -> Result<(), String> {
    let missing: Vec<&String> = heads
        .iter()
        .filter(|head| rev_parse(repo, &format!("{head}^{{commit}}")).is_err())
        .collect();
    for head in missing {
        fetch(&["fetch", "--end-of-options", "origin", head])?;
    }
    Ok(())
}

pub(super) fn merge_run(
    repo: &Path,
    base: &str,
    base_sha: &str,
    heads: &[String],
    steps: &[Step],
    planner: Option<&BatchPlanFn>,
    runner: &dyn Fn(&Path, &Step) -> Outcome,
) -> Result<Batched, String> {
    let worktree = add_worktree(repo, base_sha)?;
    let dir = worktree.dir.as_path();
    for (index, head) in heads.iter().enumerate() {
        let message = format!("Merge {head}");
        let args = [
            "-c",
            "commit.gpgsign=false",
            "merge",
            "--no-ff",
            "--no-verify",
            "-m",
            &message,
            head,
        ];
        if git_with_env(dir, &args, &MERGE_IDENTITY).is_err() {
            let files = git(dir, &["diff", "--name-only", "--diff-filter=U"])?;
            if files.is_empty() {
                return Err(format!("merging {head} into {base_sha} failed"));
            }
            let files: Vec<String> = files.lines().map(str::to_string).collect();
            let with = conflict_partner(dir, base, base_sha, &heads[..index], &files)?;
            return Ok(Batched::Conflict {
                head: head.clone(),
                with,
                files,
            });
        }
    }
    let tree = git(dir, &["rev-parse", "HEAD^{tree}"])?;
    let plan = planner
        .map(|planner| planner(dir, base_sha, heads))
        .transpose()?;
    let restore = ["checkout", "--detach", "--force", base_sha];
    let steps = applicable_steps(dir, base_sha, steps)?;
    let (ran, findings, timings) = run_steps(dir, &steps, plan.as_ref(), runner, Some(&restore))?;
    Ok(Batched::Done {
        tree,
        findings,
        plan,
        ran,
        timings,
    })
}

pub(super) fn conflict_partner(
    dir: &Path,
    base: &str,
    base_sha: &str,
    earlier: &[String],
    files: &[String],
) -> Result<String, String> {
    for head in earlier {
        let merge_base = git(dir, &["merge-base", base_sha, head])?;
        let touched = git(dir, &["diff", "--name-only", &merge_base, head])?;
        if touched.lines().any(|line| files.iter().any(|f| f == line)) {
            return Ok(head.clone());
        }
    }
    Ok(format!("origin/{base}"))
}

pub(super) fn introduced(findings: &[Finding]) -> Option<&Finding> {
    findings.iter().find(|f| f.verdict == Verdict::Introduced)
}

pub(super) fn bisect(
    repo: &Path,
    base: &str,
    base_sha: &str,
    heads: &[String],
    steps: &[Step],
    planner: Option<&BatchPlanFn>,
    runner: &dyn Fn(&Path, &Step) -> Outcome,
) -> Result<(String, usize), String> {
    let (mut passing, mut failing, mut runs) = (0, heads.len(), 0);
    while failing - passing > 1 {
        let middle = passing + (failing - passing) / 2;
        runs += 1;
        let run = merge_run(
            repo,
            base,
            base_sha,
            &heads[..middle],
            steps,
            planner,
            runner,
        )?;
        match run {
            Batched::Done { findings, .. } if introduced(&findings).is_none() => passing = middle,
            Batched::Done { .. } => failing = middle,
            Batched::Conflict { head, .. } => {
                return Err(format!("bisect: {head} conflicts in a prefix that merged"))
            }
        }
    }
    Ok((heads[failing - 1].clone(), runs))
}

pub(super) fn batch_report(
    repo: &Path,
    args: &BatchArgs,
    steps: &[Step],
    planner: Option<&BatchPlanFn>,
    runner: &dyn Fn(&Path, &Step) -> Outcome,
    body_runner: &BodyFn,
) -> Result<(Vec<String>, u8), String> {
    let base = args.base.as_str();
    let Resolved {
        base_sha,
        shas,
        skipped,
    } = resolve_heads(repo, base, &args.heads)?;
    let mut lines = vec![format!("base: origin/{base} {base_sha}")];
    lines.extend(behind_lines(repo, base, &base_sha, &shas)?);
    lines.extend(
        skipped
            .iter()
            .map(|sha| format!("skipped {sha}: already in origin/{base}")),
    );
    let run = merge_run(repo, base, &base_sha, &shas, steps, planner, runner)?;
    let (tree, findings, plan, ran, timings) = match run {
        Batched::Conflict { head, with, files } => {
            lines.push(format!(
                "batch conflict: {head} with {with} in {}",
                files.join(" ")
            ));
            return Ok((lines, EXIT_CONFLICT));
        }
        Batched::Done {
            tree,
            findings,
            plan,
            ran,
            timings,
        } => (tree, findings, plan, ran, timings),
    };
    lines.extend(timing_lines(&timings));
    let mut all = steps.to_vec();
    let complete = plan.as_ref().is_none_or(|plan| plan.complete);
    match plan {
        None if args.full => {
            lines.extend(finding_lines(&all, &findings));
            lines.push(format!("skipped by --full: {FULL_SKIPPED}"));
            lines.push("note: --full runs the whole per-crate test set; fuzz smoke, GUI and Windows are not run, so run the full preflight for those".to_string());
        }
        None => {
            lines.extend(finding_lines(&all, &findings));
            lines.push("note: lint-class steps only; cargo test is not run, so a pass is not full evidence".to_string());
        }
        Some(plan) => {
            all.extend(plan.steps);
            lines.extend(finding_lines(&all, &findings));
            lines.push(plan.note);
            if plan.complete && ran > 0 {
                lines.push(format!("tests: {ran} ran"));
            }
            lines.push("selected tests only; the full preflight is not replaced".to_string());
        }
    }
    let failed = introduced(&findings).map(|finding| finding.step);
    if complete || failed.is_some() {
        let verdict = failed.map_or("PASS".to_string(), |step| format!("FAIL {step}"));
        lines.push(format!(
            "BATCH {}+{}: merged tree {tree}, heads {}, {verdict}",
            short(&base_sha),
            shas.len(),
            shas.join(" ")
        ));
    }
    let mut code = exit_code_with_plan(&findings, complete);
    for (head, body) in args.heads.iter().zip(&args.pr_bodies) {
        let head_sha = rev_parse(repo, &format!("{head}^{{commit}}"))?;
        if skipped.contains(&head_sha) {
            continue;
        }
        let (body_lines, next) = body_report(repo, body, &head_sha, &base_sha, code, body_runner)?;
        lines.push(format!("head {head_sha}"));
        lines.extend(body_lines);
        code = next;
    }
    if failed.is_some() && args.bisect {
        let (culprit, runs) = bisect(repo, base, &base_sha, &shas, steps, planner, runner)?;
        lines.push(format!(
            "bisect: {culprit} introduced the failure ({runs} extra runs)"
        ));
        let others: Vec<&str> = shas
            .iter()
            .map(String::as_str)
            .filter(|sha| *sha != culprit)
            .collect();
        if !others.is_empty() {
            lines.push(format!(
                "bisect: rerun the other heads as their own batch: cargo xtask merge-check --batch {}",
                others.join(" ")
            ));
        }
    }
    Ok((lines, code))
}

pub(super) fn expect_tree(repo: &Path, base: &str, expected: &str) -> Result<(String, u8), String> {
    let actual = rev_parse(repo, &format!("origin/{base}^{{tree}}"))?;
    if actual.starts_with(expected) {
        Ok((format!("tree matches: origin/{base} {actual}"), 0))
    } else {
        Ok((
            format!(
                "tree differs: origin/{base} {actual}, batch {expected}; another merge landed, rerun the batch"
            ),
            EXIT_INTRODUCED,
        ))
    }
}
