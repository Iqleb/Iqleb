use std::path::Path;
#[cfg(any(unix, windows))]
use std::process::{Command, Stdio};
#[cfg(any(unix, windows))]
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

pub(super) const OUTPUT_CAP_BYTES: usize = 4 << 20;

pub(crate) struct Observed {
    pub truncated: bool,
    pub exited_ok: bool,
    pub signal: Option<i32>,
    pub stdout: String,
    pub peak_rss_mb: u64,
    pub secs: f64,
}

pub(crate) struct Measured {
    pub observed: Observed,
    pub exit_code: Option<i32>,
    pub peak_bytes: u64,
    pub counter: &'static str,
}

#[cfg(any(unix, windows))]
fn replay_command(exe: &Path, args: &[String], budget_mb: u64) -> Command {
    let mut command = Command::new(exe);
    command
        .args(args)
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

#[cfg(any(unix, windows))]
fn kept_output(
    mut stdout: impl std::io::Read + Send + 'static,
) -> std::sync::mpsc::Receiver<(String, bool)> {
    let (text_tx, text_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut chunk = [0u8; 8192];
        let mut truncated = false;
        while let Ok(read) = stdout.read(&mut chunk) {
            if read == 0 {
                break;
            }
            let room = OUTPUT_CAP_BYTES - kept.len();
            kept.extend_from_slice(&chunk[..read.min(room)]);
            truncated |= read > room;
        }
        let _ = text_tx.send((String::from_utf8_lossy(&kept).into_owned(), truncated));
    });
    text_rx
}

#[cfg(unix)]
pub(super) mod unix {
    use super::{Measured, Observed};
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Command, ExitStatus};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[cfg(target_os = "linux")]
    const RLIMIT_AS: i32 = 9;
    #[cfg(not(target_os = "linux"))]
    const RLIMIT_AS: i32 = 5;
    const SIGINT: i32 = 2;
    const SIGKILL: i32 = 9;
    const READ_GRACE: Duration = Duration::from_secs(5);
    const RUSAGE_WORDS: usize = 18;
    const MAXRSS_WORD: usize = 4;
    const BYTES_PER_MIB: u64 = 1024 * 1024;
    #[cfg(target_os = "macos")]
    const MAXRSS_UNIT: u64 = 1;
    #[cfg(not(target_os = "macos"))]
    const MAXRSS_UNIT: u64 = 1024;
    #[cfg(target_os = "macos")]
    const COUNTER: &str = "wait4 ru_maxrss (macOS bytes)";
    #[cfg(not(target_os = "macos"))]
    const COUNTER: &str = "wait4 ru_maxrss (Linux KiB * 1024)";

    pub(in super::super) fn mib_ceil(raw: u64, per_mib: u64) -> u64 {
        raw.div_ceil(per_mib)
    }

    extern "C" {
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        fn malloc_trim(pad: usize) -> i32;
        fn setrlimit(resource: i32, limit: *const [u64; 2]) -> i32;
        fn wait4(pid: i32, status: *mut i32, options: i32, usage: *mut [i64; RUSAGE_WORDS]) -> i32;
        fn kill(pid: i32, signal: i32) -> i32;
    }

    pub(super) fn interrupt(pid: u32) -> Result<(), String> {
        let refused = unsafe { kill(pid as i32, SIGINT) };
        match refused {
            0 => Ok(()),
            _ => Err(format!(
                "SIGINT failed: {}",
                std::io::Error::last_os_error()
            )),
        }
    }

    pub(super) fn measure(
        mut command: Command,
        limit_mb: Option<u64>,
        kill_after: Duration,
        started_pid: &AtomicU32,
    ) -> Result<Measured, String> {
        command.process_group(0);
        unsafe {
            command.pre_exec(move || {
                if let Some(bytes) = limit_mb.map(|limit| limit * BYTES_PER_MIB) {
                    let limit = [bytes, bytes];
                    setrlimit(RLIMIT_AS, &limit);
                }
                Ok(())
            });
        }
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        unsafe {
            malloc_trim(0);
        }
        let started = Instant::now();
        let mut child = command
            .spawn()
            .map_err(|error| super::not_started(&command, &error))?;
        started_pid.store(child.id(), Ordering::Release);
        let pid = child.id() as i32;
        let text_rx = child.stdout.take().map(super::kept_output);
        let (done, wait) = mpsc::channel::<()>();
        let watchdog = std::thread::spawn(move || {
            if wait.recv_timeout(kill_after).is_err() {
                unsafe {
                    kill(-pid, SIGKILL);
                }
            }
        });
        let mut status = 0i32;
        let mut usage = [0i64; RUSAGE_WORDS];
        let reaped = unsafe { wait4(pid, &mut status, 0, &mut usage) };
        started_pid.store(0, Ordering::Release);
        let secs = started.elapsed().as_secs_f64();
        unsafe {
            kill(-pid, SIGKILL);
        }
        let _ = done.send(());
        let _ = watchdog.join();
        if reaped != pid {
            return Err(format!("wait4 failed: {}", std::io::Error::last_os_error()));
        }
        let status = ExitStatus::from_raw(status);
        let peak_bytes = u64::try_from(usage[MAXRSS_WORD]).unwrap_or(0) * MAXRSS_UNIT;
        let (stdout, truncated) = text_rx
            .and_then(|text| text.recv_timeout(READ_GRACE).ok())
            .unwrap_or_default();
        Ok(Measured {
            observed: Observed {
                truncated,
                exited_ok: status.success(),
                signal: status.signal(),
                stdout,
                peak_rss_mb: mib_ceil(peak_bytes, BYTES_PER_MIB),
                secs,
            },
            exit_code: status.code(),
            peak_bytes,
            counter: COUNTER,
        })
    }
}

#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
use windows as platform;

#[cfg(any(unix, windows))]
fn not_started(command: &Command, error: &std::io::Error) -> String {
    let program = Path::new(command.get_program());
    format!("could not start {}: {error}", program.display())
}

#[cfg(any(unix, windows))]
pub(crate) fn measure(command: Command, kill_after: Duration) -> Result<Measured, String> {
    measure_limited(command, None, kill_after, &AtomicU32::new(0))
}

#[cfg(any(unix, windows))]
pub(crate) fn measure_limited(
    command: Command,
    address_space_mb: Option<u64>,
    kill_after: Duration,
    started_pid: &AtomicU32,
) -> Result<Measured, String> {
    platform::measure(command, address_space_mb, kill_after, started_pid)
}

#[cfg(any(unix, windows))]
pub(crate) fn interrupt(started_pid: &AtomicU32) -> Result<(), String> {
    match started_pid.load(Ordering::Acquire) {
        0 => Err("the program is not running".into()),
        pid => platform::interrupt(pid),
    }
}

#[cfg(any(unix, windows))]
pub(crate) fn run(
    exe: &Path,
    args: &[String],
    budget_mb: u64,
    address_space_mb: u64,
    kill_after: Duration,
) -> Result<Observed, String> {
    let command = replay_command(exe, args, budget_mb);
    measure_limited(
        command,
        Some(address_space_mb),
        kill_after,
        &AtomicU32::new(0),
    )
    .map(|measured| measured.observed)
}

#[cfg(windows)]
pub(super) mod windows {
    use super::{Measured, Observed};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    const CREATE_SUSPENDED: u32 = 0x4;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    const CTRL_BREAK_EVENT: u32 = 1;
    const EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const LIMIT_PROCESS_MEMORY: u32 = 0x100;
    const LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const KILL_EXIT_CODE: u32 = 0x4951_4C09;
    const KILL_SIGNAL: i32 = 9;
    const READ_GRACE: Duration = Duration::from_secs(5);
    const BYTES_PER_MIB: u64 = 1024 * 1024;
    const WORKING_SET: &str = "K32GetProcessMemoryInfo PeakWorkingSetSize";
    const CHILD_COMMIT: &str =
        "job object PeakProcessMemoryUsed (commit of the largest child process)";

    #[repr(C)]
    #[derive(Default)]
    pub(in super::super) struct ExtendedLimits {
        per_process_user_time: i64,
        per_job_user_time: i64,
        limit_flags: u32,
        minimum_working_set: usize,
        maximum_working_set: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
        io_counters: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[repr(C)]
    #[derive(Default)]
    pub(in super::super) struct MemoryCounters {
        size: u32,
        page_fault_count: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged_pool: usize,
        quota_paged_pool: usize,
        quota_peak_non_paged_pool: usize,
        quota_non_paged_pool: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(attributes: *const u8, name: *const u16) -> isize;
        fn SetInformationJobObject(
            job: isize,
            class: i32,
            information: *const ExtendedLimits,
            length: u32,
        ) -> i32;
        fn QueryInformationJobObject(
            job: isize,
            class: i32,
            information: *mut ExtendedLimits,
            length: u32,
            returned: *mut u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: isize, process: isize) -> i32;
        fn TerminateJobObject(job: isize, exit_code: u32) -> i32;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut MemoryCounters, size: u32)
            -> i32;
        fn GenerateConsoleCtrlEvent(event: u32, group: u32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn NtResumeProcess(process: isize) -> i32;
    }

    struct Job(isize);

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    fn os_error(what: &str) -> String {
        format!("{what} failed: {}", std::io::Error::last_os_error())
    }

    fn job_with_process_memory_limit(bytes: Option<u64>) -> Result<Job, String> {
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle == 0 {
            return Err(os_error("CreateJobObjectW"));
        }
        let job = Job(handle);
        let limits = ExtendedLimits {
            limit_flags: LIMIT_KILL_ON_JOB_CLOSE | bytes.map_or(0, |_| LIMIT_PROCESS_MEMORY),
            process_memory_limit: bytes
                .map_or(0, |bytes| usize::try_from(bytes).unwrap_or(usize::MAX)),
            ..ExtendedLimits::default()
        };
        let set = unsafe {
            SetInformationJobObject(
                job.0,
                EXTENDED_LIMIT_INFORMATION,
                &limits,
                size_of::<ExtendedLimits>() as u32,
            )
        };
        if set == 0 {
            return Err(os_error("SetInformationJobObject"));
        }
        Ok(job)
    }

    fn job_peak_process_commit(job: &Job) -> Result<usize, String> {
        let mut limits = ExtendedLimits::default();
        let queried = unsafe {
            QueryInformationJobObject(
                job.0,
                EXTENDED_LIMIT_INFORMATION,
                &mut limits,
                size_of::<ExtendedLimits>() as u32,
                std::ptr::null_mut(),
            )
        };
        if queried == 0 {
            return Err(os_error("QueryInformationJobObject"));
        }
        Ok(limits.peak_process_memory_used)
    }

    pub(super) fn interrupt(pid: u32) -> Result<(), String> {
        let sent = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) };
        match sent {
            0 => Err(os_error("GenerateConsoleCtrlEvent")),
            _ => Ok(()),
        }
    }

    pub(super) fn measure(
        mut command: Command,
        limit_mb: Option<u64>,
        kill_after: Duration,
        started_pid: &AtomicU32,
    ) -> Result<Measured, String> {
        let job = job_with_process_memory_limit(limit_mb.map(|limit| limit * BYTES_PER_MIB))?;
        command.creation_flags(CREATE_SUSPENDED | CREATE_NEW_PROCESS_GROUP);
        let started = Instant::now();
        let mut child = command
            .spawn()
            .map_err(|error| super::not_started(&command, &error))?;
        let process = child.as_raw_handle() as isize;
        let assigned = unsafe { AssignProcessToJobObject(job.0, process) };
        if assigned == 0 {
            let error = os_error("AssignProcessToJobObject");
            let _ = child.kill();
            return Err(error);
        }
        let resumed = unsafe { NtResumeProcess(process) };
        if resumed != 0 {
            let _ = child.kill();
            return Err(format!("NtResumeProcess failed: status {resumed:#x}"));
        }
        started_pid.store(child.id(), Ordering::Release);
        let text_rx = child.stdout.take().map(super::kept_output);
        let (done, wait) = mpsc::channel::<()>();
        let handle = job.0;
        let watchdog = std::thread::spawn(move || {
            if wait.recv_timeout(kill_after).is_err() {
                unsafe {
                    TerminateJobObject(handle, KILL_EXIT_CODE);
                }
            }
        });
        let status = child.wait();
        started_pid.store(0, Ordering::Release);
        let secs = started.elapsed().as_secs_f64();
        unsafe {
            TerminateJobObject(job.0, KILL_EXIT_CODE);
        }
        let _ = done.send(());
        let _ = watchdog.join();
        let status = status.map_err(|error| format!("wait failed: {error}"))?;
        let mut counters = MemoryCounters {
            size: size_of::<MemoryCounters>() as u32,
            ..MemoryCounters::default()
        };
        let counted = unsafe { K32GetProcessMemoryInfo(process, &mut counters, counters.size) };
        if counted == 0 {
            return Err(os_error("GetProcessMemoryInfo"));
        }
        let largest = job_peak_process_commit(&job)?;
        let (peak_bytes, counter) = if largest > counters.peak_pagefile {
            (largest as u64, CHILD_COMMIT)
        } else {
            (counters.peak_working_set as u64, WORKING_SET)
        };
        let (stdout, truncated) = text_rx
            .and_then(|text| text.recv_timeout(READ_GRACE).ok())
            .unwrap_or_default();
        let killed = status.code() == Some(KILL_EXIT_CODE as i32);
        Ok(Measured {
            observed: Observed {
                truncated,
                exited_ok: status.success(),
                signal: killed.then_some(KILL_SIGNAL),
                stdout,
                peak_rss_mb: (counters.peak_working_set as u64).div_ceil(BYTES_PER_MIB),
                secs,
            },
            exit_code: status.code(),
            peak_bytes,
            counter,
        })
    }
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn measure(
    _command: std::process::Command,
    _kill_after: Duration,
) -> Result<Measured, String> {
    Err(SKIP_REASON.into())
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn measure_limited(
    command: std::process::Command,
    _address_space_mb: Option<u64>,
    kill_after: Duration,
    _started_pid: &std::sync::atomic::AtomicU32,
) -> Result<Measured, String> {
    measure(command, kill_after)
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn interrupt(_started_pid: &std::sync::atomic::AtomicU32) -> Result<(), String> {
    Err(SKIP_REASON.into())
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn run(
    _exe: &Path,
    _args: &[String],
    _budget_mb: u64,
    _address_space_mb: u64,
    _kill_after: Duration,
) -> Result<Observed, String> {
    Err("SKIP".into())
}

pub(crate) const SKIP_REASON: &str = "this platform has neither the setrlimit address-space cap and wait4 rusage of Linux and macOS nor the job object of Windows";
pub(crate) const PRODUCER_SKIP_REASON: &str =
    "the producer replay is measured on Linux and macOS only; run it there";
