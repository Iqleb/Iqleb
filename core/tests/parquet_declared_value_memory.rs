#![cfg(target_os = "linux")]

use super::declared_size_preflight::{
    data_page, flat_schema, parquet, Chunk, FIXED_LEN_BYTE_ARRAY,
};
use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use iqleb_core::{convert, inspect, OutputFormat};
use std::path::Path;
use std::process::Command;

const CHILD_PATH: &str = "IQLEB_DECLARED_VALUE_PATH";
const CHILD_COMMAND: &str = "IQLEB_DECLARED_VALUE_COMMAND";
const VALUE_BYTES: usize = 32 * 1024 * 1024;
const BUDGET_MB: u64 = 256;
const HEADROOM: u64 = 400 * 1024 * 1024;

fn single_row_file() -> Vec<u8> {
    parquet(Chunk {
        schema: flat_schema(FIXED_LEN_BYTE_ARRAY, Some(VALUE_BYTES as i32)),
        path: vec!["a"],
        physical: FIXED_LEN_BYTE_ARRAY,
        codec: 0,
        dictionary: None,
        data: data_page(1, 0, &vec![0u8; VALUE_BYTES]),
        values: 1,
        rows: 1,
    })
}

fn run_in_child(path: &Path, command: &str) {
    cap_address_space_above_current(HEADROOM);
    let outcome = match command {
        "inspect" => inspect(path, None).map(|_| ()),
        _ => convert(
            path,
            &path.with_extension("csv"),
            &options_for(OutputFormat::Csv),
            |_| {},
        )
        .map(|_| ()),
    };
    if let Err(error) = outcome {
        assert_eq!(error.kind(), "needs-memory", "{error}");
    }
}

fn in_capped_child(name: &str, command: &str) {
    if let Ok(path) = std::env::var(CHILD_PATH) {
        run_in_child(Path::new(&path), &std::env::var(CHILD_COMMAND).unwrap());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.parquet");
    std::fs::write(&path, single_row_file()).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_PATH, &path)
        .env(CHILD_COMMAND, command)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB.to_string())
        .env("MALLOC_ARENA_MAX", "1")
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

#[test]
fn an_oversized_declared_value_is_bounded_by_inspect() {
    in_capped_child(
        "parquet_declared_value_memory::an_oversized_declared_value_is_bounded_by_inspect",
        "inspect",
    );
}

#[test]
fn an_oversized_declared_value_is_bounded_by_convert() {
    in_capped_child(
        "parquet_declared_value_memory::an_oversized_declared_value_is_bounded_by_convert",
        "convert",
    );
}
