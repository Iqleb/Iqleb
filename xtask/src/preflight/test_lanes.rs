use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};

use super::build_jobs::meminfo_kib;
use super::exec::cargo_test_args;
use super::failed_tests::{run_collecting, Collector, RERUN_PREFIX};
use super::step_timing::Timing;
use super::steps::{FULL_TEST_ARGS, HEAVY_TEST_PASSES};

pub(crate) const LANES_ENV: &str = "IQLEB_TEST_LANES";
pub(super) const REPORT_SETTING: &str = "report";
const EVIDENCE_FILE: &str = "iqleb-test-lane-evidence.txt";
const SAMPLE_EVERY: Duration = Duration::from_secs(10);
const PROBE_LIMIT: Duration = Duration::from_secs(30);
pub(super) const RESERVE_MIB: u64 = 4096;
pub(super) const MIB_PER_LANE: u64 = 3430;
pub(super) const MAX_LANES: u64 = 4;
const SECONDS_FILE: &str = "iqleb-test-lane-seconds.txt";
const SWEEP_WORKERS_ENV: &str = "IQLEB_TEST_WORKERS";
const HEAVY_TEST_BINARIES: &[(&str, &str)] = &[
    ("iqleb-core", "integration_media"),
    ("iqleb-core", "iqleb_core"),
    ("iqleb-image", "integration"),
];
pub(super) const TIMED_TEST_BINARIES: &[&str] = &[
    "claim_sweep",
    "probe_sweep",
    "resource_pools",
    "sqlite_database_files",
    "sqlite_refusals",
    "webp_fan_out_memory",
    "wide_csv_early_ceiling",
];
const CHAINED_PACKAGES: &[&str] = &["iqleb-cli", "xtask"];

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Lanes {
    pub(crate) pool: usize,
    pub(crate) rules: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Binary {
    pub(crate) package: String,
    pub(crate) version: String,
    pub(crate) name: String,
    pub(crate) unit: bool,
    pub(crate) exe: PathBuf,
    pub(crate) manifest: PathBuf,
    pub(crate) source: String,
}

pub(crate) struct Finished {
    pub(crate) binary: Binary,
    pub(crate) passed: bool,
    pub(crate) output: Vec<u8>,
    pub(crate) secs: f64,
}

impl Binary {
    pub(crate) fn key(&self) -> String {
        format!("{} {}", self.package, self.name)
    }

    pub(crate) fn running_line(&self) -> String {
        let unit = if self.unit { "unittests " } else { "" };
        format!(
            "     Running {unit}{} ({})",
            self.source,
            self.exe.display()
        )
    }

    pub(super) fn runs_serially(&self) -> bool {
        let name = self.name.as_str();
        HEAVY_TEST_BINARIES.contains(&(self.package.as_str(), name))
            || self.timed()
            || self.package == "iqleb-core" && HEAVY_TEST_PASSES.concat().contains(&name)
    }

    fn timed(&self) -> bool {
        self.package == "iqleb-core" && TIMED_TEST_BINARIES.contains(&self.name.as_str())
    }

    fn chained(&self) -> bool {
        CHAINED_PACKAGES.contains(&self.package.as_str())
    }

    fn class(&self) -> &'static str {
        if self.timed() {
            "timed"
        } else if self.runs_serially() {
            "heavy"
        } else if self.chained() {
            "chain"
        } else {
            "pool"
        }
    }
}

pub(super) fn lanes_for(free_mib: u64) -> u64 {
    (free_mib.saturating_sub(RESERVE_MIB) / MIB_PER_LANE).min(MAX_LANES)
}

pub(super) fn sweep_workers(cpus: usize, lanes: &Lanes, test_threads: usize) -> usize {
    let beside = if lanes.rules {
        lanes.pool
    } else {
        lanes.pool.saturating_sub(1)
    };
    cpus.saturating_sub(beside * test_threads).max(1)
}

pub(crate) fn choose(
    base_args: &[&str],
    setting: Option<&str>,
    hosted: bool,
    free_mib: impl FnOnce() -> Option<u64>,
) -> Result<Option<Lanes>, String> {
    if base_args != FULL_TEST_ARGS {
        return Ok(None);
    }
    match setting.map(str::trim).filter(|value| !value.is_empty()) {
        Some(REPORT_SETTING) => {
            let free = if hosted { None } else { free_mib() };
            let chosen = default_lanes(free);
            if chosen.is_none() {
                eprintln!("{}", serial_reason(hosted, free));
            }
            Ok(chosen)
        }
        Some(value) => match value.parse::<usize>() {
            Ok(0) => Ok(None),
            Ok(pool) => Ok(Some(Lanes { pool, rules: false })),
            Err(_) => Err(format!(
                "{LANES_ENV}={value}: expected 0, a positive whole number or {REPORT_SETTING}"
            )),
        },
        None if hosted => Ok(None),
        None => Ok(default_lanes(free_mib())),
    }
}

fn default_lanes(free_mib: Option<u64>) -> Option<Lanes> {
    free_mib
        .map(lanes_for)
        .filter(|lanes| *lanes >= 2)
        .map(|lanes| Lanes {
            pool: lanes as usize - 1,
            rules: true,
        })
}

pub(super) fn serial_reason(hosted: bool, free_mib: Option<u64>) -> String {
    let why = match free_mib {
        _ if hosted => "CI is set".to_string(),
        None => "free memory was not read".to_string(),
        Some(free) => format!(
            "{free} MiB free, two lanes need {} MiB",
            RESERVE_MIB + 2 * MIB_PER_LANE
        ),
    };
    format!("lane evidence: serial path: {why}")
}

pub(super) fn available_mib(meminfo: &str) -> Option<u64> {
    Some(meminfo_kib(meminfo, "MemAvailable:")? / 1024)
}

pub(crate) fn free_mib() -> Option<u64> {
    read_free_mib(|command| Some(command.output().ok()?.stdout))
}

fn sampled_free_mib() -> Option<u64> {
    read_free_mib(|command| bounded_stdout(command, PROBE_LIMIT))
}

fn read_free_mib(probe: impl FnOnce(&mut Command) -> Option<Vec<u8>>) -> Option<u64> {
    if cfg!(windows) {
        let mut command = Command::new("powershell");
        command
            .args([
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory).AvailableMBytes",
            ])
            .stdin(Stdio::null());
        let output = probe(&mut command)?;
        String::from_utf8_lossy(&output).trim().parse().ok()
    } else {
        available_mib(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }
}

pub(super) fn bounded_stdout(command: &mut Command, limit: Duration) -> Option<Vec<u8>> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    while child.try_wait().ok()?.is_none() {
        if started.elapsed() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Some(child.wait_with_output().ok()?.stdout)
}

pub(crate) fn binaries(json: &str) -> Vec<Binary> {
    let mut found: Vec<Binary> = Vec::new();
    for line in json.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if value["reason"] != "compiler-artifact" || value["profile"]["test"] != true {
            continue;
        }
        let (Some(exe), Some(manifest), Some(id), Some(name), Some(src), Some(kinds)) = (
            value["executable"].as_str(),
            value["manifest_path"].as_str(),
            value["package_id"].as_str(),
            value["target"]["name"].as_str(),
            value["target"]["src_path"].as_str(),
            value["target"]["kind"].as_array(),
        ) else {
            continue;
        };
        let Some((url, spec)) = id.rsplit_once('#') else {
            continue;
        };
        let (package, version) = match spec.split_once('@') {
            Some((package, version)) => (package, version),
            None => (url.rsplit('/').next().unwrap_or(url), spec),
        };
        let manifest = PathBuf::from(manifest);
        let root = manifest.parent().unwrap_or(Path::new(""));
        let source = Path::new(src).strip_prefix(root).unwrap_or(Path::new(src));
        let binary = Binary {
            package: package.to_string(),
            version: version.to_string(),
            name: name.to_string(),
            unit: !kinds.iter().any(|kind| kind == "test"),
            exe: PathBuf::from(exe),
            source: source.display().to_string(),
            manifest,
        };
        if !found.iter().any(|seen| seen.exe == binary.exe) {
            found.push(binary);
        }
    }
    found
}

pub(crate) fn arrange(
    binaries: Vec<Binary>,
    rules: bool,
    seconds: &BTreeMap<String, f64>,
) -> (Vec<Binary>, Vec<Vec<Binary>>) {
    let cost = |binary: &Binary| seconds.get(&binary.key()).copied().unwrap_or(f64::INFINITY);
    let (mut serial, rest): (Vec<Binary>, Vec<Binary>) = binaries
        .into_iter()
        .partition(|binary| rules && binary.runs_serially());
    serial.sort_by(|a, b| cost(b).total_cmp(&cost(a)));
    let (mut chained, others): (Vec<Binary>, Vec<Binary>) =
        rest.into_iter().partition(Binary::chained);
    chained.sort_by_key(|binary| binary.package == "xtask");
    let mut pool: Vec<Vec<Binary>> = others.into_iter().map(|binary| vec![binary]).collect();
    if !chained.is_empty() {
        pool.push(chained);
    }
    let total = |job: &Vec<Binary>| job.iter().map(cost).sum::<f64>();
    pool.sort_by(|a, b| total(b).total_cmp(&total(a)));
    (serial, pool)
}

pub(crate) fn schedule<R: Send>(
    serial: Vec<Binary>,
    pool: Vec<Vec<Binary>>,
    width: usize,
    run: impl Fn(&Binary) -> R + Sync,
    mut done: impl FnMut(R),
) {
    let queue = Mutex::new(VecDeque::from(pool));
    let (sender, receiver) = mpsc::channel();
    std::thread::scope(|scope| {
        let run = &run;
        let queue = &queue;
        if !serial.is_empty() {
            let sender = sender.clone();
            scope.spawn(move || {
                for binary in &serial {
                    let _ = sender.send(run(binary));
                }
            });
        }
        for _ in 0..width {
            let sender = sender.clone();
            scope.spawn(move || loop {
                let next = queue.lock().map(|mut jobs| jobs.pop_front());
                let Ok(Some(job)) = next else {
                    break;
                };
                for binary in &job {
                    let _ = sender.send(run(binary));
                }
            });
        }
        drop(sender);
        for finished in receiver {
            done(finished);
        }
    });
}

pub(crate) fn test_command(mut command: Command, binary: &Binary) -> Command {
    let dir = binary.manifest.parent().unwrap_or(Path::new("."));
    command
        .current_dir(dir)
        .env("CARGO_MANIFEST_DIR", dir)
        .env("CARGO_MANIFEST_PATH", &binary.manifest)
        .env("CARGO_PKG_NAME", &binary.package)
        .env("CARGO_PKG_VERSION", &binary.version)
        .env(
            "CARGO",
            std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()),
        )
        .stdin(Stdio::null());
    command
}

pub(crate) fn tests_in(binary: &Binary, args: &[&str]) -> Result<Vec<String>, String> {
    let output = test_command(Command::new(&binary.exe), binary)
        .args(args)
        .args(["--format", "terse"])
        .output()
        .map_err(|e| format!("could not list {}: {e}", binary.exe.display()))?;
    if !output.status.success() {
        return Err(format!("could not list {}", binary.exe.display()));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_suffix(": test").map(str::to_string))
        .collect())
}

pub(crate) fn execute(
    binary: &Binary,
    names: &[String],
    test_threads: Option<usize>,
    workers: Option<usize>,
) -> Finished {
    let started = format!("lane start: {}\n", binary.key());
    let _ = std::io::stderr().write_all(started.as_bytes());
    let start = Instant::now();
    let mut command = test_command(Command::new(&binary.exe), binary);
    if !names.is_empty() {
        command.arg("--exact").args(names);
    }
    if let Some(threads) = test_threads {
        command
            .env("RUST_TEST_THREADS", threads.to_string())
            .args(["--test-threads".to_string(), threads.to_string()]);
    }
    if let Some(workers) = workers {
        command.env(SWEEP_WORKERS_ENV, workers.to_string());
    }
    let (passed, output) = match command.output() {
        Ok(output) => {
            let mut text = [output.stdout, output.stderr].concat();
            if !output.status.success() {
                text.extend(unsuccessful_line(&binary.exe, output.status).bytes());
            }
            (output.status.success(), text)
        }
        Err(e) => (
            false,
            format!("failed to start {}: {e}\n", binary.exe.display()).into_bytes(),
        ),
    };
    Finished {
        binary: binary.clone(),
        passed,
        output,
        secs: start.elapsed().as_secs_f64(),
    }
}

fn unsuccessful_line(exe: &Path, status: ExitStatus) -> String {
    format!(
        "\nprocess didn't exit successfully: `{}` ({status})\n",
        exe.display()
    )
}

pub(super) fn reruns(
    failed: &[Binary],
    failed_lines: Vec<String>,
    run: impl Fn(&Binary) -> Finished,
    out: &mut impl Write,
) -> Result<(), String> {
    if failed.is_empty() {
        return Ok(());
    }
    let keys: Vec<String> = failed.iter().map(Binary::key).collect();
    let mut message = format!(
        "`cargo {}` failed in lanes: {}",
        FULL_TEST_ARGS.join(" "),
        keys.join(", ")
    );
    for line in failed_lines {
        message.push_str(&format!("\n{line}"));
    }
    for binary in failed {
        let again = run(binary);
        let _ = writeln!(out, "rerun alone: {}", binary.exe.display());
        let _ = out.write_all(&again.output);
        let verdict = if again.passed { "passed" } else { "failed" };
        message.push_str(&format!("\n{RERUN_PREFIX}{} {verdict}", binary.key()));
    }
    Err(message)
}

pub(super) fn seconds_file(exe: &Path) -> Option<PathBuf> {
    let profile = exe.ancestors().find(|dir| dir.ends_with("debug"))?;
    Some(profile.join(SECONDS_FILE))
}

pub(super) fn read_seconds(text: &str) -> BTreeMap<String, f64> {
    text.lines()
        .filter_map(|line| {
            let (key, secs) = line.split_once('\t')?;
            Some((key.to_string(), secs.parse().ok()?))
        })
        .collect()
}

pub(crate) fn recorded_seconds(exe: &Path) -> BTreeMap<String, f64> {
    let text = seconds_file(exe).and_then(|path| std::fs::read_to_string(path).ok());
    read_seconds(&text.unwrap_or_default())
}

fn write_seconds(seconds: &BTreeMap<String, f64>) -> String {
    seconds
        .iter()
        .map(|(key, secs)| format!("{key}\t{secs:.1}\n"))
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    pub(super) began: f64,
    pub(super) ended: f64,
    pub(super) free_mib: Option<u64>,
}

#[derive(Clone, Debug)]
pub(super) struct Span {
    pub(super) binary: Binary,
    pub(super) start: f64,
    pub(super) end: f64,
    pub(super) passed: bool,
}

pub(super) fn sampled<T>(
    every: Duration,
    since: Instant,
    read: impl Fn() -> Option<u64> + Send,
    work: impl FnOnce() -> T,
) -> (T, Vec<Sample>) {
    std::thread::scope(|scope| {
        let (stop, stopped) = mpsc::channel::<()>();
        let sampler = scope.spawn(move || {
            let mut samples = Vec::new();
            loop {
                let began = since.elapsed().as_secs_f64();
                let free_mib = read();
                samples.push(Sample {
                    began,
                    ended: since.elapsed().as_secs_f64(),
                    free_mib,
                });
                if stopped.recv_timeout(every) != Err(mpsc::RecvTimeoutError::Timeout) {
                    break samples;
                }
            }
        });
        let result = work();
        drop(stop);
        (result, sampler.join().unwrap_or_default())
    })
}

fn lowest(samples: impl Iterator<Item = Option<u64>>) -> String {
    samples
        .flatten()
        .min()
        .map_or_else(|| "not read".to_string(), |mib| mib.to_string())
}

pub(super) fn collisions(spans: &[Span]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (at, one) in spans.iter().enumerate() {
        for other in &spans[at + 1..] {
            let exclusive = one.binary.runs_serially() && other.binary.runs_serially()
                || one.binary.chained() && other.binary.chained();
            if exclusive && one.start < other.end && other.start < one.end {
                found.push((one.binary.key(), other.binary.key()));
            }
        }
    }
    found
}

pub(super) fn evidence(
    pool: usize,
    cpus: usize,
    test_threads: Option<usize>,
    measured: &BTreeSet<String>,
    spans: &[Span],
    samples: &[Sample],
) -> String {
    let threads = test_threads.map_or_else(|| "uncapped".to_string(), |n| n.to_string());
    let unread = samples
        .iter()
        .filter(|sample| sample.free_mib.is_none())
        .count();
    let mut text = format!(
        "pool\t{pool}\ncpus\t{cpus}\ntest_threads\t{threads}\nreserve_mib\t{RESERVE_MIB}\n\
         samples\t{}\nunread_samples\t{unread}\nlowest_free_mib\t{}\n\
         binary\tclass\tmeasured_before\tpassed\tstart\tend\tlowest_free_mib\tbeside\n",
        samples.len(),
        lowest(samples.iter().map(|sample| sample.free_mib)),
    );
    for (at, span) in spans.iter().enumerate() {
        let beside: Vec<String> = spans
            .iter()
            .enumerate()
            .filter(|(other, seen)| *other != at && seen.start < span.end && span.start < seen.end)
            .map(|(_, seen)| seen.binary.key())
            .collect();
        let during = samples
            .iter()
            .filter(|sample| span.start <= sample.began && sample.ended <= span.end);
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{:.1}\t{:.1}\t{}\t{}\n",
            span.binary.key(),
            span.binary.class(),
            measured.contains(&span.binary.key()),
            span.passed,
            span.start,
            span.end,
            lowest(during.map(|sample| sample.free_mib)),
            beside.join(", "),
        ));
    }
    for (one, other) in collisions(spans) {
        text.push_str(&format!("collision\t{one}\t{other}\n"));
    }
    text
}

pub(super) fn write_evidence(path: &Path, text: &str, out: &mut impl Write) {
    let line = match std::fs::write(path, text) {
        Ok(()) => format!("lane evidence: {}", path.display()),
        Err(e) => format!("lane evidence: could not write {}: {e}", path.display()),
    };
    let _ = writeln!(out, "{line}");
}

pub(super) fn run(
    repo_root: &Path,
    lanes: &Lanes,
    test_threads: Option<usize>,
    out: &mut impl Write,
) -> Result<Timing, String> {
    let start = Instant::now();
    let mut args = FULL_TEST_ARGS.to_vec();
    args.extend(["--no-run", "--message-format=json-render-diagnostics"]);
    let built = Command::new("cargo")
        .current_dir(repo_root)
        .args(&args)
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("failed to run `cargo {}`: {e}", args.join(" ")))?;
    super::exit_result("cargo", &args, built.status)?;
    let mut timing = Timing::default();
    timing.push_line("Finished `test` profile", start.elapsed().as_secs_f64());
    let binaries = binaries(&String::from_utf8_lossy(&built.stdout));
    let Some(record) = binaries
        .first()
        .and_then(|binary| seconds_file(&binary.exe))
    else {
        return Err("cargo listed no test executables".to_string());
    };
    let mut seconds = read_seconds(&std::fs::read_to_string(&record).unwrap_or_default());
    let (serial, pool) = arrange(binaries, lanes.rules, &seconds);
    let _ = writeln!(
        out,
        "test lanes: {} binaries in the serial lane, {} jobs in a pool of {}",
        serial.len(),
        pool.len(),
        lanes.pool
    );
    let cpus = std::thread::available_parallelism()
        .ok()
        .map(|cpus| cpus.get());
    let workers = test_threads.and_then(|threads| Some(sweep_workers(cpus?, lanes, threads)));
    let report = std::env::var(LANES_ENV).is_ok_and(|value| value.trim() == REPORT_SETTING);
    let measured: BTreeSet<String> = if report {
        seconds.keys().cloned().collect()
    } else {
        BTreeSet::new()
    };
    let mut spans = Vec::new();
    let mut collector = Collector::default();
    let mut failed = Vec::new();
    let lanes_run = || {
        schedule(
            serial,
            pool,
            lanes.pool,
            |binary| {
                let from = start.elapsed().as_secs_f64();
                let finished = execute(binary, &[], test_threads, workers);
                (finished, from, start.elapsed().as_secs_f64())
            },
            |(finished, from, to): (Finished, f64, f64)| {
                let header = format!("{}\n", finished.binary.running_line());
                timing.set_package(&finished.binary.package);
                let output = String::from_utf8_lossy(&finished.output).into_owned();
                for line in std::iter::once(header.as_str()).chain(output.split_inclusive('\n')) {
                    let _ = out.write_all(line.as_bytes());
                    timing.push_line(line, start.elapsed().as_secs_f64());
                    collector.push_line(line);
                }
                let _ = out.flush();
                seconds.insert(finished.binary.key(), finished.secs);
                if report {
                    spans.push(Span {
                        binary: finished.binary.clone(),
                        start: from,
                        end: to,
                        passed: finished.passed,
                    });
                }
                if !finished.passed {
                    failed.push(finished.binary);
                }
            },
        )
    };
    if report {
        let ((), samples) = sampled(SAMPLE_EVERY, start, sampled_free_mib, lanes_run);
        let text = evidence(
            lanes.pool,
            cpus.unwrap_or_default(),
            test_threads,
            &measured,
            &spans,
            &samples,
        );
        write_evidence(&record.with_file_name(EVIDENCE_FILE), &text, out);
    } else {
        lanes_run();
    }
    let _ = std::fs::write(&record, write_seconds(&seconds));
    let lanes_result = reruns(
        &failed,
        collector.lines(),
        |binary| execute(binary, &[], test_threads, None),
        out,
    );
    let mut doc_base = FULL_TEST_ARGS.to_vec();
    doc_base.push("--doc");
    let doc_args = cargo_test_args(&doc_base, test_threads);
    let doc_strs: Vec<&str> = doc_args.iter().map(String::as_str).collect();
    let threads = test_threads.map(|threads| threads.to_string());
    let envs: Vec<(&str, &str)> = threads
        .iter()
        .map(|threads| ("RUST_TEST_THREADS", threads.as_str()))
        .collect();
    let mut doc_out = Vec::new();
    let doc_result = run_collecting(repo_root, &doc_strs, &envs, &mut doc_out).map(|_| ());
    let _ = out.write_all(&doc_out);
    for line in String::from_utf8_lossy(&doc_out).split_inclusive('\n') {
        timing.push_line(line, start.elapsed().as_secs_f64());
    }
    match (lanes_result, doc_result) {
        (Ok(()), Ok(())) => Ok(timing),
        (Err(lanes), Ok(())) => Err(lanes),
        (Ok(()), Err(doc)) => Err(doc),
        (Err(lanes), Err(doc)) => Err(format!("{lanes}\n{doc}")),
    }
}
