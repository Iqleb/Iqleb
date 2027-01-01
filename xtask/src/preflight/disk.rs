use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::*;

pub(super) const MIN_FREE_ENV: &str = "IQLEB_PREFLIGHT_MIN_FREE_GIB";
pub(super) const COLD_FLOOR_GIB: u64 = 10;
pub(super) const LIGHT_FLOOR_GIB: u64 = 7;
const KIB_PER_GIB: u64 = 1 << 20;
pub(crate) const INCREMENTAL_ENV: &str = "CARGO_INCREMENTAL";
pub(super) const DF_TIMEOUT: Duration = Duration::from_secs(5);
pub(super) const DF_TIMEOUT_ENV: &str = "IQLEB_PREFLIGHT_DF_TIMEOUT_MS";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Need {
    None,
    Light,
    Cold,
}

impl Need {
    pub(super) fn floor_gib(self) -> u64 {
        match self {
            Need::None => 0,
            Need::Light => LIGHT_FLOOR_GIB,
            Need::Cold => COLD_FLOOR_GIB,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Plan {
    pub(super) test_skipped: bool,
    pub(super) workspace_test: bool,
    pub(super) clippy: bool,
    pub(super) clippy_features: bool,
    pub(super) fuzzing_build: bool,
    pub(super) other_platform: bool,
}

impl Plan {
    pub(super) fn need(&self) -> Need {
        if self.workspace_test || self.clippy_features || self.fuzzing_build {
            Need::Cold
        } else if self.clippy || self.other_platform || !self.test_skipped {
            Need::Light
        } else {
            Need::None
        }
    }

    pub(super) fn test_need(&self) -> Need {
        if self.test_skipped {
            Need::None
        } else if self.workspace_test {
            Need::Cold
        } else {
            Need::Light
        }
    }
}

pub(super) fn plan(options: &Options, diff: &Result<Vec<String>, String>) -> Plan {
    let runs = |name: &str| step_skip(options, diff, name).is_none();
    let test_skipped = explicit_skip(options, "test").is_some();
    Plan {
        test_skipped,
        workspace_test: !test_skipped && narrowed_test_reason(options, diff).is_none(),
        clippy: runs("clippy"),
        clippy_features: runs("clippy-features"),
        fuzzing_build: runs("fuzzing-build"),
        other_platform: runs(other_platform::STEP),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Free {
    pub(crate) kib: u64,
    pub(crate) mount: String,
}

pub(crate) fn parse_df(output: &str) -> Option<Free> {
    let fields: Vec<&str> = output.lines().nth(1)?.split_whitespace().collect();
    let capacity = (3..fields.len()).find(|&i| {
        fields[i]
            .strip_suffix('%')
            .is_some_and(|n| n.parse::<u64>().is_ok())
            && fields[i - 3..i].iter().all(|f| f.parse::<u64>().is_ok())
    })?;
    let mount = fields.get(capacity + 1..)?.join(" ");
    (!mount.is_empty()).then(|| Free {
        kib: fields[capacity - 1].parse().unwrap_or_default(),
        mount,
    })
}

pub(crate) fn probe_with(program: &OsStr, path: &Path, timeout: Duration) -> Option<Free> {
    let mut child = Command::new(program)
        .arg("-Pk")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + timeout;
    while child.try_wait().ok()?.is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut output = String::new();
    child.stdout.take()?.read_to_string(&mut output).ok()?;
    parse_df(&output)
}

pub(super) fn df_timeout(millis: Option<&str>) -> Duration {
    millis
        .and_then(|value| value.trim().parse().ok())
        .map(Duration::from_millis)
        .unwrap_or(DF_TIMEOUT)
}

pub(crate) fn probe(path: &Path) -> Option<Free> {
    let timeout = df_timeout(std::env::var(DF_TIMEOUT_ENV).ok().as_deref());
    probe_with(OsStr::new("df"), path, timeout)
}

pub(super) fn target_dir_from(repo_root: &Path, var: Option<OsString>) -> PathBuf {
    var.filter(|dir| !dir.is_empty())
        .map(|dir| repo_root.join(dir))
        .unwrap_or_else(|| repo_root.join("target"))
}

pub(super) fn free_for(
    probe: impl Fn(&Path) -> Option<Free>,
    target: &Path,
    repo_root: &Path,
) -> Option<Free> {
    probe(if target.is_dir() { target } else { repo_root })
}

pub(super) fn free_now(repo_root: &Path) -> Option<Free> {
    let target = target_dir_from(repo_root, std::env::var_os("CARGO_TARGET_DIR"));
    free_for(probe, &target, repo_root)
}

pub(super) fn report(free: Option<&Free>) -> String {
    match free {
        Some(free) => format!(
            "free disk: {} GiB on {}",
            free.kib / KIB_PER_GIB,
            free.mount
        ),
        None => "free disk: unknown".to_string(),
    }
}

pub(super) fn floor_override(value: Option<&str>) -> Result<Option<u64>, String> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some(text) => text.parse().map(Some).map_err(|_| {
            format!("invalid {MIN_FREE_ENV} '{text}': expected a whole number of GiB, 0 disables")
        }),
    }
}

pub(super) fn decide(
    need: Need,
    free: Option<&Free>,
    floor_env: Option<&str>,
) -> Result<(), String> {
    let floor = floor_override(floor_env)?.unwrap_or(need.floor_gib());
    let Some(free) = free.filter(|_| need != Need::None) else {
        return Ok(());
    };
    let free_gib = free.kib / KIB_PER_GIB;
    if free_gib >= floor {
        return Ok(());
    }
    Err(format!(
        "free disk {free_gib} GiB is below {floor} GiB: run cargo xtask clean --agent, then export CARGO_INCREMENTAL=0 (docs/contributing/workflow.md#low-disk)"
    ))
}

pub(super) fn check(repo_root: &Path, need: Need, probe_again: bool) -> Result<(), String> {
    if !probe_again {
        return Ok(());
    }
    decide(
        need,
        free_now(repo_root).as_ref(),
        std::env::var(MIN_FREE_ENV).ok().as_deref(),
    )
}
