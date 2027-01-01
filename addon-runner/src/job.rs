use std::path::Path;
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use iqleb_addons::Enabled;
use serde_json::{json, Map, Value};

use crate::pipes::{read_lines, write_lines, Output, Tail};
use crate::program::RunningProgram;
use crate::sandbox::{Exceeded, Exit, Launch, NotStarted, Process, Sandbox};
use crate::session::MAX_RUNS;
use crate::{Message, Note, Program, Session, Staging, Stream, Task, Violation};

pub(crate) const TICK: Duration = Duration::from_millis(20);
const MEASURE: Duration = Duration::from_millis(100);
pub(crate) const DRAIN: Duration = Duration::from_secs(1);
const QUEUED_LINES: usize = 16;
const INPUT_PATH: &str = "/proc/self/fd/3";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limits {
    pub hello: Duration,
    pub job: Duration,
    pub stall: Duration,
    pub exit: Duration,
    pub memory: u64,
    pub output: u64,
    pub files: usize,
}

impl Limits {
    pub fn new(job: Duration, memory: u64, output: u64) -> Self {
        Limits {
            hello: Duration::from_secs(10),
            job,
            stall: Duration::from_secs(120),
            exit: Duration::from_secs(2),
            memory,
            output,
            files: 64,
        }
    }
}

pub struct Request<'a> {
    pub input: &'a Path,
    pub input_format: &'a str,
    pub output_format: &'a str,
    pub output_name: &'a str,
    pub options: Map<String, Value>,
}

pub struct Job<'a> {
    pub addon: &'a Enabled,
    pub program: Option<&'a Program>,
    pub task: Task,
    pub request: Request<'a>,
    pub limits: Limits,
    pub staging_parent: &'a Path,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Ready,
    Progress(f64),
    Note(Note),
}

pub enum Finished {
    Converted(Staging),
    Inspected {
        container: String,
        streams: Vec<Stream>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Cancelled,
    Core {
        code: &'static str,
        reason: String,
        errors: String,
    },
    Addon {
        note: Note,
        errors: String,
    },
}

impl Failure {
    pub fn code(&self) -> &'static str {
        match self {
            Failure::Cancelled => "cancelled",
            Failure::Core { code, .. } => code,
            Failure::Addon { note, .. } => note.code,
        }
    }
}

pub(crate) enum Stop {
    Cancelled,
    Core(&'static str, String),
    Addon(Note),
}

impl Stop {
    fn after(self, errors: String) -> Failure {
        match self {
            Stop::Cancelled => Failure::Cancelled,
            Stop::Core(code, reason) => Failure::Core {
                code,
                reason,
                errors,
            },
            Stop::Addon(note) => Failure::Addon { note, errors },
        }
    }
}

impl From<Stop> for Failure {
    fn from(stop: Stop) -> Self {
        stop.after(String::new())
    }
}

impl From<Violation> for Stop {
    fn from(Violation(reason): Violation) -> Self {
        Stop::Core("addon-protocol", reason.to_string())
    }
}

fn timeout(limit: &str, time: Duration) -> Stop {
    Stop::Core(
        "addon-timeout",
        format!("{limit} of {} seconds passed", time.as_secs_f64()),
    )
}

fn crashed(reason: &str) -> Stop {
    Stop::Core("addon-crashed", reason.to_string())
}

pub(crate) struct Running(pub(crate) Box<dyn Process>);

impl Running {
    pub(crate) fn poll(&mut self) -> Result<Option<Exit>, Stop> {
        self.0
            .poll()
            .map_err(|error| crashed(&format!("its end cannot be seen: {error}")))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.0.kill();
    }
}

impl Job<'_> {
    pub fn run(
        &self,
        sandbox: &dyn Sandbox,
        cancelled: &dyn Fn() -> bool,
        on_event: &mut dyn FnMut(Event),
    ) -> Result<Finished, Failure> {
        let errors = Tail::default();
        let (reading, drained) = channel();
        self.work(sandbox, cancelled, on_event, &errors, reading)
            .map_err(|stop| {
                let _ = drained.recv_timeout(DRAIN);
                stop.after(errors.text())
            })
    }

    fn work(
        &self,
        sandbox: &dyn Sandbox,
        cancelled: &dyn Fn() -> bool,
        on_event: &mut dyn FnMut(Event),
        errors: &Tail,
        reading: Sender<()>,
    ) -> Result<Finished, Stop> {
        if cancelled() {
            return Err(Stop::Cancelled);
        }
        let staging = Staging::create(self.staging_parent, self.request.output_name)
            .map_err(|error| Stop::Core("write-failed", error.to_string()))?;
        let size = std::fs::File::open(self.request.input)
            .and_then(|input| input.metadata())
            .map_err(|error| Stop::Core("read-failed", error.to_string()))?
            .len();
        let started = sandbox
            .start(&Launch {
                executable: &self.addon.executable,
                arguments: &[],
                files: &self.addon.listed_files(),
                staging: staging.path(),
                input: self.request.input,
                input_by_path: false,
                limits: &self.limits,
            })
            .map_err(|error| match error {
                NotStarted::Sandbox(reason) => Stop::Core("sandbox-unavailable", reason),
                NotStarted::Program(reason) => crashed(&format!("it did not start: {reason}")),
            })?;
        let running = Running(started.process);
        let (send_line, lines) = sync_channel(QUEUED_LINES);
        let (messages, written) = channel();
        let (output, input) = (started.output, started.input);
        thread::spawn(move || read_lines(output, send_line));
        thread::spawn(move || write_lines(input, written));
        let kept = errors.clone();
        let stderr = started.errors;
        thread::spawn(move || {
            kept.read(stderr);
            drop(reading);
        });
        let now = Instant::now();
        let mut talk = Talk {
            job: self,
            sandbox,
            program: None,
            session: Session::new(
                &self.addon.manifest.id,
                &self.addon.manifest.version,
                self.task,
                self.program.map(|_| INPUT_PATH),
            ),
            running,
            staging: &staging,
            lines,
            messages: Some(messages),
            started: now,
            active: now,
            measured: now,
            bytes: 0,
        };
        let last = talk.run(size, started.input_handle, cancelled, on_event)?;
        drop(talk);
        match last {
            Message::Error(note) => Err(Stop::Addon(note)),
            Message::Inspected { container, streams } => {
                Ok(Finished::Inspected { container, streams })
            }
            _ if staging.has_output() => Ok(Finished::Converted(staging)),
            _ => Err(Stop::Core(
                "addon-output-rejected",
                "it did not create its output file".to_string(),
            )),
        }
    }
}

struct Talk<'a> {
    job: &'a Job<'a>,
    sandbox: &'a dyn Sandbox,
    session: Session<'a>,
    program: Option<RunningProgram>,
    running: Running,
    staging: &'a Staging,
    lines: Receiver<Output>,
    messages: Option<Sender<String>>,
    started: Instant,
    active: Instant,
    measured: Instant,
    bytes: u64,
}

impl Talk<'_> {
    fn send(&self, message: &Value) {
        if let Some(messages) = &self.messages {
            let _ = messages.send(message.to_string());
        }
    }

    fn run(
        &mut self,
        size: u64,
        handle: u64,
        cancelled: &dyn Fn() -> bool,
        on_event: &mut dyn FnMut(Event),
    ) -> Result<Message, Stop> {
        self.send(&json!({
            "type": "hello",
            "protocol": [1],
            "core": env!("CARGO_PKG_VERSION"),
            "features": [],
        }));
        self.next(true, cancelled)?;
        on_event(Event::Ready);
        self.send(&self.job.message(size, handle));
        loop {
            match self.next(false, cancelled)? {
                Message::Progress(fraction) => on_event(Event::Progress(fraction)),
                Message::Note(note) => on_event(Event::Note(note)),
                Message::Run(arguments) => self.start_program(&arguments)?,
                last => return self.finish(last, cancelled),
            }
        }
    }

    fn next(&mut self, greeting: bool, cancelled: &dyn Fn() -> bool) -> Result<Message, Stop> {
        loop {
            if cancelled() {
                self.program = None;
                self.send(&json!({ "type": "cancel" }));
                let _ = self.wait_for_exit();
                return Err(Stop::Cancelled);
            }
            match self.lines.recv_timeout(TICK) {
                Ok(Output::Line(line)) => {
                    self.active = Instant::now();
                    let message = self.session.read(&line).or_else(|violation| {
                        self.check_output()?;
                        Err(Stop::from(violation))
                    })?;
                    self.measure()?;
                    return Ok(message);
                }
                Ok(output) => return Err(self.broken(output)),
                Err(RecvTimeoutError::Disconnected) => return Err(self.broken(Output::Closed)),
                Err(RecvTimeoutError::Timeout) => self.follow_program()?,
            }
            self.measure()?;
            let hello = self.job.limits.hello;
            if greeting && self.started.elapsed() >= hello {
                return Err(timeout("the time to answer hello", hello));
            }
        }
    }

    fn start_program(&mut self, arguments: &[String]) -> Result<(), Stop> {
        let Some(path) = &self.job.addon.program else {
            return Err(crashed("it has no confirmed program"));
        };
        std::fs::File::open(self.job.request.input)
            .map_err(|error| Stop::Core("read-failed", error.to_string()))?;
        let held = self
            .running
            .0
            .hold_memory()
            .map_err(|error| crashed(&format!("its memory cannot be held: {error}")))?;
        let limits = Limits {
            memory: self.job.limits.memory.saturating_sub(held),
            ..self.job.limits.clone()
        };
        self.program = Some(RunningProgram::start(
            self.sandbox,
            &Launch {
                executable: path,
                arguments,
                files: &self.job.addon.listed_files(),
                staging: self.staging.path(),
                input: self.job.request.input,
                input_by_path: true,
                limits: &limits,
            },
        )?);
        Ok(())
    }

    fn follow_program(&mut self) -> Result<(), Stop> {
        let Some(program) = &mut self.program else {
            return Ok(());
        };
        if program.said_more() {
            self.active = Instant::now();
        }
        let Some(exit) = program.poll()? else {
            return Ok(());
        };
        let (output, errors) = program.last_words();
        self.program = None;
        if exit.exceeded.is_some() {
            return Err(self.ended(Some(exit), ""));
        }
        let _ = self.running.0.release_memory();
        self.active = Instant::now();
        let run = self.session.program_ended();
        self.send(&json!({
            "type": "ran",
            "run": run,
            "exit": exit.status,
            "output": output,
            "errors": errors,
        }));
        Ok(())
    }

    fn wait_for_exit(&mut self) -> Result<Option<Exit>, Stop> {
        let deadline = Instant::now() + self.job.limits.exit;
        while Instant::now() < deadline && self.check_output().is_ok() {
            if let Some(exit) = self.running.poll()? {
                return Ok(Some(exit));
            }
            thread::sleep(TICK);
        }
        Ok(None)
    }

    fn broken(&mut self, output: Output) -> Stop {
        self.program = None;
        let exit = self.wait_for_exit();
        if let Err(stop) = self.check_output() {
            return stop;
        }
        match (output, exit) {
            (Output::TooLong, _) => Violation("a line is too long").into(),
            (Output::Unfinished, _) => Violation("its output ended inside a line").into(),
            (_, Err(stop)) => stop,
            (_, Ok(exit)) => self.ended(exit, "it ended without a last message"),
        }
    }

    fn ended(&self, exit: Option<Exit>, reason: &str) -> Stop {
        match exit.and_then(|exit| exit.exceeded) {
            Some(Exceeded::ProcessorTime) => timeout("the processor time", self.job.limits.job),
            Some(Exceeded::FileSize) => self.too_large(),
            None => crashed(reason),
        }
    }

    fn too_large(&self) -> Stop {
        let bytes = self.job.limits.output;
        let reason = format!("it wrote more than {bytes} bytes");
        Stop::Core("addon-output-rejected", reason)
    }

    fn measure(&mut self) -> Result<(), Stop> {
        let limits = &self.job.limits;
        if self.started.elapsed() >= limits.job {
            return Err(timeout("the time for the whole job", limits.job));
        }
        if self.measured.elapsed() < MEASURE {
            return Ok(());
        }
        self.measured = Instant::now();
        self.check_output()?;
        if self.active.elapsed() >= limits.stall {
            return Err(timeout("the time without progress", limits.stall));
        }
        Ok(())
    }

    fn check_output(&mut self) -> Result<(), Stop> {
        let limits = &self.job.limits;
        let bytes = self
            .staging
            .used(match self.job.task {
                Task::Convert => limits.files,
                Task::Inspect => 0,
            })
            .map_err(|error| Stop::Core("addon-output-rejected", error.to_string()))?;
        if bytes > limits.output {
            return Err(self.too_large());
        }
        if bytes > self.bytes {
            self.active = Instant::now();
        }
        self.bytes = bytes;
        Ok(())
    }

    fn finish(&mut self, last: Message, cancelled: &dyn Fn() -> bool) -> Result<Message, Stop> {
        self.messages = None;
        let limit = self.job.limits.exit;
        let deadline = Instant::now() + limit;
        let mut closed = false;
        let exit = loop {
            if cancelled() {
                return Err(Stop::Cancelled);
            }
            if closed {
                if let Some(exit) = self.running.poll()? {
                    break exit;
                }
                thread::sleep(TICK);
            } else {
                closed = match self.lines.recv_timeout(TICK) {
                    Ok(Output::Closed) | Err(RecvTimeoutError::Disconnected) => true,
                    Err(RecvTimeoutError::Timeout) => false,
                    Ok(_) => {
                        return Err(Violation("it sent something after its last message").into())
                    }
                };
            }
            self.measure()?;
            if Instant::now() >= deadline {
                return Err(timeout("the time to end after the last message", limit));
            }
        };
        self.check_output()?;
        if exit.status != Some(0) && !matches!(last, Message::Error(_)) {
            let reason = "it ended with a failure status after its last message";
            return Err(self.ended(Some(exit), reason));
        }
        Ok(last)
    }
}

impl Job<'_> {
    fn message(&self, size: u64, handle: u64) -> Value {
        let limits = json!({
            "wallSeconds": self.limits.job.as_secs(),
            "stallSeconds": self.limits.stall.as_secs(),
            "memoryBytes": self.limits.memory,
            "outputBytes": self.limits.output,
            "runs": if self.program.is_some() { MAX_RUNS } else { 0 },
        });
        let mut input = json!({
            "handle": handle,
            "format": self.request.input_format,
            "size": size,
        });
        if self.program.is_some() {
            input["path"] = INPUT_PATH.into();
        }
        match self.task {
            Task::Inspect => {
                json!({ "type": "inspect", "job": 1, "input": input, "limits": limits })
            }
            Task::Convert => json!({
                "type": "convert",
                "job": 1,
                "input": input,
                "output": {
                    "directory": ".",
                    "name": self.request.output_name,
                    "format": self.request.output_format,
                },
                "options": self.request.options,
                "limits": limits,
            }),
        }
    }
}
