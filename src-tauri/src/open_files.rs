use std::ffi::c_int;

const CEILING: u64 = 10_240;
const OPEN_FILES: c_int = if cfg!(target_os = "macos") { 8 } else { 7 };

#[repr(C)]
struct Limit {
    soft: u64,
    hard: u64,
}

extern "C" {
    fn getrlimit(resource: c_int, limit: *mut Limit) -> c_int;
    fn setrlimit(resource: c_int, limit: *const Limit) -> c_int;
}

fn current() -> Option<Limit> {
    let mut limit = Limit { soft: 0, hard: 0 };
    (unsafe { getrlimit(OPEN_FILES, &mut limit) } == 0).then_some(limit)
}

pub(crate) fn soft_limit() -> Option<u64> {
    current().map(|limit| limit.soft)
}

pub(crate) fn raise_limit() {
    let Some(limit) = current() else {
        return;
    };
    let soft = limit.hard.min(CEILING);
    if soft > limit.soft {
        unsafe { setrlimit(OPEN_FILES, &Limit { soft, ..limit }) };
    }
}

#[cfg(test)]
mod tests;
