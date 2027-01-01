use std::path::Path;
use std::process::{Command, Stdio};

use super::build_jobs::JOBS_ENV;
use super::exec::exit_result;

#[derive(Clone, Copy)]
pub(super) struct Cargo<'a> {
    pub(super) repo_root: &'a Path,
    pub(super) target_dir: &'a Path,
    pub(super) check_jobs: Option<usize>,
}

impl Cargo<'_> {
    pub(super) fn build(&self, args: &[&str]) -> Command {
        let mut command = Command::new("cargo");
        command
            .current_dir(self.repo_root)
            .args(args)
            .stdin(Stdio::null());
        command
    }

    pub(super) fn check(&self, args: &[&str]) -> Command {
        let mut command = self.build(args);
        if let Some(jobs) = self.check_jobs {
            command.env(JOBS_ENV, jobs.to_string());
        }
        command
    }

    pub(super) fn run_check(&self, args: &[&str], envs: &[(&str, &str)]) -> Result<(), String> {
        let status = self
            .check(args)
            .envs(envs.iter().copied())
            .status()
            .map_err(|e| format!("failed to run `cargo {}`: {e}", args.join(" ")))?;
        exit_result("cargo", args, status)
    }
}
