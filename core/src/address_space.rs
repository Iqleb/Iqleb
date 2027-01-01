use std::sync::OnceLock;

pub(crate) fn limit() -> Option<u64> {
    static LIMIT: OnceLock<Option<u64>> = OnceLock::new();
    *LIMIT.get_or_init(read)
}

pub fn share_arena_under_address_space_limit() {
    limit();
}

pub(crate) fn usable_share(files: u64) -> Option<u64> {
    limit().map(|limit| iqleb_image::usable_address_space(limit / files.max(1)))
}

const MIN_SHARE_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn max_jobs() -> Option<usize> {
    limit().map(jobs_within)
}

pub(crate) fn jobs_within(limit: u64) -> usize {
    let per_file = iqleb_image::ADDRESS_SPACE_OVERHEAD_BYTES + MIN_SHARE_BYTES;
    usize::try_from(limit / per_file).map_or(usize::MAX, |jobs| jobs.max(1))
}

#[cfg(target_os = "linux")]
fn read() -> Option<u64> {
    let limit = parse(&std::fs::read_to_string("/proc/self/limits").ok()?)?;
    share_one_arena();
    Some(limit)
}

#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(unsafe_code)]
fn share_one_arena() {
    extern "C" {
        fn mallopt(param: i32, value: i32) -> i32;
    }
    const M_ARENA_MAX: i32 = -8;
    unsafe { mallopt(M_ARENA_MAX, 1) };
}

#[cfg(all(target_os = "linux", not(target_env = "gnu")))]
fn share_one_arena() {}

#[cfg(not(target_os = "linux"))]
fn read() -> Option<u64> {
    None
}

#[cfg(target_os = "linux")]
fn parse(limits: &str) -> Option<u64> {
    limits
        .lines()
        .find_map(|line| line.strip_prefix("Max address space"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
