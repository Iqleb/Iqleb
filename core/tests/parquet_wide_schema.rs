#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use arrow::array::{ArrayRef, Int64Array, StructArray};
use arrow::datatypes::{DataType, Field, Schema};
use arrow::record_batch::RecordBatch;
use iqleb_core::{convert, inspect, OutputFormat};
use parquet::arrow::ArrowWriter;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

const CHILD_PATH: &str = "IQLEB_WIDE_SCHEMA_PATH";
const MIB: u64 = 1024 * 1024;
pub(crate) const LEAF_BYTES: u64 = 38 * 1024;
const EMPTY_LEAF_BYTES: u64 = 3584;
const CAP_HEADROOM: u64 = 400 * MIB;
const SMALL_BUDGET_MB: u64 = 200;
const WIDE: usize = 25_000;
const GROUP_BYTES: u64 = 5 * 1024;
const EMPTY_GROUP_BYTES: u64 = 2 * 1024;
const NAME_BYTES: u64 = 10;
const LONG_NAME: usize = 1024;
const SHORT_NAME: usize = 8;
pub(crate) const PLAIN_NAMES: u64 = NAME_BYTES * SHORT_NAME as u64;
const STRUCT_NAMES: u64 = NAME_BYTES * (SHORT_NAME as u64 + 1);

pub(crate) type Outcomes = Option<(String, String)>;

fn parquet_with_columns(dir: &Path, columns: usize, rows: usize, name_len: usize) -> PathBuf {
    let fields: Vec<Field> = (0..columns)
        .map(|i| Field::new(format!("{i:0>name_len$}"), DataType::Int64, true))
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let path = dir.join(format!("wide_{columns}_{rows}.parquet"));
    let mut writer =
        ArrowWriter::try_new(std::fs::File::create(&path).unwrap(), schema.clone(), None).unwrap();
    if rows > 0 {
        let column: ArrayRef = Arc::new(Int64Array::from(vec![7; rows]));
        let arrays = vec![column; columns];
        writer
            .write(&RecordBatch::try_new(schema, arrays).unwrap())
            .unwrap();
    }
    writer.close().unwrap();
    path
}

fn parquet_with_struct_columns(dir: &Path, columns: usize, rows: usize) -> PathBuf {
    let inner = Arc::new(Field::new("a", DataType::Int64, true));
    let fields: Vec<Field> = (0..columns)
        .map(|i| {
            Field::new(
                format!("{i:0>SHORT_NAME$}"),
                DataType::Struct(vec![inner.clone()].into()),
                true,
            )
        })
        .collect();
    let schema = Arc::new(Schema::new(fields));
    let values: ArrayRef = Arc::new(Int64Array::from(vec![7; rows]));
    let record: ArrayRef = Arc::new(StructArray::from(vec![(inner, values)]));
    let path = dir.join(format!("structs_{columns}_{rows}.parquet"));
    let mut writer =
        ArrowWriter::try_new(std::fs::File::create(&path).unwrap(), schema.clone(), None).unwrap();
    if rows > 0 {
        writer
            .write(&RecordBatch::try_new(schema, vec![record; columns]).unwrap())
            .unwrap();
    }
    writer.close().unwrap();
    path
}

fn outcome(result: Result<(), iqleb_core::IqlebError>) -> String {
    match result {
        Ok(()) => "ok".to_string(),
        Err(error) => format!("{}|{error}", error.kind()),
    }
}

fn child_body(path: &Path) {
    cap_address_space_above_current(CAP_HEADROOM);
    let inspected = outcome(inspect(path, None).map(|_| ()));
    let options = options_for(OutputFormat::Arrow);
    let converted =
        outcome(convert(path, &path.with_extension("arrow"), &options, |_| {}).map(|_| ()));
    println!("inspect={inspected}");
    println!("convert={converted}");
}

fn run_child(name: &str, path: &Path, budget_mb: u64) -> (String, String) {
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--include-ignored"])
        .env(CHILD_PATH, path)
        .env("IQLEB_MEMORY_BUDGET_MB", budget_mb.to_string())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        output.status.success(),
        "child did not finish cleanly ({:?}):\n{stdout}{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    let line = |prefix: &str| {
        stdout
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("no {prefix} line in:\n{stdout}"))
            .to_string()
    };
    (line("inspect="), line("convert="))
}

pub(crate) fn assert_refused_naming(columns: usize, outcomes: Outcomes) {
    let Some((inspected, converted)) = outcomes else {
        return;
    };
    let named = grouped(columns);
    for outcome in [inspected, converted] {
        assert!(outcome.starts_with("needs-memory|"), "{outcome}");
        assert!(
            outcome.contains(&format!("{named} Parquet columns")),
            "{outcome}"
        );
    }
}

fn grouped(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub(crate) fn assert_converts(outcomes: Outcomes) {
    if let Some((inspected, converted)) = outcomes {
        assert_eq!(inspected, "ok");
        assert_eq!(converted, "ok");
    }
}

pub(crate) fn tuned_budget(
    bytes_per_column: u64,
    bytes_per_unit_change: u64,
    exact_fit: bool,
) -> (u64, usize) {
    (150..=700)
        .find_map(|budget_mb| {
            let total = budget_mb * MIB;
            let columns = (total / bytes_per_column) as usize;
            let remainder = total % bytes_per_column;
            let allowance = columns as u64 * bytes_per_unit_change;
            let tight = if exact_fit {
                remainder < allowance
            } else {
                bytes_per_column - remainder <= allowance
            };
            tight.then_some((budget_mb, columns))
        })
        .unwrap()
}

pub(crate) fn outcomes_for(
    name: &str,
    budget_mb: u64,
    make: impl FnOnce(&Path) -> PathBuf,
) -> Outcomes {
    if let Ok(path) = std::env::var(CHILD_PATH) {
        child_body(Path::new(&path));
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = make(dir.path());
    Some(run_child(name, &path, budget_mb))
}

fn child_or_parent(name: &str, columns: usize, rows: usize, budget_mb: u64) -> Outcomes {
    outcomes_for(&format!("parquet_wide_schema::{name}"), budget_mb, |dir| {
        parquet_with_columns(dir, columns, rows, SHORT_NAME)
    })
}

#[test]
fn a_wide_schema_over_a_small_budget_is_refused_for_convert_and_inspect() {
    let outcomes = child_or_parent(
        "a_wide_schema_over_a_small_budget_is_refused_for_convert_and_inspect",
        WIDE,
        1,
        SMALL_BUDGET_MB,
    );
    assert_refused_naming(WIDE, outcomes);
}

#[test]
fn four_times_the_columns_is_refused_inside_the_same_address_space_cap() {
    let outcomes = child_or_parent(
        "four_times_the_columns_is_refused_inside_the_same_address_space_cap",
        4 * WIDE,
        1,
        SMALL_BUDGET_MB,
    );
    assert_refused_naming(4 * WIDE, outcomes);
}

#[test]
fn the_last_column_that_fits_the_budget_converts() {
    let (budget, fits) = tuned_budget(LEAF_BYTES + PLAIN_NAMES, 1, true);
    let outcomes = child_or_parent(
        "the_last_column_that_fits_the_budget_converts",
        fits,
        1,
        budget,
    );
    assert_converts(outcomes);
}

#[test]
fn one_column_past_the_budget_is_refused() {
    let (budget, fitting) = tuned_budget(LEAF_BYTES + PLAIN_NAMES, 1, false);
    let over = fitting + 1;
    let outcomes = child_or_parent("one_column_past_the_budget_is_refused", over, 1, budget);
    assert_refused_naming(over, outcomes);
}

#[test]
fn the_last_column_of_a_file_with_no_rows_that_fits_converts() {
    let (budget, fits) = tuned_budget(EMPTY_LEAF_BYTES + PLAIN_NAMES, 1, true);
    let outcomes = child_or_parent(
        "the_last_column_of_a_file_with_no_rows_that_fits_converts",
        fits,
        0,
        budget,
    );
    assert_converts(outcomes);
}

#[test]
fn one_column_past_the_budget_of_a_file_with_no_rows_is_refused() {
    let (budget, fitting) = tuned_budget(EMPTY_LEAF_BYTES + PLAIN_NAMES, 1, false);
    let over = fitting + 1;
    let outcomes = child_or_parent(
        "one_column_past_the_budget_of_a_file_with_no_rows_is_refused",
        over,
        0,
        budget,
    );
    assert_refused_naming(over, outcomes);
}

fn struct_outcomes(name: &str, columns: usize, rows: usize, budget_mb: u64) -> Outcomes {
    outcomes_for(&format!("parquet_wide_schema::{name}"), budget_mb, |dir| {
        parquet_with_struct_columns(dir, columns, rows)
    })
}

#[test]
fn the_last_struct_column_that_fits_with_its_group_converts() {
    let (budget, fits) = tuned_budget(LEAF_BYTES + GROUP_BYTES + STRUCT_NAMES, 1, true);
    let outcomes = struct_outcomes(
        "the_last_struct_column_that_fits_with_its_group_converts",
        fits,
        1,
        budget,
    );
    assert_converts(outcomes);
}

#[test]
fn one_struct_column_past_the_budget_with_its_group_is_refused() {
    let (budget, fitting) = tuned_budget(LEAF_BYTES + GROUP_BYTES + STRUCT_NAMES, 1, false);
    let over = fitting + 1;
    let outcomes = struct_outcomes(
        "one_struct_column_past_the_budget_with_its_group_is_refused",
        over,
        1,
        budget,
    );
    assert_refused_naming(over, outcomes);
}

#[test]
fn the_last_struct_column_of_a_file_with_no_rows_that_fits_with_its_group_converts() {
    let (budget, fits) = tuned_budget(EMPTY_LEAF_BYTES + EMPTY_GROUP_BYTES + STRUCT_NAMES, 1, true);
    let outcomes = struct_outcomes(
        "the_last_struct_column_of_a_file_with_no_rows_that_fits_with_its_group_converts",
        fits,
        0,
        budget,
    );
    assert_converts(outcomes);
}

#[test]
fn one_struct_column_past_the_budget_of_a_file_with_no_rows_is_refused() {
    let (budget, fitting) = tuned_budget(
        EMPTY_LEAF_BYTES + EMPTY_GROUP_BYTES + STRUCT_NAMES,
        1,
        false,
    );
    let over = fitting + 1;
    let outcomes = struct_outcomes(
        "one_struct_column_past_the_budget_of_a_file_with_no_rows_is_refused",
        over,
        0,
        budget,
    );
    assert_refused_naming(over, outcomes);
}

#[test]
fn the_last_column_with_long_names_that_fits_converts() {
    let (budget, fits) = tuned_budget(
        LEAF_BYTES + NAME_BYTES * LONG_NAME as u64,
        LONG_NAME as u64,
        true,
    );
    let outcomes = outcomes_for(
        "parquet_wide_schema::the_last_column_with_long_names_that_fits_converts",
        budget,
        |dir| parquet_with_columns(dir, fits, 1, LONG_NAME),
    );
    assert_converts(outcomes);
}

#[test]
fn one_column_with_long_names_past_the_budget_is_refused() {
    let (budget, fitting) = tuned_budget(
        LEAF_BYTES + NAME_BYTES * LONG_NAME as u64,
        LONG_NAME as u64,
        false,
    );
    let over = fitting + 1;
    let outcomes = outcomes_for(
        "parquet_wide_schema::one_column_with_long_names_past_the_budget_is_refused",
        budget,
        |dir| parquet_with_columns(dir, over, 1, LONG_NAME),
    );
    assert_refused_naming(over, outcomes);
}

#[test]
fn a_zero_row_count_in_the_footer_does_not_lower_the_charge_of_a_file_that_holds_rows() {
    let (budget, columns) = tuned_budget(EMPTY_LEAF_BYTES + PLAIN_NAMES, 1, true);
    let outcomes = outcomes_for(
        "parquet_wide_schema::a_zero_row_count_in_the_footer_does_not_lower_the_charge_of_a_file_that_holds_rows",
        budget,
        |dir| {
            let path = parquet_with_columns(dir, columns, 1, SHORT_NAME);
            let bytes = std::fs::read(&path).unwrap();
            std::fs::write(
                &path,
                crate::common::parquet_footer::with_file_rows(&bytes, 1, 0),
            )
            .unwrap();
            path
        },
    );
    assert_refused_naming(columns, outcomes);
}
