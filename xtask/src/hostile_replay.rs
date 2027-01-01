mod archives;
mod cases;
mod columnar;
mod documents;
mod fixtures;
mod sheets;
pub(crate) mod spawn;
#[cfg(test)]
mod tests;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use cases::{Case, Expect, CASES};
use spawn::Observed;

const ADDRESS_SPACE_MB: u64 = 3072;
const KILL_GRACE: Duration = Duration::from_secs(30);
const USAGE: &str =
    "usage: cargo xtask hostile-replay [--reader <name>] [--exe <path>] [--verbose]";

pub(crate) fn outcome(observed: &Observed) -> String {
    if let Some(signal) = observed.signal {
        return format!("signal-{signal}");
    }
    match refusal(&observed.stdout) {
        Some((kind, Some(tag), _)) => format!("{kind}/{tag}"),
        Some((kind, None, _)) => kind,
        None if observed.exited_ok => "converts".into(),
        None => "failed-without-kind".into(),
    }
}

type Refusal = (String, Option<String>, Option<String>);

fn refusal(stdout: &str) -> Option<Refusal> {
    fn text(value: Option<&serde_json::Value>) -> Option<String> {
        value.and_then(|text| text.as_str().map(str::to_owned))
    }
    fn find(value: &serde_json::Value) -> Option<Refusal> {
        match value {
            serde_json::Value::Object(map) => text(map.get("errorKind"))
                .map(|kind| {
                    let tag = text(
                        map.get("errorFields")
                            .and_then(|fields| fields.get("detailTag")),
                    );
                    let fields = map.get("errorFields").map(ToString::to_string);
                    (
                        kind,
                        tag,
                        text(map.get("error"))
                            .zip(fields)
                            .map(|(message, fields)| format!("{message} {fields}")),
                    )
                })
                .or_else(|| map.values().find_map(find)),
            serde_json::Value::Array(items) => items.iter().find_map(find),
            _ => None,
        }
    }
    serde_json::from_str(stdout)
        .ok()
        .and_then(|value| find(&value))
}

fn failures(case: &Case, observed: &Observed) -> Vec<String> {
    let mut problems = Vec::new();
    let got = outcome(observed);
    let want = match case.expect {
        Expect::Converts => "converts",
        Expect::Refuses(kind) => kind,
    };
    if got != want {
        problems.push(format!("outcome {got}, expected {want}"));
    }
    if !case.says.is_empty() && !said(observed).contains(case.says) {
        problems.push(format!("message lacks '{}'", case.says));
    }
    if observed.peak_rss_mb > case.max_rss_mb {
        problems.push(format!(
            "peak RSS {} MiB over {} MiB",
            observed.peak_rss_mb, case.max_rss_mb
        ));
    }
    if observed.secs * 1000.0 > case.max_ms as f64 {
        problems.push(format!(
            "{:.0} ms over {} ms",
            observed.secs * 1000.0,
            case.max_ms
        ));
    }
    if observed.truncated {
        problems.push(format!("output cut at {} bytes", spawn::OUTPUT_CAP_BYTES));
    }
    problems
}

fn said(observed: &Observed) -> String {
    refusal(&observed.stdout)
        .and_then(|(_, _, message)| message)
        .unwrap_or_else(|| observed.stdout.clone())
}

fn kill_after(case: &Case, grace: Duration) -> Duration {
    Duration::from_millis(case.max_ms) + grace
}

fn select(reader: Option<&str>) -> Vec<&'static Case> {
    CASES
        .iter()
        .filter(|case| reader.is_none_or(|name| name == case.reader))
        .collect()
}

pub(crate) fn built_cli(root: &Path) -> Result<PathBuf, String> {
    let status = Command::new("cargo")
        .current_dir(root)
        .args(["build", "--release", "--locked", "-p", "iqleb-cli"])
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("could not run cargo: {error}"))?;
    if !status.success() {
        return Err("cargo build --release -p iqleb-cli failed".into());
    }
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    Ok(target
        .join("release")
        .join(format!("iqleb{}", std::env::consts::EXE_SUFFIX)))
}

fn scratch_dir(base: &Path) -> Result<PathBuf, String> {
    if !base.is_dir() {
        return Err(format!(
            "the temporary folder '{}' is not an existing folder; set TMPDIR to one",
            base.display()
        ));
    }
    let dir = base.join(format!("iqleb-hostile-{}", std::process::id()));
    std::fs::create_dir(&dir)
        .map_err(|error| format!("could not create '{}': {error}", dir.display()))?;
    Ok(dir)
}

struct Options {
    reader: Option<String>,
    exe: Option<PathBuf>,
    verbose: bool,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        reader: None,
        exe: None,
        verbose: false,
    };
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--reader" => options.reader = Some(value("--reader")?),
            "--exe" => options.exe = Some(PathBuf::from(value("--exe")?)),
            "--verbose" => options.verbose = true,
            other => return Err(format!("unknown flag '{other}'\n{USAGE}")),
        }
    }
    Ok(options)
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let Options {
        reader,
        exe,
        verbose,
    } = parse(args)?;
    let selected = select(reader.as_deref());
    if selected.is_empty() {
        return Err(format!("no case for reader {reader:?}\n{USAGE}"));
    }
    if !cfg!(any(unix, windows)) {
        println!("SKIP hostile-replay: {}", spawn::SKIP_REASON);
        return Ok(());
    }
    let exe = match exe {
        Some(exe) => exe,
        None => built_cli(&crate::repo_root()?)?,
    };
    let dir = scratch_dir(&std::env::temp_dir())?;
    let result = replay(
        &selected,
        &exe,
        &dir,
        verbose,
        KILL_GRACE,
        &mut std::io::stdout(),
    );
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn replay(
    selected: &[&Case],
    exe: &Path,
    dir: &Path,
    verbose: bool,
    grace: Duration,
    out: &mut dyn Write,
) -> Result<(), String> {
    let io = |error: std::io::Error| error.to_string();
    writeln!(
        out,
        "{:<8} {:<44} {:<28} {:>9} {:>8}  verdict",
        "reader", "case", "outcome", "rss MiB", "ms"
    )
    .map_err(io)?;
    let started = std::time::Instant::now();
    let mut failed = 0;
    for case in selected {
        let input = dir.join(case.file);
        std::fs::write(&input, (case.build)()).map_err(io)?;
        let output = dir.join(format!("out.{}", case.to));
        let mut args = vec![
            "convert".to_string(),
            input.display().to_string(),
            "--to".into(),
            case.to.into(),
        ];
        if !case.page.is_empty() {
            args.extend(["--page".to_string(), case.page.into()]);
        }
        args.extend([
            "--output".to_string(),
            output.display().to_string(),
            "--overwrite".into(),
            "--json".into(),
        ]);
        let observed = spawn::run(
            exe,
            &args,
            case.budget_mb,
            ADDRESS_SPACE_MB,
            kill_after(case, grace),
        )?;
        let problems = failures(case, &observed);
        failed += usize::from(!problems.is_empty());
        writeln!(
            out,
            "{:<8} {:<44} {:<28} {:>4}/{:<4} {:>5.0}/{:<5}  {}",
            case.reader,
            case.name,
            outcome(&observed),
            observed.peak_rss_mb,
            case.max_rss_mb,
            observed.secs * 1000.0,
            case.max_ms,
            if problems.is_empty() {
                "PASS".to_string()
            } else {
                format!("FAIL {}", problems.join("; "))
            }
        )
        .map_err(io)?;
        if let (true, Some((_, _, Some(message)))) = (verbose, refusal(&observed.stdout)) {
            writeln!(out, "    {message}").map_err(io)?;
        }
        let _ = std::fs::remove_file(&input);
        let _ = std::fs::remove_file(&output);
    }
    writeln!(
        out,
        "hostile-replay: {} passed, {failed} failed in {:.0} s",
        selected.len() - failed,
        started.elapsed().as_secs_f64()
    )
    .map_err(io)?;
    if failed == 0 {
        Ok(())
    } else {
        Err(format!(
            "{failed} hostile case(s) changed outcome or limits"
        ))
    }
}
