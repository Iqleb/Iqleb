use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use super::step_timing::Timing;

const MAX_NAMES_PER_BINARY: usize = 20;
pub(super) const LINE_PREFIX: &str = "      failed: ";
pub(super) const RERUN_PREFIX: &str = "      rerun alone: ";
const NO_NAMES: &str = "no failing test names found; see the log";

#[derive(Default)]
pub(super) struct Collector {
    binary: String,
    binaries: Vec<Failures>,
}

struct Failures {
    binary: String,
    total: usize,
    names: Vec<String>,
}

impl Collector {
    pub(super) fn push_line(&mut self, line: &str) {
        let line = line.trim_end();
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("Running ") {
            let target = rest.rfind(" (").map_or(rest, |end| &rest[..end]);
            self.binary = target
                .strip_prefix("unittests ")
                .unwrap_or(target)
                .to_string();
        } else if let Some(rest) = trimmed.strip_prefix("Doc-tests ") {
            self.binary = format!("doc-tests {rest}");
        } else if let Some(name) = line
            .strip_prefix("test ")
            .and_then(|rest| rest.strip_suffix(" ... FAILED"))
        {
            self.record(name);
        }
    }

    fn record(&mut self, name: &str) {
        if self
            .binaries
            .last()
            .is_none_or(|last| last.binary != self.binary)
        {
            self.binaries.push(Failures {
                binary: self.binary.clone(),
                total: 0,
                names: Vec::new(),
            });
        }
        let last = self.binaries.last_mut().expect("binary was just pushed");
        last.total += 1;
        if last.names.len() < MAX_NAMES_PER_BINARY {
            last.names.push(name.to_string());
        }
    }

    pub(super) fn lines(&self) -> Vec<String> {
        if self.binaries.is_empty() {
            return vec![format!("{LINE_PREFIX}{NO_NAMES}")];
        }
        let mut lines = Vec::new();
        for failures in &self.binaries {
            for name in &failures.names {
                lines.push(format!("{LINE_PREFIX}{}::{name}", failures.binary));
            }
            let omitted = failures.total - failures.names.len();
            if omitted > 0 {
                lines.push(format!(
                    "{LINE_PREFIX}+{omitted} more in {}; {} total",
                    failures.binary, failures.total
                ));
            }
        }
        lines
    }
}

pub(super) fn detail_lines(error: &str) -> Vec<String> {
    error
        .lines()
        .filter(|line| line.starts_with(LINE_PREFIX) || line.starts_with(RERUN_PREFIX))
        .map(str::to_string)
        .collect()
}

pub(super) fn run_collecting(
    repo_root: &Path,
    args: &[&str],
    envs: &[(&str, &str)],
    out: &mut impl Write,
) -> Result<Timing, String> {
    let program = "cargo";
    let failed_to_run =
        |e: std::io::Error| format!("failed to run `{program} {}`: {e}", args.join(" "));
    let (reader, writer) = std::io::pipe().map_err(failed_to_run)?;
    let mut command = Command::new(program);
    command
        .current_dir(repo_root)
        .args(args)
        .envs(envs.iter().copied())
        .stdin(Stdio::null())
        .stdout(writer.try_clone().map_err(failed_to_run)?)
        .stderr(writer);
    let mut child = command.spawn().map_err(failed_to_run)?;
    drop(command);

    let start = Instant::now();
    let mut collector = Collector::default();
    let mut timing = Timing::default();
    let mut reader = BufReader::new(reader);
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let _ = out.write_all(&buffer);
                let _ = out.flush();
                let line = String::from_utf8_lossy(&buffer);
                timing.push_line(&line, start.elapsed().as_secs_f64());
                collector.push_line(&line);
            }
        }
    }
    let status = child.wait().map_err(failed_to_run)?;
    super::exit_result(program, args, status)
        .map(|()| timing)
        .map_err(|e| {
            let mut message = e;
            for line in collector.lines() {
                message.push('\n');
                message.push_str(&line);
            }
            message
        })
}

#[cfg(test)]
mod tests;
