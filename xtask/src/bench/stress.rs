use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::runner::{self, Bench, Fixture, Loaded};
use super::stats::throughput;
use super::tools::{probe_all, stdout_of, Tool};
use super::workloads::{invocation, missing_part, Job, Workload, SNAPPY};
use super::{corpus, Stop};
use crate::hostile_replay::{built_cli, spawn};

const KILL_AFTER: Duration = Duration::from_secs(2 * 60 * 60);
const IMAGE: &str = "debian:stable-slim";
const SAMPLE_EVERY: Duration = Duration::from_millis(50);
const CAP_MB: u64 = 512;
const MIB: u64 = 1 << 20;
const PROBE_FROM_MB: u64 = 256;
const PROBE_TO_MB: u64 = 8_192;
const PROBE_STEP_MB: u64 = 128;
const BUDGET_UNDER_CAP_MB: u64 = 256;
const IN_CONTAINER: &str = "/iqleb convert \"$1\" --codec snappy -o /out/out.parquet; code=$?; cat /sys/fs/cgroup/memory.peak; exit $code";
const CANCEL_POLL: Duration = Duration::from_millis(1);
const CANCELLED: i32 = 130;
const LATE_SIGNAL_MS: f64 = 1_000.0;
const SHOW_CAP: &str = "cat \"/sys/fs/cgroup$(sed -n 's/^0:://p' /proc/self/cgroup)/memory.max\"";

const fn scenario(
    id: &'static str,
    fixture: &'static str,
    to: &'static str,
    codec: Option<&'static str>,
) -> Workload {
    Workload {
        id,
        fixture,
        to,
        codec,
        rivals: &[],
    }
}

pub(super) const CONVERSIONS: [Workload; 7] = [
    scenario("stress_csv_to_parquet", "csv_mixed", "parquet", SNAPPY),
    scenario(
        "stress_csv_gz_to_parquet",
        "csv_mixed_gz",
        "parquet",
        SNAPPY,
    ),
    scenario(
        "stress_jsonl_zst_to_parquet",
        "jsonl_mixed_zst",
        "parquet",
        SNAPPY,
    ),
    scenario("stress_parquet_to_csv", "parquet_snappy", "csv", None),
    scenario("stress_parquet_to_jsonl", "parquet_zstd", "jsonl", None),
    scenario("stress_parquet_to_arrow", "parquet_snappy", "arrow", None),
    scenario(
        "stress_xlsx_to_parquet",
        "xlsx_shared_strings",
        "parquet",
        SNAPPY,
    ),
];
const FLOORS: [(&str, u64); 2] = [("parquet", 256), ("jsonl", 128)];

#[derive(Debug, PartialEq)]
pub(super) struct Options {
    pub(super) tier: String,
    pub(super) budgets: Vec<u64>,
    pub(super) docker: bool,
    pub(super) ulimit_probe: bool,
    bin: Option<PathBuf>,
    corpus_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    markdown: Option<PathBuf>,
}

pub(super) fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        tier: "smoke".into(),
        budgets: vec![256, 512],
        docker: false,
        ulimit_probe: false,
        bin: None,
        corpus_dir: None,
        output: None,
        markdown: None,
    };
    let mut flags = args.iter();
    while let Some(flag) = flags.next() {
        let mut value = || {
            flags
                .next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match flag.as_str() {
            "--docker" => options.docker = true,
            "--ulimit-probe" => options.ulimit_probe = true,
            "--tier" => options.tier = value()?,
            "--budgets" => {
                options.budgets = value()?
                    .split(',')
                    .map(|text| match text.trim().parse() {
                        Ok(budget) if budget >= 256 => Ok(budget),
                        _ => Err(format!(
                            "--budgets needs MiB values of at least 256, not '{text}'"
                        )),
                    })
                    .collect::<Result<_, _>>()?
            }
            "--bin" => options.bin = Some(value()?.into()),
            "--corpus-dir" => options.corpus_dir = Some(value()?.into()),
            "--output" => options.output = Some(value()?.into()),
            "--markdown" => options.markdown = Some(value()?.into()),
            other => return Err(format!("unknown flag '{other}'")),
        }
    }
    if !corpus::TIERS.contains(&options.tier.as_str()) {
        return Err(format!("unknown tier '{}'", options.tier));
    }
    Ok(options)
}

fn is_temporary(name: &str) -> bool {
    name.ends_with(".iqleb-tmp") || name.starts_with("iqleb-stdin-")
}

pub(super) fn walk(dir: &Path, found: &mut Vec<(PathBuf, u64)>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => walk(&path, found),
            Ok(metadata) => found.push((path, metadata.len())),
            Err(_) => {}
        }
    }
}

pub(super) struct Places {
    pub(super) out: PathBuf,
    pub(super) temp: PathBuf,
}

impl Places {
    pub(super) fn fresh(scratch: &Path) -> Result<Self, String> {
        let places = Self {
            out: scratch.join("out"),
            temp: scratch.join("tmp"),
        };
        for dir in [&places.out, &places.temp] {
            runner::fresh_dir(dir)?;
        }
        Ok(places)
    }

    fn temporary(&self) -> Vec<(PathBuf, u64)> {
        let mut found = Vec::new();
        walk(&self.out, &mut found);
        found.retain(|(path, _)| {
            path.file_name()
                .is_some_and(|name| is_temporary(&name.to_string_lossy()))
        });
        walk(&self.temp, &mut found);
        found
    }

    pub(super) fn leftovers(&self) -> Vec<String> {
        self.temporary()
            .iter()
            .filter_map(|(path, _)| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }
}

struct Shot {
    measured: spawn::Measured,
    temporary: u64,
    cancel_ms: Option<f64>,
    signal: Option<Result<(), String>>,
    message: String,
}

fn shoot(
    mut command: Command,
    places: &Places,
    scratch: &Path,
    address_space_mb: Option<u64>,
    cancel: bool,
) -> Result<Shot, String> {
    let errors = scratch.join("stderr.txt");
    let file =
        File::create(&errors).map_err(|error| format!("creating {}: {error}", errors.display()))?;
    command
        .env("TMPDIR", &places.temp)
        .env("TMP", &places.temp)
        .env("TEMP", &places.temp)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(file);
    let (done, pid, peak) = (AtomicBool::new(false), AtomicU32::new(0), AtomicU64::new(0));
    let sent: Mutex<Option<(Instant, Result<(), String>)>> = Mutex::new(None);
    let (measured, ended) = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::Acquire) {
                let bytes: u64 = places.temporary().iter().map(|(_, bytes)| bytes).sum();
                peak.fetch_max(bytes, Ordering::Relaxed);
                let mut sent = sent.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                if cancel && sent.is_none() && bytes > 0 && pid.load(Ordering::Acquire) != 0 {
                    let at = Instant::now();
                    *sent = Some((at, spawn::interrupt(&pid)));
                }
                drop(sent);
                std::thread::sleep(if cancel { CANCEL_POLL } else { SAMPLE_EVERY });
            }
        });
        let measured = spawn::measure_limited(command, address_space_mb, KILL_AFTER, &pid);
        let ended = Instant::now();
        done.store(true, Ordering::Release);
        (measured, ended)
    });
    let measured = measured?;
    let sent = sent
        .into_inner()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let text = fs::read(&errors).unwrap_or_default();
    Ok(Shot {
        message: runner::message(&String::from_utf8_lossy(&text), &measured.observed.stdout),
        temporary: peak.into_inner(),
        cancel_ms: sent
            .as_ref()
            .map(|(at, _)| ended.duration_since(*at).as_secs_f64() * 1_000.0),
        signal: sent.map(|(_, signal)| signal),
        measured,
    })
}

fn entry(id: &str, fixture: &str, tool: &str, status: &str, notes: &str, extra: Value) -> Value {
    let mut entry = json!({
        "id": id,
        "fixture_id": fixture,
        "tool": tool,
        "status": status,
        "budget_mb": null,
        "cgroup_limit_mb": null,
        "ulimit_as_mb": null,
        "peak_rss_bytes": null,
        "overhead_bytes": null,
        "sustained_mib_s": null,
        "peak_temp_disk_bytes": null,
        "cancel_latency_ms": null,
        "exit_code": null,
        "leftover_temp_files": [],
        "validation": null,
        "notes": notes,
    });
    for (key, value) in extra.as_object().into_iter().flatten() {
        entry[key] = value.clone();
    }
    entry
}

struct Stage<'a> {
    bench: Bench<'a>,
    iqleb: &'a Tool,
}

impl Stage<'_> {
    fn command(
        &self,
        tool: &Tool,
        workload: &Workload,
        fixture: &Fixture,
        places: &Places,
    ) -> Command {
        let call = invocation(
            tool,
            &Job {
                workload,
                format: fixture.format,
                input: &fixture.path,
                tables: &fixture.tables,
                single: false,
            },
            &places.out,
        );
        let mut command = Command::new(&call.argv[0]);
        command.args(&call.argv[1..]);
        runner::clean_environment(&mut command);
        command.envs(call.env.iter().copied());
        command
    }

    fn settle(
        &self,
        workload: &Workload,
        fixture: &Fixture,
        places: &Places,
        shot: &Shot,
        ceiling: Option<u64>,
    ) -> (&'static str, String) {
        if !shot.measured.observed.exited_ok {
            let ended = &shot.measured.observed;
            let code = shot.measured.exit_code;
            return (
                "failed",
                runner::ending(code, ended.signal, ended.secs, &shot.message),
            );
        }
        let leftovers = places.leftovers();
        if !leftovers.is_empty() {
            return ("failed", format!("left behind: {}", leftovers.join(", ")));
        }
        if let Some(limit) = ceiling.filter(|limit| shot.measured.peak_bytes > limit * MIB) {
            return (
                "failed",
                format!(
                    "peak memory {} bytes is above {limit} MiB",
                    shot.measured.peak_bytes
                ),
            );
        }
        match runner::outputs(&places.out)
            .and_then(|files| self.bench.validate(workload, fixture.expected, &files))
        {
            Ok(details) => ("ok", details),
            Err(details) => ("validation_failed", details),
        }
    }

    fn numbers(
        &self,
        fixture: &Fixture,
        places: &Places,
        shot: &Shot,
        status: &str,
        details: &str,
    ) -> Value {
        json!({
            "peak_rss_bytes": shot.measured.peak_bytes,
            "sustained_mib_s": (status == "ok")
                .then(|| runner::rounded(throughput(fixture.bytes, shot.measured.observed.secs * 1_000.0))),
            "peak_temp_disk_bytes": shot.temporary,
            "exit_code": shot.measured.exit_code,
            "leftover_temp_files": places.leftovers(),
            "validation": {"passed": status == "ok", "details": details},
        })
    }

    fn conversion(
        &self,
        workload: &Workload,
        fixture: &Fixture,
        budget: u64,
    ) -> Result<Value, String> {
        let places = Places::fresh(self.bench.scratch)?;
        let mut command = self.command(self.iqleb, workload, fixture, &places);
        command.env("IQLEB_MEMORY_BUDGET_MB", budget.to_string());
        let shot = shoot(command, &places, self.bench.scratch, None, false)?;
        let (status, details) = self.settle(workload, fixture, &places, &shot, Some(budget));
        let mut extra = self.numbers(fixture, &places, &shot, status, &details);
        extra["budget_mb"] = budget.into();
        Ok(entry(
            workload.id,
            workload.fixture,
            "iqleb",
            status,
            shot.measured.counter,
            extra,
        ))
    }

    fn refusal(&self, fixture: &Fixture, to: &'static str, floor: u64) -> Result<Value, String> {
        let workload = Workload {
            id: "stress_budget_floor_refusal",
            fixture: "csv_mixed",
            to,
            codec: None,
            rivals: &[],
        };
        let places = Places::fresh(self.bench.scratch)?;
        let mut command = self.command(self.iqleb, &workload, fixture, &places);
        command.env("IQLEB_MEMORY_BUDGET_MB", (floor - 1).to_string());
        let shot = shoot(command, &places, self.bench.scratch, None, false)?;
        let mut written = Vec::new();
        walk(&places.out, &mut written);
        let verdict = refused(
            shot.measured.exit_code,
            &shot.measured.observed.stdout,
            floor,
        )
        .and_then(|details| match written.len() + places.leftovers().len() {
            0 => Ok(details),
            count => Err(format!("the refusal left {count} files")),
        });
        let (status, details) = match verdict {
            Ok(details) => ("ok", details),
            Err(details) => ("failed", details),
        };
        let mut extra = self.numbers(fixture, &places, &shot, status, &details);
        extra["budget_mb"] = (floor - 1).into();
        extra["sustained_mib_s"] = Value::Null;
        Ok(entry(
            workload.id,
            workload.fixture,
            "iqleb",
            status,
            &format!("CSV to {to}, 1 MiB below its floor"),
            extra,
        ))
    }

    fn cancellation(&self, fixture: &Fixture) -> Result<Value, String> {
        let workload = Workload {
            id: "stress_sigint_cancel",
            ..CONVERSIONS[0]
        };
        let places = Places::fresh(self.bench.scratch)?;
        let mut command = self.command(self.iqleb, &workload, fixture, &places);
        command.env("IQLEB_MEMORY_BUDGET_MB", CAP_MB.to_string());
        let shot = shoot(command, &places, self.bench.scratch, None, true)?;
        let mut left = Vec::new();
        walk(&places.out, &mut left);
        let mut names: Vec<String> = left
            .iter()
            .filter_map(|(path, _)| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        names.extend(places.leftovers());
        names.sort();
        names.dedup();
        let code = shot.measured.exit_code;
        let (mut status, mut details) =
            cancelled(shot.signal.as_ref(), shot.cancel_ms, code, &names);
        if status == "skip" {
            let settled = self.settle(&workload, fixture, &places, &shot, None);
            if settled.0 != "ok" {
                (status, details) = settled;
            }
        }
        let mut extra = self.numbers(fixture, &places, &shot, status, &details);
        extra["budget_mb"] = CAP_MB.into();
        extra["sustained_mib_s"] = Value::Null;
        extra["leftover_temp_files"] = json!(names);
        let notes = if status == "skip" {
            extra["validation"] = Value::Null;
            extra["leftover_temp_files"] = json!([]);
            format!("SKIP: {details}")
        } else {
            extra["cancel_latency_ms"] = json!(shot.cancel_ms.map(runner::rounded));
            "interrupted once a temporary file held data".to_owned()
        };
        Ok(entry(
            workload.id,
            workload.fixture,
            "iqleb",
            status,
            &notes,
            extra,
        ))
    }
}

pub(super) fn cancelled(
    signal: Option<&Result<(), String>>,
    after_ms: Option<f64>,
    code: Option<i32>,
    left: &[String],
) -> (&'static str, String) {
    if code == Some(CANCELLED) && matches!(signal, Some(Ok(()))) && left.is_empty() {
        return ("ok", "exit 130, no file left".into());
    }
    let in_time = after_ms.is_none_or(|ms| ms < LATE_SIGNAL_MS);
    if code == Some(0) && in_time && !left.iter().any(|name| is_temporary(name)) {
        return (
            "skip",
            "the conversion ended before it could be interrupted; use a larger tier".into(),
        );
    }
    let sent = match signal {
        None => "no signal sent".to_owned(),
        Some(Ok(())) => format!("ended {:.0} ms after the signal", after_ms.unwrap_or(0.0)),
        Some(Err(error)) => error.clone(),
    };
    let files = left.join(", ");
    (
        "failed",
        format!("exit {code:?}, {sent}, files left: [{files}]"),
    )
}

pub(super) fn refused(code: Option<i32>, stdout: &str, floor: u64) -> Result<String, String> {
    let report: Value =
        serde_json::from_str(stdout).map_err(|error| format!("no JSON report: {error}"))?;
    let result = &report["results"][0];
    let fields = &result["errorFields"];
    if code == Some(1)
        && result["errorKind"] == "needs-memory"
        && fields["requiredMib"].as_str() == Some(floor.to_string().as_str())
    {
        return Ok(format!(
            "exit 1, needs-memory, {floor} MiB required, nothing written"
        ));
    }
    Err(format!(
        "exit {code:?}, {}, required {}",
        result["errorKind"], fields["requiredMib"]
    ))
}

fn capped(program: &Command) -> Command {
    let mut command = Command::new("systemd-run");
    command
        .args(["--user", "--scope", "--quiet", "-p"])
        .arg(format!("MemoryMax={CAP_MB}M"))
        .args(["-p", "MemorySwapMax=0", "--"])
        .arg(program.get_program())
        .args(program.get_args());
    for (name, value) in program.get_envs() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

fn cap_holds() -> bool {
    let mut probe = Command::new("sh");
    probe.args(["-c", SHOW_CAP]);
    let shown = capped(&probe)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    shown.is_ok_and(|output| {
        String::from_utf8_lossy(&output.stdout).trim() == (CAP_MB * MIB).to_string()
    })
}

fn runs(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub(super) fn ran_out(code: Option<i32>, signal: Option<i32>, message: &str) -> bool {
    code == Some(137)
        || signal == Some(9)
        || message.contains("MemoryError")
        || message.contains("ArrowMemoryError")
}

impl Stage<'_> {
    fn under_cap(&self, tool: &Tool, id: &'static str, fixture: &Fixture) -> Result<Value, String> {
        let workload = Workload {
            id,
            ..CONVERSIONS[0]
        };
        let job = Job {
            workload: &workload,
            format: fixture.format,
            input: &fixture.path,
            tables: &fixture.tables,
            single: false,
        };
        let skip = tool
            .skip
            .clone()
            .or_else(|| missing_part(tool, &job))
            .or_else(|| {
                (!cfg!(target_os = "linux") || !cap_holds()).then(|| {
                    "a memory cap needs Linux with a systemd user session that enforces it"
                        .to_owned()
                })
            });
        if let Some(reason) = skip {
            return Ok(entry(
                id,
                workload.fixture,
                tool.id,
                "skip",
                &format!("SKIP: {reason}"),
                json!({"cgroup_limit_mb": CAP_MB}),
            ));
        }
        let places = Places::fresh(self.bench.scratch)?;
        let mut command = self.command(tool, &workload, fixture, &places);
        let own = tool.id == "iqleb";
        if own {
            command.env("IQLEB_MEMORY_BUDGET_MB", BUDGET_UNDER_CAP_MB.to_string());
        }
        let shot = shoot(capped(&command), &places, self.bench.scratch, None, false)?;
        let observed = &shot.measured.observed;
        let (status, details) = if !observed.exited_ok
            && observed.secs < KILL_AFTER.as_secs_f64()
            && ran_out(shot.measured.exit_code, observed.signal, &shot.message)
        {
            (
                "oom",
                format!("ended by the {CAP_MB} MiB cap: {}", shot.message),
            )
        } else {
            self.settle(&workload, fixture, &places, &shot, None)
        };
        let mut extra = self.numbers(fixture, &places, &shot, status, &details);
        extra["cgroup_limit_mb"] = CAP_MB.into();
        if own {
            extra["budget_mb"] = BUDGET_UNDER_CAP_MB.into();
        }
        Ok(entry(
            id,
            workload.fixture,
            tool.id,
            status,
            "systemd-run --user --scope, swap off",
            extra,
        ))
    }

    fn docker(&self, fixture: &Fixture) -> Result<Value, String> {
        let workload = Workload {
            id: "stress_docker_cgroup_512m",
            ..CONVERSIONS[0]
        };
        let skip = if !cfg!(target_os = "linux") {
            Some("the container needs a Linux iqleb".to_owned())
        } else if !runs("docker", &["info"]) {
            Some("the Docker daemon is not available".to_owned())
        } else if !runs("docker", &["image", "inspect", IMAGE]) {
            Some(format!(
                "the image {IMAGE} is not present, and nothing is downloaded"
            ))
        } else {
            None
        };
        if let Some(reason) = skip {
            return Ok(entry(
                workload.id,
                workload.fixture,
                "iqleb",
                "skip",
                &format!("SKIP: {reason}"),
                json!({"cgroup_limit_mb": CAP_MB}),
            ));
        }
        let places = Places::fresh(self.bench.scratch)?;
        let mount = |from: &Path, to: &str, mode: &str| format!("{}:{to}:{mode}", from.display());
        let name = fixture
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let container = format!("iqleb-stress-{}", std::process::id());
        let id = |flag: &str| stdout_of(Path::new("id"), &[flag]).unwrap_or_default();
        let mut command = Command::new("docker");
        command
            .args(["run", "--name", &container])
            .args(["--user", &format!("{}:{}", id("-u"), id("-g"))])
            .args(["--rm", "--pull", "never", "--network", "none"])
            .arg(format!("--memory={CAP_MB}m"))
            .arg(format!("--memory-swap={CAP_MB}m"))
            .args([
                "-e".to_owned(),
                format!("IQLEB_MEMORY_BUDGET_MB={BUDGET_UNDER_CAP_MB}"),
            ])
            .args(["-v", &mount(&self.iqleb.path, "/iqleb", "ro")])
            .args([
                "-v",
                &mount(fixture.path.parent().unwrap_or(&fixture.path), "/in", "ro"),
            ])
            .args(["-v", &mount(&places.out, "/out", "rw")])
            .args([
                IMAGE,
                "sh",
                "-c",
                IN_CONTAINER,
                "sh",
                &format!("/in/{name}"),
            ]);
        let shot = shoot(command, &places, self.bench.scratch, None, false);
        runs("docker", &["rm", "--force", &container]);
        let shot = shot?;
        let peak = shot
            .measured
            .observed
            .stdout
            .lines()
            .last()
            .and_then(|line| line.trim().parse::<u64>().ok());
        let (status, details) = match ran_out(shot.measured.exit_code, None, &shot.message) {
            true => ("oom", shot.message.clone()),
            false => self.settle(&workload, fixture, &places, &shot, None),
        };
        let mut extra = self.numbers(fixture, &places, &shot, status, &details);
        extra["peak_rss_bytes"] = json!(peak);
        extra["cgroup_limit_mb"] = CAP_MB.into();
        extra["budget_mb"] = BUDGET_UNDER_CAP_MB.into();
        Ok(entry(
            workload.id,
            workload.fixture,
            "iqleb",
            status,
            "peak memory is memory.peak of the container and includes cached file pages",
            extra,
        ))
    }

    fn address_space(&self, fixture: &Fixture) -> Result<Value, String> {
        let workload = Workload {
            id: "stress_ulimit_probe",
            ..CONVERSIONS[0]
        };
        if !cfg!(target_os = "linux") {
            return Ok(entry(
                workload.id,
                workload.fixture,
                "iqleb",
                "skip",
                "SKIP: the probe needs Linux",
                json!({}),
            ));
        }
        let mut refused = Vec::new();
        for cap in (PROBE_FROM_MB..=PROBE_TO_MB).step_by(PROBE_STEP_MB as usize) {
            let places = Places::fresh(self.bench.scratch)?;
            let mut command = self.command(self.iqleb, &workload, fixture, &places);
            command.env("IQLEB_MEMORY_BUDGET_MB", BUDGET_UNDER_CAP_MB.to_string());
            let shot = shoot(command, &places, self.bench.scratch, Some(cap), false)?;
            let (status, details) = self.settle(&workload, fixture, &places, &shot, None);
            if status != "ok" {
                let end = match (shot.measured.exit_code, shot.measured.observed.signal) {
                    (Some(code), _) => format!("{cap} MiB exit {code}"),
                    (None, signal) => format!("{cap} MiB signal {}", signal.unwrap_or(-1)),
                };
                refused.push(end);
                continue;
            }
            let mut extra = self.numbers(fixture, &places, &shot, status, &details);
            extra["ulimit_as_mb"] = cap.into();
            extra["budget_mb"] = BUDGET_UNDER_CAP_MB.into();
            extra["overhead_bytes"] = (cap * MIB).saturating_sub(shot.measured.peak_bytes).into();
            let notes = if refused.is_empty() {
                format!("already converts at {cap} MiB, the smallest address space tried")
            } else {
                format!("smallest address space that converts, in steps of {PROBE_STEP_MB} MiB; below it: {}", refused.join(", "))
            };
            return Ok(entry(
                workload.id,
                workload.fixture,
                "iqleb",
                status,
                &notes,
                extra,
            ));
        }
        Ok(entry(
            workload.id,
            workload.fixture,
            "iqleb",
            "failed",
            &format!(
                "no cap up to {PROBE_TO_MB} MiB converts: {}",
                refused.join(", ")
            ),
            json!({}),
        ))
    }
}

pub(super) fn breaks(entry: &Value) -> bool {
    entry["tool"] == "iqleb"
        && entry["id"] != "stress_ulimit_probe"
        && entry["status"] != "ok"
        && entry["status"] != "skip"
}

pub(super) fn run(args: &[String]) -> Result<(), Stop> {
    let options = parse(args).map_err(Stop::Usage)?;
    let root = crate::repo_root()?;
    let iqleb = match &options.bin {
        Some(path) => std::path::absolute(path).map_err(|error| error.to_string())?,
        None => std::path::absolute(built_cli(&root)?).map_err(|error| error.to_string())?,
    };
    let tools = probe_all(&iqleb, None, "stress")?;
    let corpus_dir = options
        .corpus_dir
        .as_ref()
        .map(std::path::absolute)
        .transpose()
        .map_err(|error| error.to_string())?;
    let loaded = Loaded::new(&options.tier, corpus_dir)?;
    let fixture = |id: &str| {
        loaded
            .fixture(id)
            .ok_or_else(|| format!("fixture {id} is not in manifest.json"))
    };
    let tool = |id: &str| {
        tools
            .iter()
            .find(|tool| tool.id == id)
            .ok_or_else(|| format!("no tool {id}"))
    };
    let stage = Stage {
        bench: loaded.bench(),
        iqleb: tool("iqleb")?,
    };
    let mut entries = Vec::new();
    let mut add = |id: &str, fixture: &str, tool: &str, result: Result<Value, String>| {
        entries.push(result.unwrap_or_else(|error| {
            let extra = json!({"validation": {"passed": false, "details": error}});
            entry(id, fixture, tool, "failed", "could not be run", extra)
        }));
    };
    for workload in &CONVERSIONS {
        for budget in &options.budgets {
            println!("{} ({budget} MiB)", workload.id);
            let result = stage.conversion(workload, &fixture(workload.fixture)?, *budget);
            add(workload.id, workload.fixture, "iqleb", result);
        }
    }
    let csv = fixture("csv_mixed")?;
    for (to, floor) in FLOORS {
        let result = stage.refusal(&csv, to, floor);
        add("stress_budget_floor_refusal", "csv_mixed", "iqleb", result);
    }
    println!("cancellation and memory caps");
    let result = stage.cancellation(&csv);
    add("stress_sigint_cancel", "csv_mixed", "iqleb", result);
    for (id, tool) in [
        ("stress_csv_to_parquet", stage.iqleb),
        ("stress_baseline_pandas_512m", tool("pandas_pyarrow")?),
    ] {
        add(id, "csv_mixed", tool.id, stage.under_cap(tool, id, &csv));
    }
    if options.docker {
        let result = stage.docker(&csv);
        add("stress_docker_cgroup_512m", "csv_mixed", "iqleb", result);
    }
    if options.ulimit_probe {
        let result = stage.address_space(&csv);
        add("stress_ulimit_probe", "csv_mixed", "iqleb", result);
    }
    let broken: Vec<String> = entries
        .iter()
        .filter(|entry| breaks(entry))
        .map(|entry| {
            format!(
                "{} ({}): {}",
                entry["id"], entry["status"], entry["validation"]["details"]
            )
        })
        .collect();
    let caveats = caveats(&options);
    let files = (options.output, options.markdown);
    loaded.publish(&tools, "stress", &entries, caveats, files)?;
    if broken.is_empty() {
        return Ok(());
    }
    Err(Stop::Failed(format!(
        "{} stress runs failed:\n{}",
        broken.len(),
        broken.join("\n")
    )))
}

fn caveats(options: &Options) -> Vec<String> {
    let mut caveats = vec![
        format!("Measured on {} only; other operating systems were not exercised.", std::env::consts::OS),
        "Stress runs only: each scenario runs once, with a warm cache, so its times are not a speed comparison.".into(),
        "Peak temporary disk is sampled every 50 ms and counts the hidden output file while it grows; a shorter conversion can read 0.".into(),
    ];
    if options.tier != "large" {
        caveats.push(format!("The {} files are smaller than the 2 GB of the specification; only the large tier shows that memory stays bounded on them.", options.tier));
    }
    caveats
}
