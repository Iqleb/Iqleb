use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::hostile_replay::{outcome, spawn, spawn::Observed};

mod cells;

const USAGE: &str = "usage: cargo xtask producer-replay [--producer <name>] [--require-all] \
[--exe <path>] [--python <path>] [--expected <file>]";
const ADDRESS_SPACE_MB: u64 = 8192;
const KILL_GRACE: Duration = Duration::from_secs(30);
const GENERATED_FILE_COUNT: &str = "1000";
const PRODUCERS_ENV: &str = "IQLEB_PRODUCERS";

struct Options {
    producer: Option<String>,
    require_all: bool,
    exe: Option<PathBuf>,
    python: String,
    expected: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        producer: None,
        require_all: false,
        exe: None,
        python: "python3".into(),
        expected: None,
    };
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--producer" => options.producer = Some(value("--producer")?),
            "--require-all" => options.require_all = true,
            "--exe" => options.exe = Some(PathBuf::from(value("--exe")?)),
            "--python" => options.python = value("--python")?,
            "--expected" => options.expected = Some(PathBuf::from(value("--expected")?)),
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    Ok(options)
}

#[derive(PartialEq)]
enum Expect {
    Converts,
    Refused(u64),
}

struct Pair {
    name: String,
    producer: String,
    format: String,
    size: String,
    to: Vec<String>,
    expect: Expect,
    budget_mb: u64,
    max_rss_mb: u64,
    max_ms: u64,
    values: bool,
}

struct Expected {
    seed: u64,
    pairs: Vec<Pair>,
    cell_rules: BTreeMap<String, Vec<cells::Rule>>,
}

fn text(entry: &serde_json::Value, key: &str, name: &str) -> Result<String, String> {
    entry[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("expected pair '{name}': '{key}' must be a string"))
}

fn number(entry: &serde_json::Value, key: &str, name: &str, default: u64) -> Result<u64, String> {
    match &entry[key] {
        serde_json::Value::Null => Ok(default),
        value => value
            .as_u64()
            .ok_or_else(|| format!("expected pair '{name}': '{key}' must be a whole number")),
    }
}

fn parse_expected(source: &str) -> Result<Expected, String> {
    let root: serde_json::Value =
        serde_json::from_str(source).map_err(|error| format!("expected file: {error}"))?;
    let seed = root["seed"]
        .as_u64()
        .ok_or("expected file: 'seed' must be a whole number")?;
    let entries = root["pairs"]
        .as_object()
        .ok_or("expected file: 'pairs' must be an object")?;
    let mut pairs = Vec::new();
    for (name, entry) in entries {
        let to: Vec<String> = entry["to"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
            .filter(|list: &Vec<String>| !list.is_empty())
            .ok_or_else(|| format!("expected pair '{name}': 'to' must list output formats"))?;
        let expect = match text(entry, "expect", name)?.as_str() {
            "converts" => Expect::Converts,
            "refused" => Expect::Refused(entry["issue"].as_u64().ok_or_else(|| {
                format!("expected pair '{name}': a refused pair needs the 'issue' number")
            })?),
            other => return Err(format!("expected pair '{name}': unknown expect '{other}'")),
        };
        pairs.push(Pair {
            name: name.clone(),
            producer: text(entry, "producer", name)?,
            format: text(entry, "format", name)?,
            size: text(entry, "size", name)?,
            to,
            expect,
            budget_mb: number(entry, "budget_mb", name, 4096)?,
            max_rss_mb: number(entry, "max_rss_mb", name, 128)?,
            max_ms: number(entry, "max_ms", name, 20_000)?,
            values: entry["values"].as_bool().unwrap_or(false),
        });
    }
    Ok(Expected {
        seed,
        pairs,
        cell_rules: cells::parse_rules(&root)?,
    })
}

fn generate(
    python: &str,
    root: &Path,
    seed: u64,
    dir: &Path,
    only: Option<&str>,
) -> Result<String, String> {
    let mut command = Command::new(python);
    command
        .current_dir(root.join("tools/mockdata"))
        .args(["-m", "mockdata", "corpus", "producers", "--seed"])
        .arg(seed.to_string())
        .args(["--count", GENERATED_FILE_COUNT, "--out"])
        .arg(dir)
        .stdin(Stdio::null());
    if let Some(producer) = only {
        command.env(PRODUCERS_ENV, producer);
    }
    let output = command
        .output()
        .map_err(|error| format!("could not run '{python}': {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "generating the producer files failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .last()
        .unwrap_or("")
        .to_string())
}

fn problems(pair: &Pair, observed: &Observed) -> Vec<String> {
    let mut found = Vec::new();
    let got = outcome(observed);
    match (&pair.expect, got.as_str()) {
        (Expect::Converts, "converts") | (Expect::Refused(_), "converts") => {}
        (Expect::Converts, other) => found.push(format!("refused: {other}")),
        (Expect::Refused(_), other)
            if other.starts_with("signal-") || other == "failed-without-kind" =>
        {
            found.push(format!("crashed: {other}"))
        }
        (Expect::Refused(_), _) => {}
    }
    if let (Expect::Refused(issue), "converts") = (&pair.expect, got.as_str()) {
        found.push(format!(
            "now converts: mark it converts and drop the reference to #{issue}"
        ));
    }
    if pair.expect == Expect::Converts {
        if observed.peak_rss_mb > pair.max_rss_mb {
            found.push(format!(
                "peak RSS {} MiB over {} MiB",
                observed.peak_rss_mb, pair.max_rss_mb
            ));
        }
        if observed.secs * 1000.0 > pair.max_ms as f64 {
            found.push(format!(
                "{:.0} ms over {} ms",
                observed.secs * 1000.0,
                pair.max_ms
            ));
        }
    }
    found
}

fn cell_problems(pair: &Pair, values: &Path, output: &Path, rules: &[cells::Rule]) -> Vec<String> {
    let read = |path: &Path| std::fs::read_to_string(path);
    let (expected, got) = match (read(values), read(output)) {
        (Ok(expected), Ok(got)) => (expected, got),
        (Err(error), _) => return vec![format!("no generated values: {error}")],
        (_, Err(error)) => return vec![format!("no output to compare: {error}")],
    };
    cells::differences(&expected, &got, rules)
        .into_iter()
        .map(|difference| format!("{} {} {difference}", pair.producer, pair.format))
        .collect()
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let options = parse(args)?;
    let root = crate::repo_root()?;
    let expected_path = options
        .expected
        .clone()
        .unwrap_or_else(|| root.join("scripts/corpus/producers.expected.json"));
    let expected = parse_expected(
        &std::fs::read_to_string(&expected_path)
            .map_err(|error| format!("could not read '{}': {error}", expected_path.display()))?,
    )?;
    if let Some(name) = &options.producer {
        if !expected.pairs.iter().any(|pair| &pair.producer == name) {
            return Err(format!("no pair for producer '{name}'\n{USAGE}"));
        }
    }
    if !cfg!(unix) {
        println!("SKIP producer-replay: {}", spawn::PRODUCER_SKIP_REASON);
        return Ok(());
    }
    let exe = match options.exe.clone() {
        Some(exe) => exe,
        None => crate::hostile_replay::built_cli(&root)?,
    };
    let scratch = std::env::temp_dir().join(format!("iqleb-producers-{}", std::process::id()));
    let files = scratch.join("files");
    let result = std::fs::create_dir_all(&scratch)
        .map_err(|error| format!("could not create '{}': {error}", scratch.display()))
        .and_then(|()| {
            let digest = generate(
                &options.python,
                &root,
                expected.seed,
                &files,
                options.producer.as_deref(),
            )?;
            replay(
                &expected,
                &options,
                &exe,
                &files,
                &digest,
                &mut std::io::stdout(),
            )
        });
    let _ = std::fs::remove_dir_all(&scratch);
    result
}

fn replay(
    expected: &Expected,
    options: &Options,
    exe: &Path,
    files: &Path,
    digest: &str,
    out: &mut dyn Write,
) -> Result<(), String> {
    let io = |error: std::io::Error| error.to_string();
    writeln!(out, "producer-replay: seed {} {digest}", expected.seed).map_err(io)?;
    writeln!(
        out,
        "{:<12} {:<8} {:<6} {:<8} {:<26} {:>8} {:>7}  verdict",
        "producer", "format", "size", "to", "result", "rss MiB", "ms"
    )
    .map_err(io)?;
    let started = std::time::Instant::now();
    let (mut passed, mut failed, mut skipped, mut known) = (0, 0, 0, 0);
    let selected = expected.pairs.iter().filter(|pair| {
        options
            .producer
            .as_ref()
            .is_none_or(|name| name == &pair.producer)
    });
    let mut listed = Vec::new();
    for pair in selected {
        listed.push(format!("{}.{}", pair.name, pair.format));
        let input = files.join(listed.last().expect("just pushed"));
        let values = pair.values.then(|| format!("{}.values.csv", pair.name));
        listed.extend(values.clone());
        if !input.is_file() {
            skipped += 1;
            writeln!(
                out,
                "{:<12} {:<8} {:<6} {:<8} {:<26} {:>8} {:>7}  SKIPPED (not installed)",
                pair.producer, pair.format, pair.size, "-", "-", "-", "-"
            )
            .map_err(io)?;
            continue;
        }
        for to in &pair.to {
            let output = files.join(format!("{}.out.{to}", pair.name));
            let arguments = [
                "convert".to_string(),
                input.display().to_string(),
                "--to".into(),
                to.clone(),
                "--output".into(),
                output.display().to_string(),
                "--overwrite".into(),
                "--json".into(),
            ];
            let observed = spawn::run(
                exe,
                &arguments,
                pair.budget_mb,
                ADDRESS_SPACE_MB,
                Duration::from_millis(pair.max_ms) + KILL_GRACE,
            )?;
            let mut found = problems(pair, &observed);
            if let Some(values) = values.as_ref().filter(|_| to == "csv") {
                if outcome(&observed) == "converts" {
                    let rules = expected.cell_rules.get(&pair.producer);
                    found.extend(cell_problems(
                        pair,
                        &files.join(values),
                        &output,
                        rules.map_or(&[][..], Vec::as_slice),
                    ));
                }
            }
            let verdict = match (&pair.expect, found.is_empty()) {
                (_, false) => {
                    failed += 1;
                    format!("FAIL {}", found.join("; "))
                }
                (Expect::Refused(issue), true) => {
                    known += 1;
                    format!("KNOWN REFUSAL #{issue}")
                }
                (Expect::Converts, true) => {
                    passed += 1;
                    "PASS".to_string()
                }
            };
            writeln!(
                out,
                "{:<12} {:<8} {:<6} {:<8} {:<26} {:>8} {:>7.0}  {verdict}",
                pair.producer,
                pair.format,
                pair.size,
                to,
                outcome(&observed),
                observed.peak_rss_mb,
                observed.secs * 1000.0,
            )
            .map_err(io)?;
            let _ = std::fs::remove_file(&output);
        }
        let _ = std::fs::remove_file(&input);
        if let Some(values) = values {
            let _ = std::fs::remove_file(files.join(values));
        }
    }
    let unlisted = unlisted_files(files, &listed)?;
    for name in &unlisted {
        failed += 1;
        writeln!(
            out,
            "{name}: generated but not listed in the expected file  FAIL"
        )
        .map_err(io)?;
    }
    writeln!(
        out,
        "producer-replay: {passed} passed, {failed} failed, {known} known refusals, \
         {skipped} skipped in {:.0} s",
        started.elapsed().as_secs_f64()
    )
    .map_err(io)?;
    if failed > 0 {
        Err(format!(
            "{failed} producer file(s) changed outcome or limits"
        ))
    } else if options.require_all && skipped > 0 {
        Err(format!(
            "{skipped} pair(s) skipped because the producer is not installed"
        ))
    } else {
        Ok(())
    }
}

fn unlisted_files(files: &Path, listed: &[String]) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(files).map_err(|error| error.to_string())? {
        let name = entry
            .map_err(|error| error.to_string())?
            .file_name()
            .to_string_lossy()
            .into_owned();
        if !name.contains(".out.") && !listed.contains(&name) {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}
