#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space;
use crate::common::ipc_file::ipc_file;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use arrow::array::{
    ArrayRef, Decimal128Array, DictionaryArray, Int8Array, ListViewArray, RecordBatch, StringArray,
};
use arrow::buffer::ScalarBuffer;
use arrow::datatypes::{Field, Int8Type};
use iqleb_core::{convert, inspect, ConvertOptions, OutputFormat};

const CHILD_ENV: &str = "IQLEB_VIEW_TEXT_CHARGE_CHILD";
const BUDGET_MB: u64 = 256;
const ADDRESS_SPACE_CAP: u64 = 1536 * 1024 * 1024;
const LIMIT_ITEMS: i32 = 1 << 20;

fn view_over(values: ArrayRef, sizes: Vec<i32>) -> ArrayRef {
    Arc::new(ListViewArray::new(
        Arc::new(Field::new("item", values.data_type().clone(), true)),
        ScalarBuffer::from(vec![0_i32; sizes.len()]),
        ScalarBuffer::from(sizes),
        values,
        None,
    ))
}

fn decimals(len: usize) -> ArrayRef {
    Arc::new(
        Decimal128Array::from(vec![150_i128; len])
            .with_precision_and_scale(10, 2)
            .unwrap(),
    )
}

fn dictionary_items(len: usize) -> ArrayRef {
    let keys = Int8Array::from(vec![0_i8; len]);
    let values: ArrayRef = Arc::new(StringArray::from(vec!["x"]));
    Arc::new(DictionaryArray::<Int8Type>::try_new(keys, values).unwrap())
}

fn write(dir: &Path, name: &str, column: ArrayRef) -> PathBuf {
    write_columns(dir, name, vec![column])
}

fn write_columns(dir: &Path, name: &str, columns: Vec<ArrayRef>) -> PathBuf {
    let batch = RecordBatch::try_from_iter(
        columns
            .into_iter()
            .enumerate()
            .map(|(index, column)| (format!("v{index}"), column)),
    )
    .unwrap();
    let path = dir.join(name);
    std::fs::write(&path, ipc_file(&batch)).unwrap();
    path
}

fn convert_kind(input: &Path) -> Result<(), String> {
    let output = input.with_extension("jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let result = convert(input, &output, &options, |_| {});
    let _ = std::fs::remove_file(&output);
    result.map(|_| ()).map_err(|e| e.kind().to_string())
}

fn inspect_kind(input: &Path) -> Result<(), String> {
    inspect(input, None)
        .map(|_| ())
        .map_err(|e| e.kind().to_string())
}

fn refused(input: &Path) {
    assert_eq!(convert_kind(input), Err("needs-memory".to_string()));
    assert_eq!(inspect_kind(input), Err("needs-memory".to_string()));
}

fn in_capped_child() -> bool {
    if std::env::var(CHILD_ENV).is_ok() {
        cap_address_space(ADDRESS_SPACE_CAP);
        return true;
    }
    let name = std::thread::current().name().unwrap().to_string();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, "1")
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB.to_string())
        .output()
        .unwrap();
    assert!(
        crate::common::passed_one_test(&output),
        "child did not finish cleanly ({:?}):\n{}{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

#[test]
fn a_decimal_view_column_with_shared_slots_is_refused_under_the_cap() {
    if !in_capped_child() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let items = 200_000;
    refused(&write(
        dir.path(),
        "decimals.arrow",
        view_over(decimals(items), vec![items as i32; 1_000]),
    ));
}

#[test]
fn a_dictionary_view_column_with_shared_slots_is_refused_under_the_cap() {
    if !in_capped_child() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    refused(&write(
        dir.path(),
        "dictionary.arrow",
        view_over(dictionary_items(1_000_000), vec![1_000_000; 100_000]),
    ));
}

fn disjoint_slots(items: i32) -> ArrayRef {
    let slots = 64;
    let size = LIMIT_ITEMS / 16;
    let offsets: Vec<i32> = (0..slots).map(|slot| slot * size).collect();
    let mut sizes = vec![size; slots as usize];
    sizes[slots as usize - 1] += items - slots * size;
    Arc::new(ListViewArray::new(
        Arc::new(Field::new("item", decimals(0).data_type().clone(), true)),
        ScalarBuffer::from(offsets),
        ScalarBuffer::from(sizes),
        decimals(items as usize),
        None,
    ))
}

#[test]
fn a_view_column_converts_at_the_limit_and_is_refused_one_item_over() {
    if !in_capped_child() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let at_limit = write(dir.path(), "at.arrow", disjoint_slots(4 * LIMIT_ITEMS));
    assert_eq!(inspect_kind(&at_limit), Ok(()));
    assert_eq!(convert_kind(&at_limit), Ok(()));
    let over = write(
        dir.path(),
        "over.arrow",
        disjoint_slots(4 * LIMIT_ITEMS + 1),
    );
    refused(&over);
}

#[test]
fn an_unshared_view_column_of_the_same_size_still_converts() {
    if !in_capped_child() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = write(
        dir.path(),
        "plain.arrow",
        view_over(decimals(LIMIT_ITEMS as usize), vec![LIMIT_ITEMS]),
    );
    assert_eq!(inspect_kind(&path), Ok(()));
    assert_eq!(convert_kind(&path), Ok(()));
}
