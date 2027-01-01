use std::path::{Path, PathBuf};
use std::process::ExitCode;
#[cfg(test)]
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicUsize;
use std::sync::OnceLock;

use crate::ipc_contract::GENERATOR_ARGS;
use crate::preflight::{
    fmt_check_args, heavy_test_pass_args, AGENT_SKILLS_CHECK_ARGS, FEATURE_CLIPPY_ARGS,
    FMT_PACKAGES, FRONTEND_FORMATS_CHECK_ARGS, FULL_CLIPPY_ARGS, FULL_TEST_ARGS, HEAVY_TEST_PASSES,
    SITE_DATA_CHECK_ARGS, TEST_HYGIENE_FULL_ARGS, XTASK_TEST_ARGS,
};
use select::{
    empty_note, select, test_targets, Selection, INTEGRATION_TARGETS, MAX_MODULES, XTASK_TARGET,
};

mod batch;
mod body;
mod check;
mod cli;
mod exec;
pub(crate) mod plan;
mod report;
mod select;
mod verdict;
mod wrapper;
use batch::*;
use body::*;
use check::*;
use cli::*;
use exec::*;
use plan::*;
use report::*;
use verdict::*;
pub(crate) use wrapper::pass_through_status;
use wrapper::*;

static BUILD_JOBS: OnceLock<usize> = OnceLock::new();
const EXIT_INTRODUCED: u8 = 1;
const EXIT_CONFLICT: u8 = 2;
const EXIT_ERROR: u8 = 3;
const ALLOC_LINT_STEP: &str = "alloc-lint";
const TEST_HYGIENE_STEP: &str = "test-hygiene";
const FMT_STEP: &str = "fmt";
const WORKTREE_PREFIX: &str = "merge-check-";
const TAIL_LINES: usize = 20;
const CARGO_EXIT: &str = "cargo exit code: ";

static RUNS: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Debug)]
struct Step {
    name: &'static str,
    args: Vec<String>,
    retry: bool,
}

#[derive(Debug)]
struct TestPlan {
    steps: Vec<Step>,
    note: String,
    complete: bool,
}

struct Outcome {
    ok: bool,
    output: String,
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Introduced,
    Inherited,
}

#[derive(Debug)]
struct Timing {
    step: &'static str,
    ok: bool,
    seconds: f64,
}

#[derive(Debug)]
struct Finding {
    step: &'static str,
    verdict: Verdict,
    keys: Vec<String>,
    tail: Vec<String>,
    log: Option<PathBuf>,
}

#[derive(Debug)]
enum Checked {
    Conflict(Vec<String>),
    Done {
        base_sha: String,
        head_sha: String,
        tree: String,
        findings: Vec<Finding>,
        plan: Option<TestPlan>,
        ran: usize,
    },
}

struct Worktree<'a> {
    repo: &'a Path,
    dir: PathBuf,
}

impl Drop for Worktree<'_> {
    fn drop(&mut self) {
        remove_worktree(self.repo, &self.dir);
    }
}

pub(crate) fn run(args: &[String]) -> ExitCode {
    match try_run(args) {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn try_run(args: &[String]) -> Result<u8, String> {
    let command = absolute_bodies(parse_command(args)?)?;
    let repo = crate::repo_root()?;
    let base = match &command {
        Invocation::Single { base, .. } | Invocation::ExpectTree { base, .. } => base,
        Invocation::Batch(batch) => &batch.base,
    };
    git(&repo, &["fetch", "--end-of-options", "origin", base])?;
    if let Invocation::Batch(batch) = &command {
        fetch_missing_heads(&repo, &batch.heads, &|args| git(&repo, args).map(drop))?;
    }
    let target = target_dir(&repo, std::env::var_os("CARGO_TARGET_DIR"))?;
    install_wrapper(&target)?;
    record_build_jobs(crate::preflight::default_build_jobs());
    let runner = |dir: &Path, step: &Step| cargo_step(dir, &target, step);
    let body_runner = |args: &[String], stdin: &str| node_body_check(&repo, args, stdin);
    match command {
        Invocation::Single {
            head,
            base,
            tests,
            pr_body,
        } => {
            let code = run_single(&repo, &target, &head, &base, tests, &runner)?;
            let (lines, code) =
                single_body(&repo, &head, &base, pr_body.as_deref(), code, &body_runner)?;
            lines.iter().for_each(|line| println!("{line}"));
            Ok(code)
        }
        Invocation::Batch(batch) => {
            let plan = |dir: &Path, base_sha: &str, heads: &[String]| {
                batch_test_plan(dir, &target, base_sha, heads)
            };
            let planner: Option<&BatchPlanFn> = batch.tests.then_some(&plan);
            let all = batch_steps(batch.full, &batch.base);
            let (lines, code) = batch_report(&repo, &batch, &all, planner, &runner, &body_runner)?;
            lines.iter().for_each(|line| println!("{line}"));
            Ok(code)
        }
        Invocation::ExpectTree { tree, base } => {
            let (line, code) = expect_tree(&repo, &base, &tree)?;
            println!("{line}");
            Ok(code)
        }
    }
}

fn run_single(
    repo: &Path,
    target: &Path,
    head: &str,
    base: &str,
    tests: bool,
    runner: &dyn Fn(&Path, &Step) -> Outcome,
) -> Result<u8, String> {
    let plan =
        |dir: &Path, base_sha: &str, head_sha: &str| test_plan(dir, target, base_sha, head_sha);
    let planner: Option<&PlanFn> = tests.then_some(&plan);
    match check_with(repo, base, head, &steps(), planner, runner)? {
        Checked::Conflict(paths) => {
            println!("conflict: merging {head} into origin/{base} fails in:");
            for path in paths {
                println!("  {path}");
            }
            Ok(EXIT_CONFLICT)
        }
        Checked::Done {
            base_sha,
            head_sha,
            tree,
            findings,
            plan,
            ran,
        } => {
            println!("base: origin/{base} {base_sha}");
            println!("head: {head_sha}");
            println!("merged tree: {tree}");
            let mut all = steps();
            let Some(plan) = plan else {
                print_findings(&all, &findings);
                println!("note: lint-class steps only; cargo test is not run, so a pass is not full evidence");
                let code = exit_code(&findings);
                if code == 0 {
                    crate::pr_evidence::save_merge_check(repo, &head_sha, &base_sha);
                }
                return Ok(code);
            };
            all.extend(plan.steps);
            print_findings(&all, &findings);
            println!("{}", plan.note);
            if plan.complete && ran > 0 {
                println!("tests: {ran} ran");
            }
            println!("selected tests only; the full preflight is not replaced");
            let code = exit_code_with_plan(&findings, plan.complete);
            if code == 0 {
                crate::pr_evidence::save_merge_check(repo, &head_sha, &base_sha);
            }
            Ok(code)
        }
    }
}

fn target_dir(repo: &Path, configured: Option<std::ffi::OsString>) -> Result<PathBuf, String> {
    match configured {
        Some(dir) => std::path::absolute(dir).map_err(|e| format!("CARGO_TARGET_DIR: {e}")),
        None => Ok(repo.join("target")),
    }
}

#[cfg(test)]
mod tests;
