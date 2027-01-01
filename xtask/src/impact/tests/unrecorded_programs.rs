use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{json, Value};

use super::super::map::{TestMap, Trace};
use super::super::programs::{add_unrecorded, drop_removed};
use super::super::select::{Chosen, Selection};

fn target(name: &str, kind: &str, features: &[&str]) -> Value {
    json!({"name": name, "kind": [kind], "test": kind != "example", "required-features": features})
}

fn added(unrecorded: &str, edited: &str) -> Vec<(String, bool)> {
    let metadata = json!({"packages": [
        {"name": "menu", "manifest_path": "/repo/app/menu/Cargo.toml", "targets": [
            target("menu", "cdylib", &[]),
            target("known", "test", &[]),
            target("probe", "test", &[]),
            target("contract", "test", &["ts-export"]),
            target("fuzz", "test", &["fuzzing"]),
            target("show", "example", &[]),
        ]},
        {"name": "new", "manifest_path": "/repo/new/Cargo.toml", "targets": [
            target("new", "lib", &[]),
            target("first", "test", &[]),
        ]},
        {"name": "xtask", "manifest_path": "/repo/xtask/Cargo.toml", "targets": [
            target("xtask", "bin", &[]),
        ]},
    ]});
    let known = Trace {
        binary: "menu known".to_string(),
        test: "t".to_string(),
        complete: true,
        reads: BTreeSet::new(),
        functions: BTreeSet::new(),
    };
    let map = TestMap {
        commit: String::new(),
        functions: Vec::new(),
        traces: vec![known],
    };
    let mut selection = Selection::new();
    let unrecorded = [unrecorded.to_string()].into();
    add_unrecorded(
        &mut selection,
        &metadata,
        Path::new("/repo"),
        &map,
        &unrecorded,
        &[edited.to_string()],
    );
    selection
        .into_iter()
        .map(|(key, chosen)| (key, chosen.unit))
        .collect()
}

#[test]
fn an_unrecorded_test_adds_the_programs_of_its_crate_without_a_trace() {
    let expected = [
        ("menu contract", false),
        ("menu menu", true),
        ("menu probe", false),
    ];
    let expected = expected.map(|(key, unit)| (key.to_string(), unit));
    assert_eq!(added("app/menu/tests/probe.rs", ""), expected);
}

#[test]
fn other_crates_and_the_tests_of_xtask_add_nothing() {
    assert_eq!(added("app/src/lib.rs", ""), []);
    assert_eq!(added("xtask/src/new.rs", ""), []);
}

#[test]
fn an_edit_in_a_crate_without_a_recorded_test_adds_its_programs() {
    let expected = [
        ("new first".to_string(), false),
        ("new new".to_string(), true),
    ];
    assert_eq!(added("", "new/src/lib.rs"), expected);
    assert_eq!(added("", "app/menu/src/lib.rs"), []);
    assert_eq!(added("", "xtask/src/lib.rs"), []);
}

#[test]
fn a_removed_program_is_not_built() {
    let chosen = |name: &str| {
        let tests = BTreeSet::new();
        (name.to_string(), Chosen { tests, unit: false })
    };
    let mut selection: Selection = [chosen("menu known"), chosen("menu gone")].into();
    let targets = [target("known", "test", &[])];
    let metadata = json!({"packages": [{"name": "menu", "targets": targets}]});
    drop_removed(&mut selection, &metadata);
    assert_eq!(selection.into_keys().collect::<Vec<_>>(), ["menu known"]);
}
