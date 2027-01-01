use std::path::Path;
#[cfg(test)]
use std::process::{Command, Stdio};
#[cfg(test)]
use std::time::Instant;

mod failed_tests;

mod cargo_step;
mod closure_copies_step;
mod diff_skip;
mod impact_shadow;
mod inert_prose;
mod moved_only;
mod other_platform;
mod path_skip;
mod pe_imports_step;
use diff_skip::{
    diff_skip_reason, doc_reader_tests, narrows_node_suites, touches_alloc_lint,
    touches_registration,
};
use path_skip::path_skip_reason;

mod build_jobs;
mod build_slot;
mod cli;
mod disk;
mod exec;
mod fast;
mod fast_test_clippy;
mod full;
mod merged;
mod merging_main;
mod msrv;
mod node_pair;
mod shared_graph;
mod shared_rustdoc;
mod step_timing;
mod steps;
mod summary;
pub(crate) mod test_lanes;
mod usage;
use cargo_step::Cargo;
use cli::*;
pub(crate) use disk::{probe, INCREMENTAL_ENV};
pub(crate) use exec::pnpm_program;
use exec::*;
use fast::*;
use full::*;
use merged::*;
use merging_main::{announced_heads, gate_paths, GatePaths};
use msrv::*;
pub(crate) use steps::*;
use summary::*;
use usage::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Profile {
    Fast,
    Full,
}

impl Profile {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "fast" => Ok(Self::Fast),
            "full" => Ok(Self::Full),
            other => Err(format!(
                "unknown preflight profile '{other}'; expected 'fast' or 'full'\n{USAGE}"
            )),
        }
    }

    fn steps(self) -> &'static [&'static str] {
        match self {
            Self::Fast => FAST_STEPS,
            Self::Full => FULL_STEPS,
        }
    }
}

struct StepResult {
    name: String,
    outcome: Outcome,
    elapsed_secs: f64,
    detail: Vec<String>,
    build_secs: Option<f64>,
}

enum Outcome {
    Pass,
    Fail,
    Blocked(String),
    Carried(String),
    Skip(String),
}

struct MsrvCommand {
    program: &'static str,
    args: Vec<String>,
    env_key: &'static str,
    env_value: &'static str,
}

struct RustupProbe {
    program: &'static str,
    args: Vec<String>,
    env_key: &'static str,
    env_value: &'static str,
}

enum MsrvPlan {
    Run(MsrvCommand),
    Skip(String),
    Fail(String),
}

#[derive(Debug, PartialEq, Eq)]
struct Options {
    profile: Profile,
    merged: bool,
    base: Option<String>,
    msrv: bool,
    all_steps: bool,
    moved_only: Option<String>,
    test_threads: Option<usize>,
    skip: Vec<String>,
    allow_skip: Vec<String>,
    carry_test: bool,
    affected: bool,
}

impl Options {
    fn resolve_test_threads(
        &self,
        env_lookup: impl Fn(&str) -> Result<String, std::env::VarError>,
    ) -> Result<Option<usize>, String> {
        if let Some(threads) = self.test_threads {
            return Ok(Some(threads));
        }
        match env_lookup("RUST_TEST_THREADS") {
            Ok(val) => {
                let trimmed = val.trim();
                let parsed: usize = trimmed.parse().map_err(|_| {
                    format!("invalid RUST_TEST_THREADS '{trimmed}': expected a positive integer")
                })?;
                if parsed == 0 {
                    return Err("RUST_TEST_THREADS must be greater than zero".to_string());
                }
                Ok(Some(parsed))
            }
            Err(std::env::VarError::NotPresent) => Ok(Some(DEFAULT_TEST_THREADS)),
            Err(std::env::VarError::NotUnicode(_)) => {
                Err("RUST_TEST_THREADS contains invalid unicode".to_string())
            }
        }
    }

    fn effective_test_threads(&self) -> Result<Option<usize>, String> {
        self.resolve_test_threads(|k| std::env::var(k))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ParseResult {
    Run(Options),
    Help,
}

fn start(repo_root: &Path, options: &Options) -> Result<Option<Result<String, String>>, String> {
    let base = match &options.base {
        Some(base) => Ok(merged_base(repo_root, base)?),
        None => pinned_base(repo_root),
    };
    let base_rev = base.as_deref().unwrap_or("origin/main");
    if options.merged {
        check_merged_branch(repo_root, base_rev)?;
    }
    if try_comment_only(repo_root, options, base_rev) {
        return Ok(None);
    }
    Ok(Some(base))
}

const DEFAULT_TEST_THREADS: usize = 4;

pub(crate) const BUILD_JOBS_ENV: &str = build_jobs::JOBS_ENV;

pub(crate) fn default_build_jobs() -> Option<usize> {
    build_jobs::default_jobs(
        std::env::var_os(BUILD_JOBS_ENV).is_some(),
        build_jobs::memory_gib(),
    )
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let options = match parse_args(args)? {
        ParseResult::Run(options) => options,
        ParseResult::Help => {
            println!("{USAGE}");
            return Ok(());
        }
    };

    let repo_root = crate::repo_root()?;
    let Some(base) = start(&repo_root, &options)? else {
        return Ok(());
    };
    if let Some(code) = build_slot::run_holding_it(&repo_root, args)? {
        std::process::exit(code);
    }

    let free = disk::free_now(&repo_root);
    println!("{}", disk::report(free.as_ref()));

    let head = command_stdout(&repo_root, "git", &["rev-parse", "HEAD"]);
    print_versions(&repo_root);
    if options.profile == Profile::Fast {
        println!("profile: fast development checks (not PR evidence)\n");
    }

    let test_threads = options.effective_test_threads()?;

    let mut results = Vec::new();
    match options.profile {
        Profile::Fast => run_fast_profile(&repo_root, &options, test_threads, &mut results),
        Profile::Full => {
            run_full_profile(
                &repo_root,
                &options,
                test_threads,
                free.as_ref(),
                &base,
                &mut results,
            )?;
        }
    }

    finish(options.profile, &repo_root, &head, &base, &results)
}

fn finish(
    profile: Profile,
    repo_root: &Path,
    head: &str,
    base: &Result<String, String>,
    results: &[StepResult],
) -> Result<(), String> {
    print_summary(
        profile,
        repo_root,
        head,
        base.as_deref().unwrap_or("(unavailable)"),
        results,
    );
    if profile == Profile::Full {
        if let Some(warning) = impact_shadow::report(repo_root, head, base, results) {
            println!("{warning}");
        }
    }

    if results
        .iter()
        .any(|r| matches!(r.outcome, Outcome::Fail | Outcome::Blocked(_)))
    {
        Err("one or more preflight steps failed — see the summary above".to_string())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod alloc_lint_skip_tests;
#[cfg(test)]
mod build_jobs_tests;
#[cfg(test)]
mod diff_skip_tests;
#[cfg(test)]
mod disk_tests;
#[cfg(test)]
mod fast_test_clippy_tests;
#[cfg(test)]
mod impact_shadow_tests;
#[cfg(test)]
mod inert_prose_tests;
#[cfg(test)]
mod lanes_tests;
#[cfg(test)]
mod moved_only_compile_tests;
#[cfg(test)]
mod moved_only_other_platform_tests;
#[cfg(test)]
mod moved_only_tests;
#[cfg(test)]
mod non_ascii_paths_tests;
#[cfg(test)]
mod other_platform_tests;
#[cfg(test)]
mod page_test_reads_tests;
#[cfg(test)]
mod path_skip_tests;
#[cfg(test)]
mod registration_skip_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod node_suites_tests;
