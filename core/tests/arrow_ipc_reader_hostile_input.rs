#![cfg(target_os = "linux")]

use crate::common::ipc_file::ipc_file;
use arrow::array::{ArrayRef, DictionaryArray, RecordBatch};
use arrow::datatypes::Int32Type;
use arrow::ipc::root_as_footer;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const CHILD_PATH: &str = "IQLEB_ARROW_IPC_HOSTILE_CHILD";
const CHILD_TEST: &str = "arrow_ipc_reader_hostile_input::refusal_child";
const ADDRESS_SPACE_KIB: u64 = 3 * 1024 * 1024;
const SEEDS: [u64; 4] = [1, 7, 42, 2026];

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn valid_file() -> Vec<u8> {
    let values: DictionaryArray<Int32Type> = ["a", "b", "c", "a"].into_iter().collect();
    let batch = RecordBatch::try_from_iter(vec![("d", Arc::new(values) as ArrayRef)]).unwrap();
    ipc_file(&batch)
}

fn dictionary_entries(data: &[u8]) -> Vec<usize> {
    let tail = data.len() - 10;
    let length = i32::from_le_bytes(data[tail..tail + 4].try_into().unwrap()) as usize;
    let footer = &data[tail - length..tail];
    root_as_footer(footer)
        .unwrap()
        .dictionaries()
        .unwrap()
        .iter()
        .map(|block| tail - length + block as *const _ as usize - footer.as_ptr() as usize)
        .collect()
}

fn hostile_file(dir: &Path, seed: u64) -> PathBuf {
    let mut data = valid_file();
    let mut state = seed;
    for entry in dictionary_entries(&data) {
        let declared = (1i64 << 40) + (next(&mut state) % (1 << 50)) as i64;
        data[entry + 16..entry + 24].copy_from_slice(&declared.to_le_bytes());
    }
    let last = data.len() - 1;
    data[last] ^= 1;
    let path = dir.join(format!("hostile-{seed}.arrow"));
    std::fs::write(&path, &data).unwrap();
    path
}

#[test]
fn arrow_ipc_reader_refuses_hostile_input_within_the_address_space_cap() {
    let dir = tempfile::tempdir().unwrap();
    for seed in SEEDS {
        let path = hostile_file(dir.path(), seed);
        let output = Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ulimit -v {ADDRESS_SPACE_KIB}; exec \"$0\" --exact {CHILD_TEST} --include-ignored --nocapture"
            ))
            .arg(std::env::current_exe().unwrap())
            .env(CHILD_PATH, &path)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "seed {seed}: {:?}\n{}{}",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
#[ignore = "runs only as the child of the address-space test"]
fn refusal_child() {
    let Ok(path) = std::env::var(CHILD_PATH) else {
        return;
    };
    let path = PathBuf::from(path);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..Default::default()
    };
    assert!(convert(&path, &path.with_extension("csv"), &options, |_| {}).is_err());
}
