mod child;
mod files;
mod filter;
mod listener;
#[cfg(test)]
mod tests;

use std::ffi::CString;
use std::fs::File;
use std::io::{Error, Result};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};

use crate::job::TICK;
use crate::sandbox::{Exceeded, Exit, Launch, NotStarted, Process, Sandbox, Started};
use child::{Child, INPUT, STEP};
use files::Reach;

const MIN_LANDLOCK: i64 = 3;

pub struct Linux;

struct Running {
    process: std::process::Child,
    memory: u64,
}

impl Running {
    fn limit_memory(&self, most: u64) -> Result<()> {
        listener::limit(self.process.id(), libc::RLIMIT_AS, most, self.memory)
    }

    fn memory_in_use(&self) -> Result<u64> {
        listener::status(self.process.id(), "VmSize:")
            .map(|size| size * 1024)
            .ok_or_else(|| Error::other("it ended"))
    }
}

impl Process for Running {
    fn poll(&mut self) -> Result<Option<Exit>> {
        Ok(self.process.try_wait()?.map(|status| Exit {
            status: status.code(),
            exceeded: match status.signal() {
                Some(libc::SIGXCPU) => Some(Exceeded::ProcessorTime),
                Some(libc::SIGXFSZ) => Some(Exceeded::FileSize),
                _ => None,
            },
        }))
    }

    fn kill(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }

    fn hold_memory(&mut self) -> Result<u64> {
        let before = self.memory_in_use()?;
        self.limit_memory(before)?;
        Ok(before.max(self.memory_in_use()?))
    }

    fn release_memory(&mut self) -> Result<()> {
        self.limit_memory(self.memory)
    }
}

impl Sandbox for Linux {
    fn unavailable(&self) -> Option<String> {
        supported(files::landlock_version()).err()
    }

    fn start(&self, launch: &Launch) -> std::result::Result<Started, NotStarted> {
        supported(files::landlock_version()).map_err(NotStarted::Sandbox)?;
        prepare(launch, |_| ())
    }
}

fn supported(landlock: i64) -> std::result::Result<(), String> {
    if landlock >= MIN_LANDLOCK {
        Ok(())
    } else {
        Err("add-ons need Linux 6.2 or later with Landlock turned on".to_string())
    }
}

fn setup(error: Error) -> NotStarted {
    NotStarted::Sandbox(format!("the protection could not be prepared ({error})"))
}

fn refused(error: Error) -> NotStarted {
    NotStarted::Program(error.to_string())
}

fn at_most(resource: libc::__rlimit_resource_t, wanted: u64) -> Result<u64> {
    let mut now = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    match unsafe { libc::getrlimit(resource, &mut now) } {
        0 => Ok(wanted.min(now.rlim_max)),
        _ => Err(Error::last_os_error()),
    }
}

fn failed(error: Error, guarded: bool) -> NotStarted {
    match error.raw_os_error() {
        Some(code) if code >= STEP => NotStarted::Sandbox(format!(
            "step {} of the protection did not work ({})",
            code / STEP,
            Error::from_raw_os_error(code % STEP)
        )),
        _ if guarded => refused(error),
        _ => setup(error),
    }
}

fn reaches_the_program(process: &mut std::process::Child, guarded: &Receiver<()>) -> bool {
    loop {
        match guarded.recv_timeout(TICK) {
            Err(RecvTimeoutError::Timeout) if matches!(process.try_wait(), Ok(None)) => {}
            Err(RecvTimeoutError::Timeout) => return guarded.try_recv().is_ok(),
            reached => return reached.is_ok(),
        }
    }
}

fn prepare(
    launch: &Launch,
    change: impl FnOnce(&mut Child),
) -> std::result::Result<Started, NotStarted> {
    let decoys = tempfile::tempdir().map_err(setup)?;
    let decoy = decoys.path().join("file");
    std::fs::write(&decoy, "x").map_err(setup)?;
    let beside_decoy = decoys.path().join("new");
    let loader = files::loader(launch.executable).map_err(refused)?;
    let reach = Reach {
        executable: launch.executable,
        files: launch.files,
        staging: launch.staging,
        decoy: &decoy,
        loader: loader.as_deref(),
        input: launch.input_by_path.then_some(launch.input),
    };
    let rules = reach.rules().map_err(setup)?;
    let input = File::open(launch.input).map_err(refused)?;
    let (ours, theirs) = UnixStream::pair().map_err(setup)?;
    let processors = std::thread::available_parallelism().map_or(1, usize::from) as u64;
    let time = launch.limits.job.as_secs().max(1) * processors;
    let bytes = at_most(libc::RLIMIT_FSIZE, launch.limits.output).map_err(setup)?;
    let memory = at_most(libc::RLIMIT_AS, launch.limits.memory).map_err(setup)?;
    let last = at_most(libc::RLIMIT_CPU, time + 1).map_err(setup)?;
    let text = |path: &Path| CString::new(path.as_os_str().as_bytes());
    let mut child = Child {
        launcher: std::process::id() as libc::pid_t,
        limits: [
            (libc::RLIMIT_AS, memory, memory),
            (libc::RLIMIT_FSIZE, bytes, bytes),
            (libc::RLIMIT_CPU, time.min(last.saturating_sub(1)), last),
            (libc::RLIMIT_CORE, 0, 0),
            (libc::RLIMIT_MEMLOCK, 0, 0),
        ],
        rules: rules.as_raw_fd(),
        asking: filter::asking(),
        socket: theirs.as_raw_fd(),
        input: input.as_raw_fd(),
        filter: filter::Filter::new(),
        decoy: text(&decoy).map_err(|error| setup(error.into()))?,
        beside_decoy: text(&beside_decoy).map_err(|error| setup(error.into()))?,
    };
    change(&mut child);
    let mut command = Command::new(launch.executable);
    command
        .args(launch.arguments)
        .env_clear()
        .env("LANG", "C.UTF-8")
        .env("MALLOC_ARENA_MAX", "2")
        .current_dir(launch.staging)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    unsafe { command.pre_exec(move || child.enter()) };
    let (reached, guarded) = channel();
    std::thread::Builder::new()
        .spawn(move || listener::answer(OwnedFd::from(ours), &reached))
        .map_err(setup)?;
    let mut process = command
        .spawn()
        .map_err(|error| failed(error, guarded.try_recv().is_ok()))?;
    drop(theirs);
    if !reaches_the_program(&mut process, &guarded) {
        let _ = process.kill();
        let _ = process.wait();
        return Err(setup(Error::other("it ended before the program started")));
    }
    let missing = || setup(Error::other("a pipe is missing"));
    Ok(Started {
        input: Box::new(process.stdin.take().ok_or_else(missing)?),
        output: Box::new(process.stdout.take().ok_or_else(missing)?),
        errors: Box::new(process.stderr.take().ok_or_else(missing)?),
        process: Box::new(Running { process, memory }),
        input_handle: INPUT as u64,
    })
}
