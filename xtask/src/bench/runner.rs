use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::stats::{iqr, median, percentile, throughput};
use super::tools::{probe_all, Tool, IDS};
use super::workloads::{invocation, missing_part, Invocation, Job, Workload, TABULAR};
use super::{corpus, host, render, schema, Stop};
use crate::checksums::hash_file;
use crate::fuzz_smoke::civil_date;
use crate::hostile_replay::{built_cli, spawn};

const KILL_AFTER: Duration = Duration::from_secs(2 * 60 * 60);
const MESSAGE_KEPT: usize = 400;
const THREAD_CONTROLS: [&str; 4] = [
    "POLARS_MAX_THREADS",
    "OMP_NUM_THREADS",
    "RAYON_NUM_THREADS",
    "MAX_CONCURRENCY",
];

#[derive(Debug, PartialEq)]
pub(super) struct Options {
    pub(super) tier: String,
    pub(super) group: String,
    pub(super) modes: Vec<&'static str>,
    pub(super) iterations: usize,
    pub(super) warmup: usize,
    pub(super) cold_cache: bool,
    bin: Option<PathBuf>,
    tools: Option<Vec<String>>,
    corpus_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    markdown: Option<PathBuf>,
}

pub(super) fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        tier: "smoke".into(),
        group: "all".into(),
        modes: vec!["single", "default"],
        iterations: 0,
        warmup: 1,
        cold_cache: false,
        bin: None,
        tools: None,
        corpus_dir: None,
        output: None,
        markdown: None,
    };
    let mut iterations = None;
    let mut flags = args.iter();
    while let Some(flag) = flags.next() {
        if flag == "--cold-cache" {
            options.cold_cache = true;
            continue;
        }
        let mut value = || {
            flags
                .next()
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        let count = |text: String| {
            text.parse::<usize>()
                .map_err(|_| format!("{flag} needs a whole number, not '{text}'"))
        };
        match flag.as_str() {
            "--tier" => options.tier = value()?,
            "--group" => options.group = value()?,
            "--threads" => {
                options.modes = match value()?.as_str() {
                    "single" => vec!["single"],
                    "default" => vec!["default"],
                    "both" => vec!["single", "default"],
                    other => return Err(format!("unknown thread mode '{other}'")),
                }
            }
            "--iterations" => iterations = Some(count(value()?)?),
            "--warmup" => options.warmup = count(value()?)?,
            "--bin" => options.bin = Some(value()?.into()),
            "--tools" => {
                options.tools = Some(value()?.split(',').map(|name| name.trim().into()).collect())
            }
            "--corpus-dir" => options.corpus_dir = Some(value()?.into()),
            "--output" => options.output = Some(value()?.into()),
            "--markdown" => options.markdown = Some(value()?.into()),
            other => return Err(format!("unknown flag '{other}'")),
        }
    }
    if !corpus::TIERS.contains(&options.tier.as_str()) {
        return Err(format!("unknown tier '{}'", options.tier));
    }
    match options.group.as_str() {
        "all" | "tabular" => {}
        "cold-start" | "footprint" | "secondary" => {
            return Err(format!("--group {} is not built yet", options.group))
        }
        other => return Err(format!("unknown group '{other}'")),
    }
    if let Some(unknown) = options
        .tools
        .iter()
        .flatten()
        .find(|name| !IDS.contains(&name.as_str()))
    {
        return Err(format!("unknown tool '{unknown}'"));
    }
    options.iterations = iterations.unwrap_or(if options.tier == "standard" { 5 } else { 3 });
    if options.iterations == 0 {
        return Err("--iterations must be at least 1".into());
    }
    Ok(options)
}

#[cfg(target_os = "linux")]
fn cool(input: &Path) -> Result<&'static str, String> {
    use std::os::fd::AsRawFd;
    const DONTNEED: i32 = 4;
    extern "C" {
        fn sync();
        fn posix_fadvise(file: i32, offset: i64, length: i64, advice: i32) -> i32;
    }
    #[allow(unsafe_code)]
    unsafe {
        sync();
    }
    if fs::write("/proc/sys/vm/drop_caches", "1").is_ok() {
        return Ok("cold_drop_caches");
    }
    let file = File::open(input).map_err(|error| error.to_string())?;
    #[allow(unsafe_code)]
    let refused = unsafe { posix_fadvise(file.as_raw_fd(), 0, 0, DONTNEED) };
    match refused {
        0 => Ok("cold_fadvise"),
        code => Err(format!("posix_fadvise failed with error {code}")),
    }
}

#[cfg(not(target_os = "linux"))]
fn cool(_input: &Path) -> Result<&'static str, String> {
    Err("--cold-cache works on Linux only".into())
}

struct Round {
    sample: Option<Value>,
    passed: Result<String, String>,
    exited_ok: bool,
    counter: &'static str,
}

pub(super) struct Fixture<'a> {
    pub(super) format: &'a str,
    pub(super) path: PathBuf,
    pub(super) bytes: u64,
    pub(super) expected: &'a Value,
    pub(super) tables: Vec<String>,
}

pub(super) struct Bench<'a> {
    pub(super) validator: &'a Path,
    pub(super) scratch: &'a Path,
}

pub(super) fn fresh_dir(dir: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(format!("emptying {}: {error}", dir.display()))
        }
        _ => {}
    }
    fs::create_dir_all(dir).map_err(|error| format!("creating {}: {error}", dir.display()))
}

pub(super) fn outputs(dir: &Path) -> Result<Vec<(PathBuf, u64)>, String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let bytes = entry.metadata().map_err(|error| error.to_string())?.len();
        found.push((entry.path(), bytes));
    }
    found.sort();
    Ok(found)
}

impl Bench<'_> {
    fn check(
        &self,
        format: &str,
        path: &Path,
        rows: &Value,
        columns: &Value,
    ) -> Result<String, String> {
        let output = Command::new(self.validator)
            .args(["validate", "--format", format, "--expected-rows"])
            .arg(rows.to_string())
            .arg("--expected-cols")
            .arg(columns.to_string())
            .arg("--path")
            .arg(path)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("could not start the validator: {error}"))?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
        if output.status.success() {
            Ok(text(&output.stdout))
        } else {
            Err(text(&output.stderr))
        }
    }

    pub(super) fn validate(
        &self,
        workload: &Workload,
        expected: &Value,
        files: &[(PathBuf, u64)],
    ) -> Result<String, String> {
        let tables = schema::items(expected, "table_columns");
        let wanted = tables.len().max(1);
        if files.len() != wanted {
            return Err(format!("{} output files instead of {wanted}", files.len()));
        }
        let codec = match workload.codec {
            Some("snappy") => "codec=SNAPPY",
            Some(_) => "codec=ZSTD",
            None => "",
        };
        let checked = |path: &Path, expected: &Value| {
            let details = self.check(workload.to, path, &expected["rows"], &expected["columns"])?;
            if details.ends_with(codec) {
                Ok(details)
            } else {
                Err(format!("{details}, but the workload asks for {codec}"))
            }
        };
        if tables.is_empty() {
            return checked(&files[0].0, expected);
        }
        for table in tables {
            let name = table["table"].as_str().unwrap_or_default();
            let (path, _) = files
                .iter()
                .find(|(path, _)| {
                    path.file_stem()
                        .is_some_and(|stem| stem.to_string_lossy().ends_with(name))
                })
                .ok_or_else(|| format!("no output for table {name}"))?;
            checked(path, table)?;
        }
        Ok(format!(
            "{wanted} tables verified: {} rows, {codec}",
            expected["rows"]
        ))
    }

    fn round(
        &self,
        workload: &Workload,
        fixture: &Fixture,
        call: &Invocation,
    ) -> Result<Round, String> {
        let dir = self.scratch.join("out");
        fresh_dir(&dir)?;
        let create = |path: &Path| {
            File::create(path).map_err(|error| format!("creating {}: {error}", path.display()))
        };
        let messages = self.scratch.join("stderr.txt");
        let mut command = Command::new(&call.argv[0]);
        command
            .args(&call.argv[1..])
            .stdin(Stdio::null())
            .stderr(create(&messages)?);
        match &call.stdout {
            Some(path) => command.stdout(create(path)?),
            None => command.stdout(Stdio::piped()),
        };
        clean_environment(&mut command);
        command.envs(call.env.iter().copied());
        let measured = match spawn::measure(command, KILL_AFTER) {
            Ok(measured) => measured,
            Err(error) => {
                return Ok(Round {
                    sample: None,
                    passed: Err(error),
                    exited_ok: false,
                    counter: "not measured",
                })
            }
        };
        let wall_ms = measured.observed.secs * 1_000.0;
        let files = outputs(&dir)?;
        let passed = if measured.observed.exited_ok {
            self.validate(workload, fixture.expected, &files)
        } else {
            let errors = fs::read(&messages).unwrap_or_default();
            let errors = String::from_utf8_lossy(&errors);
            let text = message(&errors, &measured.observed.stdout);
            Err(ending(
                measured.exit_code,
                measured.observed.signal,
                measured.observed.secs,
                &text,
            ))
        };
        Ok(Round {
            sample: Some(json!({
                "wall_ms": rounded(wall_ms),
                "throughput_mib_s": rounded(throughput(fixture.bytes, wall_ms)),
                "peak_rss_bytes": measured.peak_bytes,
                "output_bytes": files.iter().map(|(_, bytes)| bytes).sum::<u64>(),
                "exit_code": measured.exit_code.unwrap_or(-1),
            })),
            passed,
            exited_ok: measured.observed.exited_ok,
            counter: measured.counter,
        })
    }
}

pub(super) fn clean_environment(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text.starts_with("IQLEB_") || THREAD_CONTROLS.contains(&text.as_ref()) {
            command.env_remove(&name);
        }
    }
}

pub(super) fn message(errors: &str, output: &str) -> String {
    let text = format!("{}\n{}", output.trim(), errors.trim());
    let kept: Vec<char> = text.trim().chars().rev().take(MESSAGE_KEPT).collect();
    kept.into_iter().rev().collect()
}

pub(super) fn ending(code: Option<i32>, signal: Option<i32>, secs: f64, text: &str) -> String {
    let end = match (signal, code) {
        (Some(signal), _) => format!("ended by signal {signal} after {secs:.0} s"),
        (None, Some(code)) if text.is_empty() => format!("exit {code} without a message"),
        _ => return text.to_owned(),
    };
    format!("{end}: {text}").trim_end_matches(": ").to_owned()
}

fn counter(entry: &Value) -> &str {
    let notes = entry["notes"].as_str().unwrap_or_default();
    notes.split("; ").next().unwrap_or_default()
}

pub(super) fn rounded(value: f64) -> f64 {
    (value * 1_000.0).round() / 1_000.0
}

pub(super) fn summary(samples: &[Value]) -> Value {
    let all = |key: &str| -> Vec<f64> {
        samples
            .iter()
            .filter_map(|sample| sample[key].as_f64())
            .collect()
    };
    let (wall, rss) = (all("wall_ms"), all("peak_rss_bytes"));
    json!({
        "median_wall_ms": rounded(median(&wall)),
        "iqr_wall_ms": rounded(iqr(&wall)),
        "p95_wall_ms": rounded(percentile(&wall, 0.95)),
        "median_throughput_mib_s": rounded(median(&all("throughput_mib_s"))),
        "peak_rss_max_bytes": percentile(&rss, 1.0) as u64,
        "peak_rss_median_bytes": median(&rss) as u64,
        "output_bytes": median(&all("output_bytes")) as u64,
    })
}

struct Lane<'a> {
    tool: &'a Tool,
    call: Option<Invocation>,
    rounds: Vec<Round>,
    skip: Option<String>,
}

impl Lane<'_> {
    fn broken(&self) -> bool {
        self.rounds
            .last()
            .is_some_and(|round| round.passed.is_err())
    }

    fn entry(&self, workload: &Workload, bytes: u64, mode: &str, cache: &str) -> Value {
        let samples: Vec<Value> = self
            .rounds
            .iter()
            .filter_map(|round| round.sample.clone())
            .collect();
        let command = self.call.as_ref().map_or(&[][..], |call| &call.argv);
        let (status, validation, notes) = match (self.rounds.last(), &self.skip) {
            (Some(round), _) => {
                let (status, details) = match &round.passed {
                    Ok(details) => ("ok", details),
                    Err(details) if round.exited_ok => ("validation_failed", details),
                    Err(details) => ("failed", details),
                };
                let mut notes = round.counter.to_owned();
                for (name, value) in self.call.iter().flat_map(|call| &call.env) {
                    notes.push_str(&format!("; {name}={value}"));
                }
                if self.call.iter().any(|call| call.stdout.is_some()) {
                    notes.push_str("; stdout goes to the output file");
                }
                let validation = json!({"passed": status == "ok", "details": details});
                (status, validation, notes)
            }
            (None, reason) => (
                "skip",
                Value::Null,
                format!("SKIP: {}", reason.as_deref().unwrap_or("not run")),
            ),
        };
        json!({
            "id": workload.id,
            "group": "tabular",
            "family": "tabular",
            "fixture_id": workload.fixture,
            "input_bytes": bytes,
            "tool": self.tool.id,
            "threads_mode": mode,
            "cache_mode": cache,
            "status": status,
            "command": command,
            "samples": samples,
            "summary": if status == "ok" { summary(&samples) } else { Value::Null },
            "validation": validation,
            "notes": notes,
        })
    }
}

fn fixture<'a>(manifest: &'a Value, dir: &Path, id: &str) -> Option<Fixture<'a>> {
    let found = schema::items(manifest, "fixtures")
        .iter()
        .find(|fixture| fixture["id"] == id)?;
    Some(Fixture {
        format: found["format"].as_str()?,
        path: dir.join(found["relative_path"].as_str()?),
        bytes: found["bytes"].as_u64()?,
        expected: &found["expected"],
        tables: schema::items(&found["expected"], "table_columns")
            .iter()
            .filter_map(|table| table["table"].as_str().map(str::to_owned))
            .collect(),
    })
}

fn measure(
    bench: &Bench,
    options: &Options,
    tools: &[Tool],
    workload: &Workload,
    fixture: Option<&Fixture>,
    mode: &str,
) -> Result<Vec<Value>, String> {
    let mut cache = "warm";
    let mut lanes: Vec<Lane> = tools
        .iter()
        .filter(|tool| tool.id == "iqleb" || workload.rivals.contains(&tool.id))
        .map(|tool| {
            let mut lane = Lane {
                tool,
                call: None,
                rounds: Vec::new(),
                skip: tool.skip.clone(),
            };
            match fixture {
                None => {
                    lane.skip = Some(format!(
                        "fixture {} is not in manifest.json",
                        workload.fixture
                    ))
                }
                Some(fixture) if lane.skip.is_none() => {
                    let job = Job {
                        workload,
                        format: fixture.format,
                        input: &fixture.path,
                        tables: &fixture.tables,
                        single: mode == "single",
                    };
                    lane.skip = missing_part(tool, &job);
                    if lane.skip.is_none() {
                        lane.call = Some(invocation(tool, &job, &bench.scratch.join("out")));
                    }
                }
                Some(_) => {}
            }
            lane
        })
        .collect();
    if let Some(fixture) = fixture {
        for round in 0..options.warmup + options.iterations {
            for lane in lanes.iter_mut().filter(|lane| !lane.broken()) {
                let Some(call) = &lane.call else { continue };
                if options.cold_cache {
                    cache = cool(&fixture.path)?;
                }
                let done = bench.round(workload, fixture, call)?;
                if round >= options.warmup || done.passed.is_err() {
                    lane.rounds.push(done);
                }
            }
        }
    }
    let bytes = fixture.map_or(0, |fixture| fixture.bytes);
    Ok(lanes
        .iter()
        .map(|lane| lane.entry(workload, bytes, mode, cache))
        .collect())
}

pub(super) fn require_smaller_bare_zstd(entries: &mut [Value]) {
    let size = |id: &str, mode: &Value| {
        entries
            .iter()
            .find(|entry| {
                entry["id"] == id
                    && entry["tool"] == "iqleb"
                    && entry["threads_mode"] == *mode
                    && entry["status"] == "ok"
            })
            .and_then(|entry| entry["summary"]["output_bytes"].as_u64())
    };
    let larger: Vec<(Value, String)> = ["single", "default"]
        .into_iter()
        .map(Value::from)
        .filter_map(|mode| {
            let zstd = size("csv_to_parquet_zstd_bare", &mode)?;
            let snappy = size("csv_to_parquet_snappy", &mode)?;
            (zstd >= snappy).then(|| {
                let details = format!("{zstd} bytes is not smaller than the {snappy} of Snappy");
                (mode, details)
            })
        })
        .collect();
    for (mode, details) in larger {
        for entry in entries.iter_mut() {
            if entry["id"] == "csv_to_parquet_zstd_bare" && entry["threads_mode"] == mode {
                entry["status"] = "validation_failed".into();
                entry["summary"] = Value::Null;
                entry["validation"] = json!({"passed": false, "details": details});
            }
        }
    }
}

pub(super) fn caveats(options: &Options, entries: &[Value]) -> Vec<String> {
    let mut caveats = vec![
        format!(
            "Measured on {} only; other operating systems were not exercised.",
            std::env::consts::OS
        ),
        "Group 1 only: cold start, footprint and the image, document and archive families are not measured yet; the stress runs have their own command, cargo xtask bench stress.".into(),
        "DuckDB, Polars and PyArrow load or scan data with vectorised, multi-threaded engines and infer types by their own rules; Iqleb streams within a memory budget, so equal rows and columns do not mean equal types.".into(),
        "Bare --codec zstd is level 3; cross-tool Zstd uses explicit --codec zstd:3.".into(),
    ];
    if options.tier == "smoke" {
        caveats.push("The smoke files are about 1 MB or less, so most of a time here is the start of the program, above all for Python tools; use the standard or large tier to compare conversion speed.".into());
    }
    if options.bin.is_some() {
        caveats.push("The iqleb program was given with --bin; the build section describes the required build and was not checked against it.".into());
    }
    if options.cold_cache {
        caveats.push("Cold-cache runs drop the page cache when /proc/sys/vm/drop_caches is writable and otherwise ask the kernel to forget the input file only; cache_mode names which.".into());
    }
    let mut other_counters: Vec<&str> = entries
        .iter()
        .filter(|entry| entry["status"] == "ok" && entry["tool"] != "iqleb")
        .filter(|entry| {
            entries.iter().any(|base| {
                base["tool"] == "iqleb"
                    && base["status"] == "ok"
                    && base["id"] == entry["id"]
                    && base["threads_mode"] == entry["threads_mode"]
                    && counter(base) != counter(entry)
            })
        })
        .filter_map(|entry| entry["tool"].as_str())
        .collect();
    other_counters.sort_unstable();
    other_counters.dedup();
    if !other_counters.is_empty() {
        caveats.push(format!(
            "The peak memory of {} was read from another counter than that of Iqleb, named in the notes, so the two cannot be compared.",
            other_counters.join(", ")
        ));
    }
    for (key, words) in [
        ("median_wall_ms", "faster"),
        ("peak_rss_max_bytes", "smaller in memory"),
    ] {
        let better: Vec<String> = entries
            .iter()
            .filter(|entry| entry["status"] == "ok" && entry["tool"] != "iqleb")
            .filter(|entry| {
                entries.iter().any(|base| {
                    base["tool"] == "iqleb"
                        && base["status"] == "ok"
                        && base["id"] == entry["id"]
                        && base["threads_mode"] == entry["threads_mode"]
                        && (key != "peak_rss_max_bytes" || counter(base) == counter(entry))
                        && base["summary"][key].as_f64() > entry["summary"][key].as_f64()
                })
            })
            .map(|entry| {
                let name = |key: &str| entry[key].as_str().unwrap_or_default().to_owned();
                format!(
                    "{} in {} ({})",
                    name("tool"),
                    name("id"),
                    name("threads_mode")
                )
            })
            .collect();
        if !better.is_empty() {
            caveats.push(format!(
                "Other tools were {words} than Iqleb: {}.",
                better.join(", ")
            ));
        }
    }
    caveats
}

fn now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        civil_date(seconds),
        seconds / 3_600 % 24,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("creating {}: {error}", parent.display()))?;
    }
    fs::write(path, text).map_err(|error| format!("writing {}: {error}", path.display()))?;
    println!("wrote {}", path.display());
    Ok(())
}

pub(super) struct Loaded {
    root: PathBuf,
    tier: String,
    manifest_path: PathBuf,
    manifest: Value,
    validator: PathBuf,
    results: PathBuf,
    scratch: PathBuf,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.scratch);
    }
}

impl Loaded {
    pub(super) fn new(tier: &str, corpus_dir: Option<PathBuf>) -> Result<Self, String> {
        let root = crate::repo_root()?;
        let manifest_path = corpus::ensure(&root, tier, corpus_dir, false)?;
        let bytes = fs::read(&manifest_path).map_err(|error| error.to_string())?;
        let results = corpus::target_dir(&root).join("bench-results");
        Ok(Self {
            tier: tier.to_owned(),
            manifest: serde_json::from_slice(&bytes).map_err(|error| error.to_string())?,
            manifest_path,
            validator: corpus::built_helper(&root)?,
            scratch: results.join("scratch").join(std::process::id().to_string()),
            results,
            root,
        })
    }

    pub(super) fn bench(&self) -> Bench<'_> {
        Bench {
            validator: &self.validator,
            scratch: &self.scratch,
        }
    }

    pub(super) fn fixture(&self, id: &str) -> Option<Fixture<'_>> {
        let dir = self.manifest_path.parent().unwrap_or(&self.root);
        fixture(&self.manifest, dir, id)
    }

    pub(super) fn publish(
        &self,
        tools: &[Tool],
        section: &str,
        entries: &[Value],
        caveats: Vec<String>,
        (output, markdown): (Option<PathBuf>, Option<PathBuf>),
    ) -> Result<(), String> {
        let records: serde_json::Map<String, Value> = tools
            .iter()
            .map(|tool| (tool.id.to_owned(), tool.record()))
            .collect();
        let mut document = json!({
            "schema_version": schema::VERSION,
            "generated_at_utc": now(),
            "git": host::git(&self.root)?,
            "build": host::build(),
            "host": host::host(&self.results),
            "corpus": {
                "tier": self.tier,
                "manifest_sha256": hash_file(&self.manifest_path)?,
                "seed": self.manifest["seed"],
            },
            "tools": records,
            "workloads": [],
            "cold_start": [],
            "footprint": [],
            "stress": [],
            "caveats": caveats,
        });
        document[section] = json!(entries);
        let rendered = render::markdown(&document)?;
        let text = serde_json::to_string_pretty(&document).map_err(|error| error.to_string())?;
        let command = if section == "stress" { section } else { "run" };
        let output = output.unwrap_or_else(|| {
            self.results
                .join(format!("{command}-{}.v1.json", self.tier))
        });
        write(&output, &(text + "\n"))?;
        match &markdown {
            Some(path) => write(path, &rendered),
            None => Ok(()),
        }
    }
}

pub(super) fn run(args: &[String]) -> Result<(), Stop> {
    let options = parse(args).map_err(Stop::Usage)?;
    let root = crate::repo_root()?;
    let iqleb = match &options.bin {
        Some(path) => std::path::absolute(path).map_err(|error| error.to_string())?,
        None => built_cli(&root)?,
    };
    let tools = probe_all(&iqleb, options.tools.as_deref(), &options.group)?;
    let loaded = Loaded::new(&options.tier, options.corpus_dir.clone())?;
    let bench = loaded.bench();
    let mut entries = Vec::new();
    for mode in &options.modes {
        for workload in &TABULAR {
            println!("{} ({mode})", workload.id);
            let fixture = loaded.fixture(workload.fixture);
            entries.extend(measure(
                &bench,
                &options,
                &tools,
                workload,
                fixture.as_ref(),
                mode,
            )?);
        }
    }
    require_smaller_bare_zstd(&mut entries);
    let caveats = caveats(&options, &entries);
    let files = (options.output, options.markdown);
    loaded.publish(&tools, "workloads", &entries, caveats, files)?;
    let broken: Vec<String> = entries
        .iter()
        .filter(|entry| entry["status"] != "ok" && entry["status"] != "skip")
        .map(|entry| {
            format!(
                "{} {} ({}): {}",
                entry["tool"], entry["id"], entry["status"], entry["validation"]["details"]
            )
        })
        .collect();
    if broken.is_empty() {
        return Ok(());
    }
    Err(Stop::Failed(format!(
        "{} measurements failed:\n{}",
        broken.len(),
        broken.join("\n")
    )))
}
