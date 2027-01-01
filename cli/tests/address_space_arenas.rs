#![cfg(all(target_os = "linux", target_env = "gnu", target_pointer_width = "64"))]

use crate::common::{stderr_of, write_file};
use crate::offline_socket_guard::strace_is_missing;
use std::path::Path;
use std::process::Command;

const ARENA_RESERVATION: &str = "mmap(NULL, 134217728, PROT_NONE,";
const LIMITS_READ: &str = "\"/proc/self/limits\"";

fn startup_trace(dir: &Path, limit: &str, args: &[&str]) -> String {
    let log = dir.join("startup.trace");
    let output = Command::new("strace")
        .args(["-f", "-qq", "-e", "trace=mmap,openat", "-e", "signal=none"])
        .arg("-o")
        .arg(&log)
        .args(["--", "sh", "-c"])
        .arg(format!("ulimit -v {limit}; exec \"$0\" \"$@\""))
        .arg(env!("CARGO_BIN_EXE_iqleb"))
        .args(args)
        .current_dir(dir)
        .env_remove("GLIBC_TUNABLES")
        .env_remove("MALLOC_ARENA_MAX")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
    std::fs::read_to_string(log).unwrap()
}

fn assert_arenas_only_without_a_limit(args: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    if strace_is_missing(dir.path(), "address-space arenas") {
        return;
    }
    write_file(dir.path(), "tiny.csv", "id,name\n1,a\n2,b\n");
    startup_trace(
        dir.path(),
        "unlimited",
        &["convert", "tiny.csv", "-o", "tiny.xlsx"],
    );
    let unlimited = startup_trace(dir.path(), "unlimited", args);
    assert!(unlimited.contains(ARENA_RESERVATION), "{unlimited}");
    let limited = startup_trace(dir.path(), "524288", args);
    assert!(limited.contains(LIMITS_READ), "{limited}");
    assert!(!limited.contains(ARENA_RESERVATION), "{limited}");
}

#[test]
fn convert_threads_reserve_an_arena_only_without_an_address_space_limit() {
    assert_arenas_only_without_a_limit(&[
        "convert",
        "--overwrite",
        "tiny.csv",
        "-o",
        "tiny.parquet",
    ]);
}

#[test]
fn inspect_threads_reserve_an_arena_only_without_an_address_space_limit() {
    assert_arenas_only_without_a_limit(&["inspect", "tiny.xlsx"]);
}
