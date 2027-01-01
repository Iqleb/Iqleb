mod arrow;
mod codecs;
mod orc;
mod parquet;
mod plan;
mod ranges;
mod xls;

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::checksums::hex;
use plan::{choose, path_hash, structure_offsets, Prng, FORMATS};

const USAGE: &str = "usage: cargo xtask damage-replay [--format <name>] [--budget <N>] \
[--seed <S>] [--exe <path>] [--fixtures <dir>] [--accepted <file>] [--emit-accepted]";
const CONVERSION_LIMIT: Duration = Duration::from_secs(5);
const DEFAULT_BUDGET: usize = 2000;
const SMALL_FIXTURE_BYTES: u64 = 64 * 1024;
const ROW_PREVIEW: usize = 100;

struct Options {
    format: Option<String>,
    budget: usize,
    seed: Option<u64>,
    exe: Option<PathBuf>,
    fixtures: Option<PathBuf>,
    accepted: Option<PathBuf>,
    emit_accepted: bool,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        format: None,
        budget: DEFAULT_BUDGET,
        seed: None,
        exe: None,
        fixtures: None,
        accepted: None,
        emit_accepted: false,
    };
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--format" => options.format = Some(value("--format")?),
            "--budget" => {
                options.budget = value("--budget")?
                    .parse()
                    .map_err(|_| format!("--budget needs a whole number\n{USAGE}"))?;
            }
            "--seed" => {
                options.seed = Some(
                    value("--seed")?
                        .parse()
                        .map_err(|_| format!("--seed needs a whole number\n{USAGE}"))?,
                );
            }
            "--exe" => options.exe = Some(PathBuf::from(value("--exe")?)),
            "--fixtures" => options.fixtures = Some(PathBuf::from(value("--fixtures")?)),
            "--accepted" => options.accepted = Some(PathBuf::from(value("--accepted")?)),
            "--emit-accepted" => options.emit_accepted = true,
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    Ok(options)
}

struct Accepted(Vec<(String, usize, usize)>);

impl Accepted {
    fn parse(text: &str) -> Result<Self, String> {
        let mut entries = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = || {
                format!(
                    "accepted line {}: expected '<fixture path> <first>-<last> <reason>'",
                    index + 1
                )
            };
            let mut parts = line.splitn(3, char::is_whitespace);
            let path = parts.next().ok_or_else(bad)?;
            let range = parts.next().ok_or_else(bad)?;
            if parts.next().is_none_or(|reason| reason.trim().is_empty()) {
                return Err(bad());
            }
            let (first, last) = range.split_once('-').ok_or_else(bad)?;
            let first = first.parse().map_err(|_| bad())?;
            let last = last.parse().map_err(|_| bad())?;
            entries.push((path.to_string(), first, last));
        }
        Ok(Self(entries))
    }

    fn derived(fixtures: &[Fixture]) -> Self {
        let mut entries = Vec::new();
        for fixture in fixtures {
            for range in ranges::value_ranges(fixture.format, &fixture.bytes) {
                entries.push((fixture.relative.clone(), range.first, range.last));
            }
        }
        Self(entries)
    }

    fn allows(&self, path: &str, offset: usize) -> bool {
        self.0
            .iter()
            .any(|(entry, first, last)| entry == path && (*first..=*last).contains(&offset))
    }
}

struct Fixture {
    relative: String,
    format: &'static str,
    extension: String,
    bytes: Vec<u8>,
}

fn collect(dir: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    let io = |error: std::io::Error| format!("could not read '{}': {error}", dir.display());
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(io)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<_, _>>()
        .map_err(io)?;
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(&path, found)?;
        } else {
            found.push(path);
        }
    }
    Ok(())
}

fn load(root: &Path, format: Option<&str>) -> Result<Vec<Fixture>, String> {
    let mut paths = Vec::new();
    collect(root, &mut paths)?;
    let mut fixtures = Vec::new();
    for path in paths {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(name) = FORMATS.iter().find(|name| **name == extension) else {
            continue;
        };
        if format.is_some_and(|wanted| wanted != *name) {
            continue;
        }
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if size == 0 || size > SMALL_FIXTURE_BYTES {
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        fixtures.push(Fixture {
            relative,
            format: name,
            extension,
            bytes: std::fs::read(&path).map_err(|e| e.to_string())?,
        });
    }
    Ok(fixtures)
}

enum Converted {
    Refused,
    Failed,
    TimedOut,
    Output(Vec<u8>),
}

fn convert(exe: &Path, input: &Path, output: &Path) -> Converted {
    let _ = std::fs::remove_file(output);
    let Ok(mut child) = Command::new(exe)
        .arg("convert")
        .arg(input)
        .args(["--to", "csv", "--output"])
        .arg(output)
        .arg("--json")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return Converted::Failed;
    };
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < CONVERSION_LIMIT => {
                std::thread::sleep(Duration::from_millis(1));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Converted::TimedOut;
            }
        }
    };
    match status.code() {
        Some(0) => std::fs::read(output).map_or(Converted::Failed, Converted::Output),
        Some(1) if names_error_kind(&mut child) => Converted::Refused,
        _ => Converted::Failed,
    }
}

fn names_error_kind(child: &mut std::process::Child) -> bool {
    let mut text = String::new();
    child
        .stdout
        .as_mut()
        .is_some_and(|stdout| std::io::Read::read_to_string(stdout, &mut text).is_ok())
        && error_kind(&text)
}

fn error_kind(text: &str) -> bool {
    fn find(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::Object(map) => {
                map.get("errorKind")
                    .is_some_and(serde_json::Value::is_string)
                    || map.values().any(find)
            }
            serde_json::Value::Array(items) => items.iter().any(find),
            _ => false,
        }
    }
    serde_json::from_str(text).is_ok_and(|value| find(&value))
}

enum Verdict {
    Refused,
    Failed,
    Identical,
    Allowed,
    TimedOut,
    Changed(String),
}

impl Verdict {
    fn code(&self) -> u8 {
        match self {
            Self::Refused => b'r',
            Self::Failed => b'f',
            Self::Identical => b'i',
            Self::Allowed => b'a',
            Self::TimedOut => b't',
            Self::Changed(_) => b'c',
        }
    }
}

fn preview(row: Option<&[u8]>) -> String {
    let text = String::from_utf8_lossy(row.unwrap_or(b"<no row>"));
    text.trim_end_matches('\r')
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(ROW_PREVIEW)
        .collect()
}

fn first_difference(expected: &[u8], got: &[u8]) -> String {
    let mut want = expected.split(|byte| *byte == b'\n');
    let mut have = got.split(|byte| *byte == b'\n');
    let mut line = 1;
    loop {
        let (a, b) = (want.next(), have.next());
        if a != b {
            return format!(
                "first differing row {line}: expected '{}' got '{}'",
                preview(a),
                preview(b)
            );
        }
        line += 1;
    }
}

struct Job {
    fixture: usize,
    offset: usize,
    bit: u8,
}

fn judge(
    fixture: &Fixture,
    baseline: &[u8],
    job: &Job,
    accepted: &Accepted,
    exe: &Path,
    scratch: &Path,
) -> Verdict {
    let mut bytes = fixture.bytes.clone();
    bytes[job.offset] ^= 1 << job.bit;
    let input = scratch.join(format!("mutated.{}", fixture.extension));
    if std::fs::write(&input, &bytes).is_err() {
        return Verdict::Failed;
    }
    match convert(exe, &input, &scratch.join("mutated.csv")) {
        Converted::Refused => Verdict::Refused,
        Converted::Failed => Verdict::Failed,
        Converted::TimedOut => Verdict::TimedOut,
        Converted::Output(got) if got == baseline => Verdict::Identical,
        Converted::Output(_) if accepted.allows(&fixture.relative, job.offset) => Verdict::Allowed,
        Converted::Output(got) => Verdict::Changed(first_difference(baseline, &got)),
    }
}

fn default_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64)
}

fn scratch_dir() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("iqleb-damage-{}-run", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("could not create '{}': {error}", dir.display()))?;
    Ok(dir)
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let options = parse(args)?;
    if let Some(format) = &options.format {
        if !FORMATS.contains(&format.as_str()) {
            return Err(format!(
                "unknown format '{format}'; formats: {}\n{USAGE}",
                FORMATS.join(", ")
            ));
        }
    }
    let root = crate::repo_root()?;
    let fixtures_dir = options
        .fixtures
        .clone()
        .unwrap_or_else(|| root.join("core/tests/fixtures"));
    let fixtures = load(&fixtures_dir, options.format.as_deref())?;
    if options.emit_accepted {
        return emit_accepted(&fixtures);
    }
    let accepted = match &options.accepted {
        Some(path) => Accepted::parse(
            &std::fs::read_to_string(path)
                .map_err(|error| format!("could not read '{}': {error}", path.display()))?,
        )?,
        None => Accepted::derived(&fixtures),
    };
    let exe = match options.exe.clone() {
        Some(exe) => exe,
        None => crate::hostile_replay::built_cli(&root)?,
    };
    let seed = options.seed.unwrap_or_else(default_seed);
    let scratch = scratch_dir()?;
    let result = replay(
        &fixtures,
        &accepted,
        &exe,
        options.budget,
        seed,
        &scratch,
        &mut std::io::stdout(),
    );
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

fn emit_accepted(fixtures: &[Fixture]) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    for fixture in fixtures {
        let mut found = ranges::value_ranges(fixture.format, &fixture.bytes);
        found.sort_by_key(|range| (range.first, range.last));
        let mut merged: Vec<ranges::ValueRange> = Vec::new();
        for range in found {
            match merged.last_mut() {
                Some(last) if last.reason == range.reason && range.first <= last.last + 1 => {
                    last.last = last.last.max(range.last);
                }
                _ => merged.push(range),
            }
        }
        for range in merged {
            writeln!(
                out,
                "{} {}-{} {}",
                fixture.relative, range.first, range.last, range.reason
            )
            .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Tally {
    files: usize,
    mutations: usize,
    refused: usize,
    identical: usize,
    allowed: usize,
    timed_out: usize,
    failed: usize,
    changed: usize,
}

fn replay(
    fixtures: &[Fixture],
    accepted: &Accepted,
    exe: &Path,
    budget: usize,
    seed: u64,
    scratch: &Path,
    out: &mut dyn Write,
) -> Result<(), String> {
    let io = |error: std::io::Error| error.to_string();
    let mut baselines: HashMap<usize, Vec<u8>> = HashMap::new();
    let mut jobs = Vec::new();
    let mut plan_digest = Sha256::new();
    plan_digest.update(format!("seed {seed} budget {budget}\n"));
    let mut skipped = 0;
    for (index, fixture) in fixtures.iter().enumerate() {
        let input = scratch.join(format!("baseline.{}", fixture.extension));
        std::fs::write(&input, &fixture.bytes).map_err(io)?;
        let Converted::Output(baseline) = convert(exe, &input, &scratch.join("baseline.csv"))
        else {
            skipped += 1;
            continue;
        };
        baselines.insert(index, baseline);
        let offsets = structure_offsets(fixture.format, &fixture.bytes);
        let mut prng = Prng::new(seed ^ path_hash(&fixture.relative));
        for (offset, bit) in choose(&offsets, budget, &mut prng) {
            plan_digest.update(format!("{} {offset} {bit}\n", fixture.relative));
            jobs.push(Job {
                fixture: index,
                offset,
                bit,
            });
        }
    }
    writeln!(
        out,
        "damage-replay: seed {seed} budget {budget} fixtures {} skipped {skipped} mutations {}",
        baselines.len(),
        jobs.len()
    )
    .map_err(io)?;
    let verdicts = run_jobs(fixtures, &baselines, &jobs, accepted, exe, scratch)?;
    let mut verdict_digest = Sha256::new();
    let mut tallies: Vec<(&str, Tally)> = Vec::new();
    let mut changes = 0;
    let mut failures = 0;
    for (job, verdict) in jobs.iter().zip(&verdicts) {
        let fixture = &fixtures[job.fixture];
        verdict_digest.update([verdict.code()]);
        let slot = tallies
            .iter()
            .position(|(format, _)| *format == fixture.format)
            .unwrap_or_else(|| {
                tallies.push((fixture.format, Tally::default()));
                tallies.len() - 1
            });
        let tally = &mut tallies[slot].1;
        tally.mutations += 1;
        match verdict {
            Verdict::Refused => tally.refused += 1,
            Verdict::Identical => tally.identical += 1,
            Verdict::Allowed => tally.allowed += 1,
            Verdict::TimedOut => tally.timed_out += 1,
            Verdict::Failed => {
                tally.failed += 1;
                failures += 1;
                writeln!(
                    out,
                    "FAILED {} offset {} bit {}",
                    fixture.relative, job.offset, job.bit
                )
                .map_err(io)?;
            }
            Verdict::Changed(row) => {
                tally.changed += 1;
                changes += 1;
                writeln!(
                    out,
                    "VALUE CHANGE {} offset {} bit {}\n    {row}",
                    fixture.relative, job.offset, job.bit
                )
                .map_err(io)?;
            }
        }
    }
    tallies.sort_by_key(|(format, _)| *format);
    for (format, tally) in &mut tallies {
        tally.files = fixtures
            .iter()
            .enumerate()
            .filter(|(index, fixture)| fixture.format == *format && baselines.contains_key(index))
            .count();
        writeln!(
            out,
            "damage-replay {format}: files {} mutations {} refused {} identical {} allowed {} \
             timeouts {} failed {} value changes {}",
            tally.files,
            tally.mutations,
            tally.refused,
            tally.identical,
            tally.allowed,
            tally.timed_out,
            tally.failed,
            tally.changed
        )
        .map_err(io)?;
    }
    writeln!(
        out,
        "damage-replay: digest plan {} verdicts {}",
        hex(&plan_digest.finalize()),
        hex(&verdict_digest.finalize())
    )
    .map_err(io)?;
    writeln!(
        out,
        "damage-replay: {changes} value change(s) at seed {seed}"
    )
    .map_err(io)?;
    if failures > 0 {
        writeln!(out, "damage-replay: {failures} failed at seed {seed}").map_err(io)?;
    }
    match (changes, failures) {
        (0, 0) => Ok(()),
        (0, _) => Err(format!("{failures} mutation(s) failed the CLI")),
        (_, 0) => Err(format!(
            "{changes} mutation(s) converted with different values"
        )),
        _ => Err(format!(
            "{changes} mutation(s) converted with different values and {failures} failed the CLI"
        )),
    }
}

fn run_jobs(
    fixtures: &[Fixture],
    baselines: &HashMap<usize, Vec<u8>>,
    jobs: &[Job],
    accepted: &Accepted,
    exe: &Path,
    scratch: &Path,
) -> Result<Vec<Verdict>, String> {
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Verdict>>> = jobs.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| -> Result<(), String> {
        for worker in 0..workers {
            let dir = scratch.join(format!("worker-{worker}"));
            std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            let (next, slots) = (&next, &slots);
            scope.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(job) = jobs.get(index) else { break };
                let verdict = judge(
                    &fixtures[job.fixture],
                    &baselines[&job.fixture],
                    job,
                    accepted,
                    exe,
                    &dir,
                );
                *slots[index].lock().expect("verdict slot") = Some(verdict);
            });
        }
        Ok(())
    })?;
    Ok(slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .expect("verdict slot")
                .unwrap_or(Verdict::Failed)
        })
        .collect())
}
