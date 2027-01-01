use std::cell::Cell;
use std::io::{Result as IoResult, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use iqleb_addon_runner::{
    Event, Exit, Finished, Launch, Limits, LiveFolder, NotStarted, Process, Sandbox, Started,
    SystemSandbox, Task,
};
use iqleb_addons::{open_folder, Enabled};
use serde::Serialize;
use tempfile::TempDir;

use super::convert::{limits, Attempt};
use super::{convert_with_addon, inspect_with_addon, AddonJob, Provider};
use crate::cancel::ConversionCancellation;
use crate::convert::OnExisting;
use crate::error::AddonCode;
use crate::format::{addon_input, AddonRoute};
use crate::IqlebError;

const LITTLE_MEMORY: u64 = 32 << 20;
const WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KitResult {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct KitCheck {
    pub check: &'static str,
    pub route: Option<String>,
    pub sample: Option<PathBuf>,
    pub result: KitResult,
    pub reason: Option<String>,
}

type Outcome = Result<(), String>;

struct Kit<'a> {
    addon: &'a Enabled,
    cancellation: &'a ConversionCancellation,
    work: tempfile::TempDir,
    _live: LiveFolder,
    tell: &'a mut dyn FnMut(KitCheck),
}

struct Case<'a> {
    route: &'static AddonRoute,
    sample: &'a Path,
}

pub fn check_addon(
    folder: &Path,
    program: Option<&Path>,
    samples: &Path,
    cancellation: &ConversionCancellation,
    tell: &mut dyn FnMut(KitCheck),
) {
    let mut alone = |check, outcome: Outcome| {
        let passed = outcome.is_ok();
        tell(KitCheck {
            check,
            route: None,
            sample: None,
            result: if passed {
                KitResult::Pass
            } else {
                KitResult::Fail
            },
            reason: outcome.err(),
        });
        passed
    };
    let addon = match open_folder(folder, program) {
        Ok(addon) => addon,
        Err(reason) => {
            alone("manifest", Err(reason));
            return;
        }
    };
    alone("manifest", Ok(()));
    let unavailable = SystemSandbox.unavailable();
    if !alone("sandbox", unavailable.map_or(Ok(()), Err)) {
        return;
    }
    let (work, samples) = match work_folder().and_then(|work| Ok((work, files(samples)?))) {
        Ok(found) => found,
        Err(error) => {
            alone("samples", Err(error.to_string()));
            return;
        }
    };
    Kit {
        addon: &addon,
        cancellation,
        _live: LiveFolder::new(work.path()),
        work,
        tell,
    }
    .run(&samples);
}

fn work_folder() -> IoResult<TempDir> {
    let mut folder = tempfile::Builder::new();
    folder.prefix("iqleb-addon-check-");
    #[cfg(unix)]
    folder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700));
    folder.tempdir()
}

fn files(samples: &Path) -> IoResult<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(samples)? {
        let path = entry?.path();
        if path.is_file() {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn fits(sample: &Path, route: &AddonRoute) -> bool {
    let extension = sample
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    addon_input(extension).map_or_else(
        || extension.eq_ignore_ascii_case(route.input),
        |format| format.token == route.input,
    )
}

impl Kit<'_> {
    fn tell(
        &mut self,
        check: &'static str,
        case: &Case,
        result: KitResult,
        reason: Option<String>,
    ) {
        if self.cancellation.is_cancelled() {
            return;
        }
        (self.tell)(KitCheck {
            check,
            route: Some(format!("{}:{}", case.route.input, case.route.output)),
            sample: Some(case.sample.to_path_buf()),
            result,
            reason,
        });
    }

    fn judge(&mut self, check: &'static str, case: &Case, outcome: Outcome) -> bool {
        let passed = outcome.is_ok();
        let result = if passed {
            KitResult::Pass
        } else {
            KitResult::Fail
        };
        self.tell(check, case, result, outcome.err());
        passed
    }

    fn run(mut self, samples: &[PathBuf]) {
        let addon = self.addon;
        let mut greeted = false;
        if addon.manifest.used_routes().next().is_none() {
            (self.tell)(KitCheck {
                check: "convert",
                route: None,
                sample: None,
                result: KitResult::Fail,
                reason: Some("it declares no conversion that Iqleb uses".to_string()),
            });
        }
        for (declared, route) in addon.manifest.used_routes() {
            let mut first = true;
            for sample in samples.iter().filter(|sample| fits(sample, route)) {
                let case = Case { route, sample };
                if !greeted {
                    let outcome = self.greet(&case);
                    if !self.judge("hello", &case, outcome) {
                        return;
                    }
                    greeted = true;
                }
                self.convert(&case);
                if declared.inspect {
                    let inspected = inspect_with_addon(addon, route, sample, self.cancellation);
                    self.judge("inspect", &case, inspected.map(drop).map_err(told));
                }
                if std::mem::take(&mut first) {
                    self.trouble(&case);
                }
                if self.cancellation.is_cancelled() {
                    return;
                }
            }
            if first {
                (self.tell)(KitCheck {
                    check: "convert",
                    route: Some(format!("{}:{}", route.input, route.output)),
                    sample: None,
                    result: KitResult::Fail,
                    reason: Some(format!("there is no sample file for {}", route.input)),
                });
            }
        }
    }

    fn greet(&self, case: &Case) -> Outcome {
        let ready = Cell::new(false);
        let failed = self
            .attempt(case, &|| ready.get(), &SystemSandbox, None, |_| {
                ready.set(true)
            })
            .err();
        match failed {
            Some(error) if !ready.get() => Err(told(error)),
            _ => Ok(()),
        }
    }

    fn publish(&self, case: &Case, output: &Path) -> Result<(), IqlebError> {
        let job = AddonJob {
            input: case.sample,
            output,
            quality: None,
            fail_on_loss: false,
            on_existing: OnExisting::Replace,
            cancellation: self.cancellation,
        };
        let mut provider = Provider::of(self.addon);
        convert_with_addon(self.addon, case.route, &job, &mut provider, |_| {}).map(drop)
    }

    fn output(&self, name: &str, case: &Case) -> PathBuf {
        let folder = self.work.path();
        folder.join(format!("{name}.{}", case.route.output))
    }

    fn convert(&mut self, case: &Case) {
        let first = self.output("first", case);
        let converted = self.publish(case, &first).map_err(told);
        if !self.judge("convert", case, converted) || !self.addon.manifest.deterministic {
            return;
        }
        let second = self.output("second", case);
        let outcome = self.publish(case, &second).map_err(told).and_then(|()| {
            match (std::fs::read(first), std::fs::read(second)) {
                (Ok(first), Ok(second)) if first == second => Ok(()),
                _ => Err("two conversions of the same file gave different bytes".to_string()),
            }
        });
        self.judge("deterministic", case, outcome);
    }

    fn trouble(&mut self, case: &Case) {
        let outcome = self.damaged(case);
        self.judge("damaged-input", case, outcome);
        for point in [Point::Start, Point::Hello, Point::Working] {
            let (result, reason) = match self.cancel(case, point) {
                Err(reason) => (KitResult::Fail, Some(reason)),
                Ok(true) => (KitResult::Pass, None),
                Ok(false) => {
                    let reason = "not tested: it sent no progress and no note before it ended";
                    (KitResult::Warn, Some(reason.to_string()))
                }
            };
            self.tell(point.name(), case, result, reason);
        }
        for (check, line, message) in [
            ("malformed-hello", 1, "{\"type\":".to_string()),
            ("oversized-hello", 1, format!("\"{}\"", "x".repeat(1 << 20))),
            ("malformed-job", 2, "{\"type\":".to_string()),
        ] {
            let outcome = self.spoil(case, line, message);
            self.judge(check, case, outcome);
        }
        let failed = self.little_memory(case).err();
        let result = failed.as_ref().map_or(KitResult::Pass, |_| KitResult::Warn);
        self.tell("little-memory", case, result, failed);
    }

    fn attempt(
        &self,
        case: &Case,
        cancelled: &dyn Fn() -> bool,
        sandbox: &dyn Sandbox,
        limits: Option<Limits>,
        on_event: impl FnMut(Event),
    ) -> Result<Finished, IqlebError> {
        Attempt {
            addon: self.addon,
            route: case.route,
            input: case.sample,
            cancelled: &|| cancelled() || self.cancellation.is_cancelled(),
            sandbox,
            limits: limits.unwrap_or_else(|| self.limits(case)),
        }
        .run(
            Task::Convert,
            self.work.path(),
            None,
            &mut Provider::of(self.addon),
            on_event,
        )
    }

    fn limits(&self, case: &Case) -> Limits {
        limits(case.route.family, self.work.path())
    }

    fn damaged(&self, case: &Case) -> Outcome {
        let path = self
            .work
            .path()
            .join(format!("damaged.{}", case.route.input));
        let sample = std::fs::read(case.sample).map_err(|error| error.to_string())?;
        for (kind, bytes) in [
            ("a file of noise", noise()),
            ("half of the sample", sample[..sample.len() / 2].to_vec()),
        ] {
            std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
            let damaged = Case {
                route: case.route,
                sample: &path,
            };
            match self.publish(&damaged, &self.output("damaged", case)) {
                Err(IqlebError::Addon {
                    code: AddonCode::Refused(_),
                    ..
                }) => {}
                Ok(()) if kind == "half of the sample" => {}
                Ok(()) => return Err(format!("it said that it converted {kind}")),
                Err(error) => return Err(format!("{kind}: {}", told(error))),
            }
        }
        Ok(())
    }

    fn cancel(&self, case: &Case, point: Point) -> Result<bool, String> {
        let token = ConversionCancellation::new();
        let watched = Watched::new(self.addon);
        let starting = CancelAtStart(&watched, &token);
        let sandbox: &dyn Sandbox = match point {
            Point::Start => &starting,
            _ => &watched,
        };
        let cancelled = || token.is_cancelled();
        let result = self.attempt(case, &cancelled, sandbox, None, |event| {
            let reached = match event {
                Event::Ready => point == Point::Hello,
                _ => point == Point::Working,
            };
            if reached {
                token.cancel();
            }
        });
        match result {
            Err(error) if !token.is_cancelled() => Err(told(error)),
            Err(_) if !watched.ended.get() => {
                Err("it did not end within 2 seconds, so it was stopped".to_string())
            }
            _ => Ok(token.is_cancelled()),
        }
    }

    fn spoil(&self, case: &Case, line: usize, message: String) -> Outcome {
        let watched = Watched {
            spoil: Some((line, message)),
            ..Watched::new(self.addon)
        };
        let limits = Limits {
            stall: WAIT,
            ..self.limits(case)
        };
        match self.attempt(case, &|| false, &watched, Some(limits), |_| {}) {
            Ok(_) => Err("it went on as if the line were valid".to_string()),
            Err(_) if watched.ended.get() => Ok(()),
            Err(error) => Err(format!("it did not just end: {}", told(error))),
        }
    }

    fn little_memory(&self, case: &Case) -> Outcome {
        let limits = Limits {
            memory: LITTLE_MEMORY,
            ..self.limits(case)
        };
        match self.attempt(case, &|| false, &SystemSandbox, Some(limits), |_| {}) {
            Ok(_)
            | Err(IqlebError::Addon {
                code: AddonCode::Refused("needs-memory"),
                ..
            }) => Ok(()),
            Err(error) => Err(format!(
                "with 32 MiB it should answer needs-memory: {}",
                told(error)
            )),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Point {
    Start,
    Hello,
    Working,
}

impl Point {
    fn name(self) -> &'static str {
        match self {
            Point::Start => "cancel-at-start",
            Point::Hello => "cancel-after-hello",
            Point::Working => "cancel-while-working",
        }
    }
}

fn told(error: IqlebError) -> String {
    match error {
        IqlebError::Addon { reason, .. } => reason,
        other => other.to_string(),
    }
}

fn noise() -> Vec<u8> {
    let mut state = 1u32;
    (0..4096)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

struct Watched<'a> {
    addon: &'a Enabled,
    ended: Rc<Cell<bool>>,
    spoil: Option<(usize, String)>,
}

impl<'a> Watched<'a> {
    fn new(addon: &'a Enabled) -> Self {
        Watched {
            addon,
            ended: Rc::default(),
            spoil: None,
        }
    }
}

impl Sandbox for Watched<'_> {
    fn start(&self, launch: &Launch) -> Result<Started, NotStarted> {
        let started = SystemSandbox.start(launch)?;
        if launch.executable != self.addon.executable {
            return Ok(started);
        }
        let input: Box<dyn Write + Send> = match self.spoil.clone() {
            None => started.input,
            Some((line, message)) => Box::new(Spoiled {
                input: started.input,
                line,
                message,
            }),
        };
        Ok(Started {
            process: Box::new(Seen {
                process: started.process,
                ended: self.ended.clone(),
            }),
            input,
            ..started
        })
    }
}

struct CancelAtStart<'a>(&'a Watched<'a>, &'a ConversionCancellation);

impl Sandbox for CancelAtStart<'_> {
    fn start(&self, launch: &Launch) -> Result<Started, NotStarted> {
        let started = self.0.start(launch)?;
        if launch.executable == self.0.addon.executable {
            self.1.cancel();
        }
        Ok(started)
    }
}

struct Seen {
    process: Box<dyn Process>,
    ended: Rc<Cell<bool>>,
}

impl Process for Seen {
    fn poll(&mut self) -> IoResult<Option<Exit>> {
        let exit = self.process.poll()?;
        self.ended.set(self.ended.get() || exit.is_some());
        Ok(exit)
    }

    fn kill(&mut self) {
        self.process.kill();
    }

    fn hold_memory(&mut self) -> IoResult<u64> {
        self.process.hold_memory()
    }

    fn release_memory(&mut self) -> IoResult<()> {
        self.process.release_memory()
    }
}

struct Spoiled {
    input: Box<dyn Write + Send>,
    line: usize,
    message: String,
}

impl Write for Spoiled {
    fn write(&mut self, bytes: &[u8]) -> IoResult<usize> {
        if self.line == 1 && bytes != b"\n" {
            self.input.write_all(self.message.as_bytes())?;
        } else {
            self.input.write_all(bytes)?;
        }
        if bytes == b"\n" {
            self.line = self.line.saturating_sub(1);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> IoResult<()> {
        self.input.flush()
    }
}

#[cfg(test)]
mod tests;
