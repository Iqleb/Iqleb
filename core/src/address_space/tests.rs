use super::{jobs_within, parse};
use std::process::Command;
use std::sync::Barrier;

const MIB: u64 = 1024 * 1024;
const ARENA_CHILD: &str = "IQLEB_ADDRESS_SPACE_ARENA_CHILD";
const SHARE: u64 = 96 * MIB;
const THREAD_STACKS: u64 = 32 * MIB;
const ALLOCATING_THREADS: usize = 8;

const HEADER: &str =
    "Limit                     Soft Limit           Hard Limit           Units     \n";

fn limits(address_space: &str) -> String {
    format!(
        "{HEADER}Max cpu time              unlimited            unlimited            seconds   \n\
         Max address space         {address_space}  bytes     \nMax locked memory         8388608              8388608              bytes     \n"
    )
}

#[test]
fn a_numeric_soft_limit_is_read_in_bytes() {
    assert_eq!(parse(&limits("2048000000 unlimited")), Some(2_048_000_000));
    assert_eq!(parse(&limits("1 1")), Some(1));
    assert_eq!(
        parse(&limits("18446744073709551615 unlimited")),
        Some(u64::MAX)
    );
}

#[test]
fn an_unlimited_or_unreadable_limit_is_none() {
    assert_eq!(parse(&limits("unlimited unlimited")), None);
    assert_eq!(parse(&limits("18446744073709551616 unlimited")), None);
    assert_eq!(parse(&limits("-1 -1")), None);
    assert_eq!(parse(&limits("")), None);
    assert_eq!(parse(HEADER), None);
    assert_eq!(parse(""), None);
}

#[test]
fn only_the_address_space_line_counts() {
    let other = "Max data size             2048000000           2048000000           bytes     \n";
    assert_eq!(parse(other), None);
}

#[test]
fn the_running_process_limit_matches_the_kernel_text() {
    let text = std::fs::read_to_string("/proc/self/limits").unwrap();
    assert_eq!(super::limit(), parse(&text));
}

#[test]
fn jobs_keep_every_share_above_the_overhead_and_the_floor() {
    assert_eq!(jobs_within(0), 1);
    assert_eq!(jobs_within(256 * MIB), 1);
    assert_eq!(jobs_within(512 * MIB), 1);
    assert_eq!(jobs_within(639 * MIB), 1);
    assert_eq!(jobs_within(640 * MIB), 2);
    assert_eq!(jobs_within(1024 * MIB), 3);
    assert_eq!(jobs_within(2048 * MIB), 6);
    assert_eq!(jobs_within(u64::MAX), (u64::MAX / (320 * MIB)) as usize);
    for limit in [512 * MIB, 1024 * MIB, 2048 * MIB, 8192 * MIB] {
        let jobs = jobs_within(limit) as u64;
        assert!(limit / jobs - 256 * MIB >= 64 * MIB || jobs == 1);
    }
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[allow(unsafe_code)]
fn cap_address_space_above_current(headroom: u64) -> u64 {
    #[repr(C)]
    struct Rlimit {
        cur: u64,
        max: u64,
    }
    extern "C" {
        fn setrlimit(resource: u32, rlim: *const Rlimit) -> i32;
    }
    const RLIMIT_AS: u32 = 9;
    let kib: u64 = std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("VmSize:"))
        .unwrap()
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .unwrap();
    let bytes = kib * 1024 + headroom;
    let limit = Rlimit {
        cur: bytes,
        max: bytes,
    };
    assert_eq!(unsafe { setrlimit(RLIMIT_AS, &limit) }, 0);
    bytes
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[test]
fn threads_that_allocate_under_a_limit_leave_the_share_free() {
    const NAME: &str =
        "address_space::tests::threads_that_allocate_under_a_limit_leave_the_share_free";
    if std::env::var_os(ARENA_CHILD).is_some() {
        let limit = cap_address_space_above_current(THREAD_STACKS + SHARE);
        assert_eq!(super::limit(), Some(limit));
        let barrier = Barrier::new(ALLOCATING_THREADS);
        std::thread::scope(|scope| {
            for _ in 0..ALLOCATING_THREADS {
                scope.spawn(|| {
                    let held = std::hint::black_box(vec![1u8; 1024]);
                    barrier.wait();
                    drop(held);
                });
            }
        });
        let mut share = Vec::<u8>::new();
        assert!(
            share.try_reserve_exact(SHARE as usize).is_ok(),
            "the share did not fit after {ALLOCATING_THREADS} threads allocated"
        );
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            NAME,
            "--nocapture",
            "--include-ignored",
            "--test-threads=1",
        ])
        .env(ARENA_CHILD, "1")
        .env_remove("GLIBC_TUNABLES")
        .env_remove("MALLOC_ARENA_MAX")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "the capped child failed ({:?}):\n{stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
