use std::process::{Command, Stdio};

pub(super) const JOBS_ENV: &str = "CARGO_BUILD_JOBS";
const GIB_PER_JOB: u64 = 6;
const GIB_PER_CHECK_JOB: u64 = 3;
const KIB_PER_GIB: u64 = 1 << 20;
pub(super) const LOW_MEMORY_GIB: u64 = 16;

pub(super) fn jobs_for(memory_gib: u64, cpus: usize) -> usize {
    let jobs = if memory_gib <= LOW_MEMORY_GIB {
        memory_gib / GIB_PER_JOB
    } else {
        memory_gib.div_ceil(GIB_PER_JOB)
    };
    usize::try_from(jobs).unwrap_or(cpus).clamp(1, cpus.max(1))
}

pub(super) fn overlap_lanes(memory_gib: Option<u64>) -> bool {
    memory_gib.is_none_or(|gib| gib > LOW_MEMORY_GIB)
}

pub(super) fn check_jobs(chosen: bool, memory_gib: Option<u64>, cpus: usize) -> Option<usize> {
    if chosen {
        return None;
    }
    let jobs = usize::try_from(memory_gib? / GIB_PER_CHECK_JOB).unwrap_or(cpus);
    Some(jobs.clamp(1, cpus.max(1)))
}

pub(super) fn cpus() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from)
}

pub(super) fn meminfo_kib(meminfo: &str, label: &str) -> Option<u64> {
    meminfo
        .lines()
        .find_map(|line| line.strip_prefix(label))?
        .trim()
        .strip_suffix("kB")?
        .trim()
        .parse()
        .ok()
}

pub(super) fn meminfo_gib(meminfo: &str) -> Option<u64> {
    Some(meminfo_kib(meminfo, "MemTotal:")? / KIB_PER_GIB)
}

pub(super) fn memory_gib() -> Option<u64> {
    if cfg!(windows) {
        let output = Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
            ])
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let bytes: u64 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .ok()?;
        Some(bytes >> 30)
    } else {
        meminfo_gib(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }
}

pub(super) fn default_jobs(chosen: bool, memory_gib: Option<u64>) -> Option<usize> {
    if chosen {
        return None;
    }
    memory_gib.map(|gib| jobs_for(gib, cpus()))
}

pub(super) fn test_build_jobs(small: bool, chosen: bool, memory_gib: Option<u64>) -> Option<usize> {
    if small && !overlap_lanes(memory_gib) {
        check_jobs(chosen, memory_gib, cpus())
    } else {
        default_jobs(chosen, memory_gib)
    }
}
