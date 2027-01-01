#![cfg(target_os = "linux")]

use super::avro_support::{append_avro_long, schema_with_nested_reuse, write_raw_ocf_with_codec};
use crate::common::address_space::cap_address_space_above_current;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

const CHILD_ENV: &str = "IQLEB_AVRO_BOUNDS_CHILD";
const HEADROOM: u64 = 512 * 1024 * 1024;
const TIME_BOUND: Duration = Duration::from_secs(10);
const SYNC: [u8; 16] = [0xa5; 16];

fn snappy_empty_block_declaring(length: u64) -> Vec<u8> {
    let mut payload = Vec::new();
    append_varint(&mut payload, length);
    payload.extend([0; 4]);
    payload
}

fn append_varint(bytes: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        bytes.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    bytes.push(value as u8);
}

fn write_snappy_file_with_empty_block(path: &Path, declared: u64) {
    write_raw_ocf_with_codec(
        path,
        "snappy",
        r#"{"type":"record","name":"R","fields":[{"name":"a","type":"long"}]}"#,
        0,
        &[],
    );
    let payload = snappy_empty_block_declaring(declared);
    let mut block = Vec::new();
    append_avro_long(&mut block, 0);
    append_avro_long(&mut block, payload.len() as u64);
    block.extend(&payload);
    block.extend(SYNC);
    let mut bytes = std::fs::read(path).unwrap();
    bytes.extend(block);
    std::fs::write(path, bytes).unwrap();
}

#[allow(unsafe_code)]
fn reserve_overhead() {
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
}

pub(super) fn in_capped_child(
    name: &str,
    headroom: u64,
    write: impl Fn(&Path),
    check: impl Fn(&Path),
) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        reserve_overhead();
        cap_address_space_above_current(headroom);
        std::thread::spawn(|| {
            std::thread::sleep(TIME_BOUND);
            eprintln!("the time bound of {TIME_BOUND:?} passed");
            std::process::exit(1);
        });
        let started = Instant::now();
        check(Path::new(&path));
        assert!(started.elapsed() < TIME_BOUND, "{:?}", started.elapsed());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.avro");
    write(&path);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, &path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{name} did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn reuse_is_refused(depth: u32, name: &str) {
    in_capped_child(
        name,
        HEADROOM,
        |path| {
            write_raw_ocf_with_codec(path, "null", &schema_with_nested_reuse(2, depth), 0, &[]);
        },
        |path| {
            let error = iqleb_core::inspect(path, None).unwrap_err();
            assert_eq!(error.kind(), "invalid-data", "{error}");
            assert!(error.to_string().contains("262144"), "{error}");
        },
    );
}

#[test]
fn a_schema_over_the_reuse_limit_is_refused_within_the_headroom() {
    reuse_is_refused(
        20,
        "avro_bounds_memory::a_schema_over_the_reuse_limit_is_refused_within_the_headroom",
    );
}

#[test]
fn a_schema_at_eight_times_the_reuse_size_is_refused_within_the_headroom() {
    reuse_is_refused(
        23,
        "avro_bounds_memory::a_schema_at_eight_times_the_reuse_size_is_refused_within_the_headroom",
    );
}

#[test]
fn a_deeper_schema_over_the_reuse_limit_is_refused_in_bounded_time() {
    reuse_is_refused(
        28,
        "avro_bounds_memory::a_deeper_schema_over_the_reuse_limit_is_refused_in_bounded_time",
    );
}

fn empty_snappy_block_is_refused(declared: u64, name: &str) {
    in_capped_child(
        name,
        HEADROOM,
        |path| write_snappy_file_with_empty_block(path, declared),
        |path| {
            let error = iqleb_core::inspect(path, None).unwrap_err();
            assert!(error.to_string().contains("zero-record block"), "{error}");
        },
    );
}

#[test]
fn an_empty_snappy_block_declaring_a_length_is_refused_within_the_headroom() {
    empty_snappy_block_is_refused(
        1 << 30,
        "avro_bounds_memory::an_empty_snappy_block_declaring_a_length_is_refused_within_the_headroom",
    );
}

#[test]
fn an_empty_snappy_block_declaring_eight_times_the_length_is_refused_within_the_headroom() {
    empty_snappy_block_is_refused(
        (1 << 32) - 1,
        "avro_bounds_memory::an_empty_snappy_block_declaring_eight_times_the_length_is_refused_within_the_headroom",
    );
}
