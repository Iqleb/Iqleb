use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use iqleb_addons::{Enabled, Program as Wanted};
use iqleb_formats::{hex, Sha256};

use crate::job::{Running, Stop, DRAIN, TICK};
use crate::pipes::Tail;
use crate::sandbox::{Exit, Launch, NotStarted, Sandbox};
use crate::{Failure, Limits, Staging};

const VERSION_TIME: Duration = Duration::from_secs(10);
const VERSION_BYTES: u64 = 1 << 20;
const SHOWN_VERSION: usize = 100;
const KEPT_OUTPUT: usize = 8192;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub version: String,
    pub fingerprint: String,
}

fn missing(reason: impl ToString) -> Stop {
    Stop::Core("program-missing", reason.to_string())
}

impl Program {
    pub fn confirm(
        addon: &Enabled,
        memory: u64,
        staging_parent: &Path,
        sandbox: &dyn Sandbox,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Self>, Failure> {
        let Some(wanted) = &addon.manifest.program else {
            return Ok(None);
        };
        let Some(path) = &addon.program else {
            return Err(missing(format!("you did not name the program '{}'", wanted.name)).into());
        };
        let found = ask_version(
            addon,
            path,
            &wanted.version_args,
            memory,
            staging_parent,
            sandbox,
            cancelled,
        )?;
        let version = read_version(&found);
        if !version.is_some_and(|version| is_accepted(wanted, version)) {
            return Err(missing(format!(
                "'{}' says '{}', and the add-on needs {} {}",
                path.display(),
                found,
                wanted.name,
                accepted(wanted)
            ))
            .into());
        }
        let fingerprint = fingerprint(path).map_err(missing)?;
        Ok(Some(Program {
            version: found,
            fingerprint,
        }))
    }
}

fn is_accepted(wanted: &Wanted, version: [u32; 3]) -> bool {
    version >= wanted.min_version && wanted.below_version.is_none_or(|below| version < below)
}

fn accepted(wanted: &Wanted) -> String {
    let shown = |[first, second, third]: [u32; 3]| format!("{first}.{second}.{third}");
    match wanted.below_version {
        Some(below) => format!(
            "from {} to below {}",
            shown(wanted.min_version),
            shown(below)
        ),
        None => format!("{} or later", shown(wanted.min_version)),
    }
}

fn ask_version(
    addon: &Enabled,
    path: &Path,
    arguments: &[String],
    memory: u64,
    staging_parent: &Path,
    sandbox: &dyn Sandbox,
    cancelled: &dyn Fn() -> bool,
) -> Result<String, Stop> {
    std::fs::metadata(path)
        .map_err(|error| missing(format!("'{}' cannot be opened: {error}", path.display())))?;
    let staging = Staging::create(staging_parent, "version")
        .map_err(|error| Stop::Core("write-failed", error.to_string()))?;
    let mut program = RunningProgram::start(
        sandbox,
        &Launch {
            executable: path,
            arguments,
            files: &addon.listed_files(),
            staging: staging.path(),
            input: path,
            input_by_path: false,
            limits: &Limits::new(VERSION_TIME, memory, VERSION_BYTES),
        },
    )?;
    let deadline = Instant::now() + VERSION_TIME;
    let exit = loop {
        let exit = program.poll()?;
        if staging.used(0).is_err() {
            return Err(missing("it wrote a file when it was asked for its version"));
        }
        if let Some(exit) = exit {
            break exit;
        }
        if cancelled() {
            return Err(Stop::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(missing("it did not say its version in 10 seconds"));
        }
        thread::sleep(TICK);
    };
    let line = program
        .first_words()
        .iter()
        .flat_map(|text| text.lines())
        .map(iqleb_addons::clean)
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default();
    let line: String = line.trim().chars().take(SHOWN_VERSION).collect();
    if exit.status != Some(0) {
        return Err(missing(format!(
            "'{}' failed when it was asked for its version: {line}",
            path.display()
        )));
    }
    Ok(line)
}

fn read_version(line: &str) -> Option<[u32; 3]> {
    line.split(|letter: char| !letter.is_ascii_digit() && letter != '.')
        .find_map(|word| {
            let mut numbers = word.split('.').map(str::parse);
            let first = numbers.next()?.ok()?;
            let second = numbers.next()?.ok()?;
            let third = numbers.next().and_then(Result::ok).unwrap_or(0);
            Some([first, second, third])
        })
}

fn fingerprint(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut sum = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(hex(&sum.finish())),
            count => sum.update(&buffer[..count]),
        }
    }
}

pub(crate) struct RunningProgram {
    process: Running,
    output: Tail,
    errors: Tail,
    drained: Receiver<()>,
    seen: u64,
}

impl RunningProgram {
    pub(crate) fn start(sandbox: &dyn Sandbox, launch: &Launch) -> Result<Self, Stop> {
        let started = sandbox.start(launch).map_err(|error| match error {
            NotStarted::Sandbox(reason) => Stop::Core("sandbox-unavailable", reason),
            NotStarted::Program(reason) => missing(format!(
                "'{}' did not start: {reason}",
                launch.executable.display()
            )),
        })?;
        let (reading, drained) = channel();
        Ok(RunningProgram {
            process: Running(started.process),
            output: keep(started.output, reading.clone()),
            errors: keep(started.errors, reading),
            drained,
            seen: 0,
        })
    }

    pub(crate) fn poll(&mut self) -> Result<Option<Exit>, Stop> {
        self.process.poll()
    }

    pub(crate) fn said_more(&mut self) -> bool {
        let seen = self.output.total() + self.errors.total();
        std::mem::replace(&mut self.seen, seen) < seen
    }

    fn first_words(&self) -> [String; 2] {
        let _ = self.drained.recv_timeout(DRAIN);
        [self.output.first(), self.errors.first()]
    }

    pub(crate) fn last_words(&self) -> (String, String) {
        let _ = self.drained.recv_timeout(DRAIN);
        (self.output.last(KEPT_OUTPUT), self.errors.last(KEPT_OUTPUT))
    }
}

fn keep(stream: Box<dyn Read + Send>, reading: Sender<()>) -> Tail {
    let tail = Tail::default();
    let kept = tail.clone();
    thread::spawn(move || {
        kept.read(stream);
        drop(reading);
    });
    tail
}
