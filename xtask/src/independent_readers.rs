use std::ffi::{OsStr, OsString};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

#[cfg(test)]
mod tests;

struct Tool {
    name: &'static str,
    program: &'static str,
    version: &'static [&'static str],
    target: &'static str,
}

impl Tool {
    fn is_module(&self) -> bool {
        self.name != self.program
    }
}

const TOOLS: [Tool; 5] = [
    Tool {
        name: "soffice",
        program: "soffice",
        version: &["--version"],
        target: "independent_readers",
    },
    Tool {
        name: "pandoc",
        program: "pandoc",
        version: &["--version"],
        target: "independent_readers",
    },
    Tool {
        name: "epubcheck",
        program: "epubcheck",
        version: &["--help"],
        target: "independent_readers",
    },
    Tool {
        name: "pillow",
        program: "python3",
        version: &["-c", "import PIL; print('Pillow', PIL.__version__)"],
        target: "independent_readers",
    },
    Tool {
        name: "pdftoppm",
        program: "pdftoppm",
        version: &["-v"],
        target: "integration_media",
    },
];
const VERSION_LIMIT: Duration = Duration::from_secs(60);
const UNKNOWN_VERSION: &str = "(version unavailable)";

const USAGE: &str = "\
usage: cargo xtask independent-readers

Looks for soffice (LibreOffice), pandoc, epubcheck and pdftoppm (poppler-utils)
on PATH, and for Pillow in python3, and prints one line per tool:
`FOUND <tool> <version>` or `SKIP <tool>: not installed`. Then runs the ignored
tests of the tools it found: those in core/tests/independent_readers, and the
PDF render test in the integration_media binary for pdftoppm. Exits 0 with a final SKIPPED line when
nothing is installed, with a final PASSED line when the checks ran and
passed, and non-zero when a check fails or no test ran.";

pub(crate) struct Detection {
    pub(crate) tool: &'static str,
    pub(crate) version: Option<String>,
}

pub(crate) struct CargoRun {
    pub(crate) success: bool,
    pub(crate) passed: usize,
}

fn find_on_path(tool: &str, path: &OsStr) -> Option<PathBuf> {
    std::env::split_paths(path).find_map(|directory| {
        [tool.to_owned(), format!("{tool}.exe")]
            .into_iter()
            .map(|name| directory.join(name))
            .find(|candidate| candidate.is_file())
    })
}

fn version_of(tool: &Tool, program: &Path, limit: Duration) -> Option<String> {
    let mut command = Command::new(program);
    command
        .args(tool.version)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().ok()?;
    let (mut stdout, mut stderr) = (child.stdout.take()?, child.stderr.take()?);
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = stdout.read_to_end(&mut output);
        let _ = stderr.read_to_end(&mut output);
        let _ = sender.send(output);
    });
    let output = receiver.recv_timeout(limit).unwrap_or_default();
    stop(&mut child);
    let output = String::from_utf8_lossy(&output);
    let mut lines = output.lines().map(str::trim);
    if tool.is_module() {
        return lines
            .find(|line| line.to_lowercase().starts_with(tool.name))
            .map(str::to_owned);
    }
    let version = lines.find(|line| line.contains(|c: char| c.is_ascii_digit()));
    Some(version.unwrap_or(UNKNOWN_VERSION).to_owned())
}

fn stop(child: &mut Child) {
    let id = child.id();
    let (program, args) = if cfg!(windows) {
        (
            "taskkill",
            ["/T", "/F", "/PID", &id.to_string()].map(String::from),
        )
    } else {
        (
            "kill",
            ["-s", "KILL", "--", &format!("-{id}")].map(String::from),
        )
    };
    let _ = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

pub(crate) fn detect(path: &OsStr) -> Vec<Detection> {
    TOOLS
        .iter()
        .map(|tool| Detection {
            tool: tool.name,
            version: find_on_path(tool.program, path)
                .and_then(|program| version_of(tool, &program, VERSION_LIMIT)),
        })
        .collect()
}

pub(crate) fn missing_reason(path: &OsStr) -> Option<String> {
    let detections = detect(path);
    detections
        .iter()
        .all(|detection| detection.version.is_none())
        .then(|| {
            format!(
                "not installed ({} not on PATH; see docs/engineering/independent-readers.md)",
                TOOLS.map(|tool| tool.name).join(", ")
            )
        })
}

fn describe(detection: &Detection) -> String {
    match &detection.version {
        Some(version) => format!("FOUND {} {version}", detection.tool),
        None => format!("SKIP {}: not installed", detection.tool),
    }
}

fn target_of(name: &str) -> &'static str {
    TOOLS
        .iter()
        .find(|tool| tool.name == name)
        .map_or("", |tool| tool.target)
}

pub(crate) fn cargo_args(target: &str, found: &[&str]) -> Vec<String> {
    let mut args: Vec<String> = [
        "test",
        "-p",
        "iqleb-core",
        "--test",
        target,
        "--locked",
        "--",
        "--ignored",
    ]
    .map(String::from)
    .to_vec();
    args.extend(found.iter().map(|tool| format!("{tool}_")));
    args
}

pub(crate) fn passed_count(output: &str) -> usize {
    output
        .lines()
        .filter_map(|line| line.strip_prefix("test result: ok. "))
        .filter_map(|rest| rest.split_whitespace().next()?.parse::<usize>().ok())
        .sum()
}

pub(crate) fn execute(
    path: &OsStr,
    out: &mut impl Write,
    cargo: &mut dyn FnMut(&[String]) -> std::io::Result<CargoRun>,
) -> Result<(), String> {
    let detections = detect(path);
    for detection in &detections {
        writeln!(out, "{}", describe(detection)).map_err(|error| error.to_string())?;
    }
    let found: Vec<&str> = detections
        .iter()
        .filter(|detection| detection.version.is_some())
        .map(|detection| detection.tool)
        .collect();
    let skipped: Vec<&str> = detections
        .iter()
        .filter(|detection| detection.version.is_none())
        .map(|detection| detection.tool)
        .collect();
    if found.is_empty() {
        writeln!(
            out,
            "SKIPPED independent readers: no tool is installed, so no check ran"
        )
        .map_err(|error| error.to_string())?;
        return Ok(());
    }
    let mut targets: Vec<&str> = found.iter().map(|tool| target_of(tool)).collect();
    targets.dedup();
    let mut passed = 0;
    for target in targets {
        let tools: Vec<&str> = found
            .iter()
            .copied()
            .filter(|tool| target_of(tool) == target)
            .collect();
        let run = cargo(&cargo_args(target, &tools))
            .map_err(|error| format!("could not run cargo for the independent readers: {error}"))?;
        if !run.success {
            return Err("an independent-reader check failed".to_owned());
        }
        if run.passed == 0 {
            return Err(format!(
                "no independent-reader test ran for {}: refusing to report a pass",
                tools.join(", ")
            ));
        }
        passed += run.passed;
    }
    let left_out = if skipped.is_empty() {
        String::new()
    } else {
        format!(" ({} SKIPPED)", skipped.join(", "))
    };
    writeln!(
        out,
        "PASSED independent readers: {} test(s) with {}{left_out}",
        passed,
        found.join(", ")
    )
    .map_err(|error| error.to_string())
}

fn run_cargo(args: &[String]) -> std::io::Result<CargoRun> {
    let mut child =
        Command::new(std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")))
            .args(args)
            .current_dir(crate::repo_root().map_err(std::io::Error::other)?)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
    let mut captured = String::new();
    for line in BufReader::new(child.stdout.take().expect("piped stdout")).lines() {
        let line = line?;
        println!("{line}");
        captured.push_str(&line);
        captured.push('\n');
    }
    Ok(CargoRun {
        success: child.wait()?.success(),
        passed: passed_count(&captured),
    })
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if let Some(flag) = args.first() {
        return Err(format!("unknown argument '{flag}'\n{USAGE}"));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    execute(&path, &mut std::io::stdout().lock(), &mut run_cargo)
}
