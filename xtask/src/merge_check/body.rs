use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use super::*;

pub(super) type BodyFn<'a> = dyn Fn(&[String], &str) -> Outcome + 'a;

const BODY_SCRIPT: &str = "scripts/ci/pr-body-check.mjs";
const BASE_MISMATCH: &str = "Evidence Base ";
const BASE_LAG: &str = "- Base lag: ";
const REVIEW: &str = "REVIEW ";

pub(super) fn node_body_check(repo: &Path, args: &[String], stdin: &str) -> Outcome {
    run_program("node", repo, args, stdin)
}

pub(super) fn run_program(program: &str, repo: &Path, args: &[String], stdin: &str) -> Outcome {
    let result = Command::new(program)
        .current_dir(repo)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut pipe) = child.stdin.take() {
                let _ = pipe.write_all(stdin.as_bytes());
            }
            child.wait_with_output()
        });
    match result {
        Ok(output) => Outcome {
            ok: output.status.success(),
            output: format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        },
        Err(error) => Outcome {
            ok: false,
            output: format!("failed to run {program}: {error}"),
        },
    }
}

fn body_defects(
    repo: &Path,
    body: &str,
    head_sha: &str,
    base_sha: &str,
    runner: &BodyFn,
) -> Result<Vec<String>, String> {
    let files = changed_paths(repo, &format!("{base_sha}...{head_sha}"))?;
    let checkout = add_worktree(repo, head_sha)?;
    let mut args: Vec<String> = [
        BODY_SCRIPT,
        "--body",
        body,
        "--head",
        head_sha,
        "--base",
        base_sha,
        "--files",
        "-",
    ]
    .map(String::from)
    .to_vec();
    args.extend([
        "--root".to_string(),
        checkout.dir.to_string_lossy().into_owned(),
    ]);
    let outcome = runner(&args, &format!("{}\n", files.join("\n")));
    let mut defects = Vec::new();
    let mut explained = false;
    for line in outcome
        .output
        .lines()
        .filter(|line| !line.trim().is_empty())
    {
        if is_hint(line.trim()) {
            defects.push(line.trim().to_string());
        } else if !outcome.ok {
            if tolerated(repo, line, body, head_sha, base_sha, &files)? {
                explained = true;
            } else {
                defects.push(line.trim().to_string());
            }
        }
    }
    if !outcome.ok && !explained && !blocks(&defects) {
        defects.push("pr-body-check failed without a defect line".to_string());
    }
    Ok(defects)
}

fn is_hint(line: &str) -> bool {
    line.starts_with(REVIEW)
}

fn tolerated(
    repo: &Path,
    line: &str,
    body: &str,
    head_sha: &str,
    base_sha: &str,
    files: &[String],
) -> Result<bool, String> {
    let Some(rest) = line.strip_prefix(BASE_MISMATCH) else {
        return Ok(false);
    };
    let token = rest.split_whitespace().next().unwrap_or("");
    let Ok(evidence) = rev_parse(repo, &format!("{token}^{{commit}}")) else {
        return Ok(false);
    };
    if git(repo, &["merge-base", "--is-ancestor", &evidence, head_sha]).is_err() {
        return Ok(false);
    }
    if base_lag_accepts(body) {
        return Ok(true);
    }
    let incoming = changed_paths(repo, &format!("{evidence}..{base_sha}"))?;
    Ok(!incoming.iter().any(|path| files.contains(path)))
}

fn base_lag_accepts(body_file: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(body_file) else {
        return false;
    };
    let mut lines = text.lines().filter(|line| line.starts_with(BASE_LAG));
    let (Some(line), None) = (lines.next(), lines.next()) else {
        return false;
    };
    let Some((overlapping, passed)) = parse_base_lag(&line[BASE_LAG.len()..]) else {
        return false;
    };
    overlapping == 0 || passed
}

fn parse_base_lag(rest: &str) -> Option<(usize, bool)> {
    let (commits, rest) = rest.split_once(" commits, ")?;
    commits.parse::<usize>().ok()?;
    let (overlapping, rest) = rest.split_once(" overlapping files (.rs or manifest overlap: ")?;
    let overlapping = overlapping.parse().ok()?;
    let (_, rest) = rest.split_once("; merge-check passed: ")?;
    let passed = match rest.strip_suffix(')')? {
        "yes" => true,
        "no" => false,
        _ => return None,
    };
    Some((overlapping, passed))
}

fn changed_paths(repo: &Path, range: &str) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .current_dir(repo)
        .args(["diff", "--name-only", "-z", range])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("failed to run `git diff --name-only {range}`: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "`git diff --name-only {range}` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let paths: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect();
    match paths.iter().find(|path| path.contains('\n')) {
        Some(path) => Err(format!(
            "changed path {path:?} contains a newline, which pr-body-check --files cannot carry; rename it"
        )),
        None => Ok(paths),
    }
}

pub(super) fn body_path(file: &str) -> Result<String, String> {
    let bytes =
        std::fs::read(file).map_err(|e| format!("--pr-body {file}: cannot read it: {e}"))?;
    if bytes.is_empty() {
        return Err(format!("--pr-body {file}: the file is empty"));
    }
    if std::str::from_utf8(&bytes).is_err() {
        return Err(format!("--pr-body {file}: the file is not valid UTF-8"));
    }
    std::path::absolute(file)
        .map(|path| path.to_string_lossy().into_owned())
        .map_err(|e| format!("--pr-body {file}: cannot resolve it: {e}"))
}

pub(super) fn absolute_bodies(command: Invocation) -> Result<Invocation, String> {
    Ok(match command {
        Invocation::Single {
            head,
            base,
            tests,
            pr_body,
        } => Invocation::Single {
            head,
            base,
            tests,
            pr_body: pr_body.as_deref().map(body_path).transpose()?,
        },
        Invocation::Batch(mut batch) => {
            batch.pr_bodies = batch
                .pr_bodies
                .iter()
                .map(|file| body_path(file))
                .collect::<Result<_, _>>()?;
            Invocation::Batch(batch)
        }
        other => other,
    })
}

pub(super) fn body_report(
    repo: &Path,
    body: &str,
    head_sha: &str,
    base_sha: &str,
    code: u8,
    runner: &BodyFn,
) -> Result<(Vec<String>, u8), String> {
    let defects = body_defects(repo, body, head_sha, base_sha, runner)?;
    Ok((body_lines(&defects), body_exit(code, &defects)))
}

pub(super) fn single_body(
    repo: &Path,
    head: &str,
    base: &str,
    body: Option<&str>,
    code: u8,
    runner: &BodyFn,
) -> Result<(Vec<String>, u8), String> {
    let Some(body) = body.filter(|_| code != EXIT_CONFLICT) else {
        return Ok((Vec::new(), code));
    };
    let resolve = |name: &str| rev_parse(repo, &format!("{name}^{{commit}}"));
    let (head_sha, base_sha) = (resolve(head)?, resolve(&format!("origin/{base}"))?);
    body_report(repo, body, &head_sha, &base_sha, code, runner)
}

fn body_lines(defects: &[String]) -> Vec<String> {
    let mut lines = vec!["PR BODY".to_string()];
    lines.extend(defects.iter().map(|defect| format!("  {defect}")));
    lines.push(if blocks(defects) {
        "NOT MERGEABLE: PR body".to_string()
    } else {
        "pr-body-check: ok".to_string()
    });
    lines
}

fn blocks(defects: &[String]) -> bool {
    defects.iter().any(|defect| !is_hint(defect))
}

fn body_exit(code: u8, defects: &[String]) -> u8 {
    if code == 0 && blocks(defects) {
        EXIT_INTRODUCED
    } else {
        code
    }
}
