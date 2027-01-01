use super::address_space::cap_address_space_above_current;
use std::process::{Command, Output};

const SINGLE_ARENA: usize = 1;
const FIXED_MMAP_THRESHOLD: usize = 128 * 1024;

pub fn pinned_child(name: &str) -> Command {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", name, "--nocapture", "--include-ignored"])
        .env(
            "GLIBC_TUNABLES",
            format!(
                "glibc.malloc.arena_max={SINGLE_ARENA}:glibc.malloc.mmap_threshold={FIXED_MMAP_THRESHOLD}"
            ),
        );
    child
}

pub fn assert_passed(name: &str, output: &Output) {
    assert!(
        super::passed_one_test(output),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[allow(unsafe_code)]
pub fn cap_address_space_above_overhead(headroom: u64) {
    extern "C" {
        fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut u8;
    }
    const PROT_NONE: i32 = 0;
    const MAP_PRIVATE_ANONYMOUS_NORESERVE: i32 = 0x02 | 0x20 | 0x4000;
    let reserved = unsafe {
        mmap(
            std::ptr::null_mut(),
            iqleb_image::ADDRESS_SPACE_OVERHEAD_BYTES as usize,
            PROT_NONE,
            MAP_PRIVATE_ANONYMOUS_NORESERVE,
            -1,
            0,
        )
    };
    assert_ne!(reserved as isize, -1);
    cap_address_space_above_current(headroom);
}
