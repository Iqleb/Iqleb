#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use crate::orc_type_tree_shapes::write_orc;
use iqleb_core::OutputFormat;
use orc_rust::proto::r#type::Kind;
use orc_rust::proto::Type;
use std::path::Path;
use std::process::Command;

const CHILD_ENV: &str = "IQLEB_ORC_WIDE_FOOTER_CHILD";
const BUDGET_MB: &str = "256";
const REFUSED_HEADROOM: u64 = 128 * 1024 * 1024;
const ADMITTED_HEADROOM: u64 = 256 * 1024 * 1024;
const ADMITTED_COLUMNS: usize = 100_000;
const WIDEST_COLUMNS: usize = 1_048_575;

fn wide_footer(path: &Path, columns: usize) {
    let mut types = vec![Type {
        kind: Some(Kind::Struct as i32),
        subtypes: (1..=columns as u32).collect(),
        field_names: (0..columns).map(|i| format!("c{i}")).collect(),
        ..Default::default()
    }];
    types.extend((0..columns).map(|_| Type {
        kind: Some(Kind::Int as i32),
        ..Default::default()
    }));
    write_orc(path, types);
}

fn run_within_headroom(name: &str, columns: usize, headroom: u64, admitted: bool) {
    if let Ok(path) = std::env::var(CHILD_ENV) {
        cap_address_space_above_current(headroom);
        let path = Path::new(&path);
        let options = options_for(OutputFormat::Csv);
        let inspected = iqleb_core::inspect(path, None);
        let converted =
            iqleb_core::convert(path, &path.with_extension("out.csv"), &options, |_| {});
        if admitted {
            assert_eq!(inspected.expect("inspect reads").columns.len(), columns);
            converted.expect("convert reads");
        } else {
            for error in [inspected.map(|_| ()), converted.map(|_| ())] {
                let error = error.expect_err("the type list is refused");
                assert_eq!(error.kind(), "needs-memory", "{error}");
                assert!(error.to_string().contains("ORC type list"), "{error}");
            }
        }
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wide.orc");
    wide_footer(&path, columns);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(CHILD_ENV, &path)
        .env("IQLEB_MEMORY_BUDGET_MB", BUDGET_MB)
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
fn a_footer_of_the_most_columns_the_list_limit_allows_is_refused_within_the_headroom() {
    run_within_headroom(
        "orc_wide_footer_memory::a_footer_of_the_most_columns_the_list_limit_allows_is_refused_within_the_headroom",
        WIDEST_COLUMNS,
        REFUSED_HEADROOM,
        false,
    );
}

#[test]
fn a_footer_of_500000_columns_is_refused_within_the_headroom() {
    run_within_headroom(
        "orc_wide_footer_memory::a_footer_of_500000_columns_is_refused_within_the_headroom",
        500_000,
        REFUSED_HEADROOM,
        false,
    );
}

#[test]
fn a_footer_of_100000_columns_is_read_within_the_headroom() {
    run_within_headroom(
        "orc_wide_footer_memory::a_footer_of_100000_columns_is_read_within_the_headroom",
        ADMITTED_COLUMNS,
        ADMITTED_HEADROOM,
        true,
    );
}
