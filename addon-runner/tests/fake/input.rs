use std::os::fd::FromRawFd;

pub fn open(handle: u64) -> std::fs::File {
    unsafe { std::fs::File::from_raw_fd(handle as i32) }
}
