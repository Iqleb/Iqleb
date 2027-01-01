#![cfg(target_os = "linux")]

use crate::common::address_space::cap_address_space_above_current;
use crate::common::options::options_for;
use crate::common::parquet_footer::file_with_schema_declarations;
use iqleb_core::{convert, inspect, OutputFormat};
use std::path::Path;
use std::process::Command;

const CHILD_PATH: &str = "IQLEB_SCHEMA_CONSISTENCY_PATH";
const CHILD_EXPECT: &str = "IQLEB_SCHEMA_CONSISTENCY_EXPECT";
const HEADROOM: u64 = 600 * 1024 * 1024;
const DAMAGED: &str = "expected Parquet: the footer is damaged";

fn outcomes(path: &Path) -> [Result<(), (String, String)>; 2] {
    let options = options_for(OutputFormat::Csv);
    let output = path.with_extension("csv");
    [
        inspect(path, None)
            .map(|_| ())
            .map_err(|e| (e.kind().to_string(), e.to_string())),
        convert(path, &output, &options, |_| {})
            .map(|_| ())
            .map_err(|e| (e.kind().to_string(), e.to_string())),
    ]
}

fn check_child(path: &Path, expect: &str) {
    cap_address_space_above_current(HEADROOM);
    for outcome in outcomes(path) {
        match (expect, outcome) {
            ("converts", Ok(())) => {}
            ("damaged", Err((kind, message))) => {
                assert_eq!(kind, "invalid-data", "{message}");
                assert!(message.contains(DAMAGED), "{message}");
            }
            (_, other) => panic!("expected {expect}, got {other:?}"),
        }
    }
}

fn in_capped_child(name: &str, declarations: &[i32], leaves: usize, expect: &str) {
    if let Ok(path) = std::env::var(CHILD_PATH) {
        check_child(Path::new(&path), &std::env::var(CHILD_EXPECT).unwrap());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.parquet");
    std::fs::write(&path, file_with_schema_declarations(declarations, leaves)).unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env(CHILD_PATH, &path)
        .env(CHILD_EXPECT, expect)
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

macro_rules! capped {
    ($test:ident, $declarations:expr, $leaves:expr, $expect:expr) => {
        #[test]
        fn $test() {
            in_capped_child(
                concat!("parquet_schema_consistency::", stringify!($test)),
                $declarations,
                $leaves,
                $expect,
            );
        }
    };
}

const HUGE: i32 = i32::MAX;

capped!(
    a_root_far_past_the_elements_is_refused,
    &[HUGE],
    3,
    "damaged"
);
capped!(
    a_nested_group_far_past_the_elements_is_refused,
    &[1, HUGE],
    3,
    "damaged"
);
capped!(
    a_root_with_a_large_declaration_and_few_elements_is_refused,
    &[1_000_000],
    3,
    "damaged"
);
capped!(
    a_root_matching_the_elements_after_it_converts,
    &[3],
    3,
    "converts"
);
capped!(
    a_root_one_past_the_elements_after_it_is_refused,
    &[4],
    3,
    "damaged"
);
capped!(
    a_nested_group_matching_the_elements_after_it_converts,
    &[1, 3],
    3,
    "converts"
);
capped!(
    a_nested_group_one_past_the_elements_after_it_is_refused,
    &[1, 4],
    3,
    "damaged"
);
capped!(
    a_last_element_with_nothing_after_it_is_refused,
    &[1, 1, 1],
    0,
    "damaged"
);
